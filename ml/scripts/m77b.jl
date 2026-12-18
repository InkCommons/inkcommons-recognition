# M7.7b and M7.7c · Offline pilots: the strip-ctc-v2 dilated temporal CNN, trained on
# clean renders of the online model's own ink (ml/recipes/m7.7b.toml, m7.7c.toml).
#
#   julia --project=ml ml/scripts/m77b.jl RECIPE FEATURES OUT COMMIT [SEED] [--resume]
#
# FEATURES is the output of `inkrec render-features RECIPE ROOT FEATURES`.
# The network is that of offline.jl (M7.4) with dilations: six width-three
# convolutions of 96 channels, dilations 1 1 2 2 4 4, batch normalisation
# without gain folded at export, ReLU, then a per-frame head. Training uses
# batch statistics, Adam, global gradient clipping and a step schedule.
# The CTC loss of each line runs on its own Julia thread; matrix products use
# BLAS threads. Selection: the lowest mean over validation views of the mean
# CTC loss per target scalar.
using LinearAlgebra, Random, Serialization
import JSON, SHA, TOML
include("offline.jl")

# Columns t - d, t and t + d of each line, stacked [previous; current; next],
# with zeros beyond the line: neither values nor gradients cross lines.
function dwindows(x, ranges, d)
    D, n = size(x)
    a = zeros(Float32, 3D, n)
    for r in ranges
        @views a[D+1:2D, r] .= x[:, r]
        length(r) > d || continue
        @views a[1:D, r[1+d:end]] .= x[:, r[1:end-d]]
        @views a[2D+1:3D, r[1:end-d]] .= x[:, r[1+d:end]]
    end
    return a
end

# Adjoint of dwindows.
function dscatter(g, ranges, d)
    D = size(g, 1) ÷ 3
    x = g[D+1:2D, :]
    for r in ranges
        length(r) > d || continue
        @views x[:, r[1:end-d]] .+= g[1:D, r[1+d:end]]
        @views x[:, r[1+d:end]] .+= g[2D+1:3D, r[1:end-d]]
    end
    return x
end

function network_v2(rng, classes; channels = 96, dilations = [1, 1, 2, 2, 4, 4], blank_bias = 4f0)
    dims = [64; fill(channels, length(dilations))]
    weights = Matrix{Float32}[randn(rng, Float32, out, 3in_dim) .* sqrt(2f0 / (3in_dim))
                              for (in_dim, out) in zip(dims, dims[2:end])]
    push!(weights, randn(rng, Float32, classes, last(dims)) .* 0.05f0)
    biases = [zeros(Float32, size(w, 1)) for w in weights]
    biases[end][end] = blank_bias
    stats = [(zeros(Float32, d), ones(Float32, d)) for d in dims[2:end]]
    return (; weights, biases, stats, dilations = collect(dilations))
end

# Per-line CTC on the head output `g`, in place: g becomes d(mean loss)/dg.
function ctc_lines!(g, batch, ranges)
    losses = zeros(Float64, length(batch))
    Threads.@threads for k in eachindex(batch)
        y = batch[k][2]
        line = view(g, :, ranges[k])
        losses[k] = ctc!(line, y) / length(y)
        line ./= length(y) * length(batch)
    end
    return sum(losses)
end

function gradients_v2(net, batch)
    x = reduce(hcat, first.(batch))
    n = size(x, 2)
    ends = cumsum([size(a, 2) for (a, _) in batch])
    ranges = [e-size(a, 2)+1:e for ((a, _), e) in zip(batch, ends)]
    cache = Tuple{Matrix{Float32},Matrix{Float32},Vector{Float32}}[]
    for (w, b, (mean, var), d) in zip(net.weights, net.biases, net.stats, net.dilations)
        a = dwindows(x, ranges, d)
        z = w * a
        μ = vec(sum(z; dims = 2)) ./ n
        z .-= μ
        v = vec(sum(abs2, z; dims = 2)) ./ n
        mean .= 0.9f0 .* mean .+ 0.1f0 .* μ
        var .= 0.9f0 .* var .+ 0.1f0 .* v
        invstd = 1f0 ./ sqrt.(v .+ 1f-5)
        z .*= invstd
        push!(cache, (a, z, invstd))
        x = max.(0f0, z .+ b)
    end
    g = net.weights[end] * x .+ net.biases[end]
    loss = ctc_lines!(g, batch, ranges)
    dw, db = similar(net.weights), similar(net.biases)
    dw[end] = g * x'
    db[end] = vec(sum(g; dims = 2))
    g = net.weights[end]' * g
    for i in reverse(eachindex(cache))
        a, z, invstd = cache[i]
        g .*= (z .+ net.biases[i]) .> 0
        db[i] = vec(sum(g; dims = 2))
        dot = sum(g .* z; dims = 2)
        g .= invstd .* (g .- (db[i] .+ z .* dot) ./ n)
        dw[i] = g * a'
        i > 1 && (g = dscatter(net.weights[i]' * g, ranges, net.dilations[i]))
    end
    return loss / length(batch), (dw, db)
end

# Scale all gradients so that their joint Euclidean norm is at most `limit`.
function clip!(grads, limit)
    norm = sqrt(sum(sum(abs2, g) for gs in grads for g in gs))
    if isfinite(limit) && norm > limit
        for gs in grads, g in gs
            g .*= Float32(limit / norm)
        end
    end
    return norm
end

function step_v2!(state, batch, rate, limit)
    loss, grad = gradients_v2(state.net, batch)
    isfinite(loss) || error("non-finite loss")
    norm = clip!(grad, limit)
    state.step[] += 1
    t = state.step[]
    for (params, gs, ms, vs) in zip((state.net.weights, state.net.biases), grad, state.m, state.v)
        for (p, g, m, v) in zip(params, gs, ms, vs)
            @. m = 0.9f0 * m + 0.1f0 * g
            @. v = 0.999f0 * v + 0.001f0 * g * g
            @. p -= rate * (m / (1 - 0.9f0^t)) / (sqrt(v / (1 - 0.999f0^t)) + 1f-8)
        end
    end
    return loss, norm
end

function predict_v2((weights, biases, dilations), x)
    r = [axes(x, 2)]
    for i in 1:length(weights)-1
        x = max.(0f0, weights[i] * dwindows(x, r, dilations[i]) .+ biases[i])
    end
    return weights[end] * x .+ biases[end]
end

function folded_v2(net)
    w, b = folded(net)
    return (w, b, copy(net.dilations))
end

# Mean CTC loss per target scalar, per validation view.
function view_losses(model, valid, views)
    losses = zeros(Float64, length(valid))
    Threads.@threads for k in eachindex(valid)
        x, y = valid[k]
        losses[k] = ctc!(predict_v2(model, x), y) / length(y)
    end
    out = Pair{String,Float64}[]
    start = 1
    for (name, count) in views
        push!(out, name => sum(losses[start:start+count-1]) / count)
        start += count
    end
    start == length(valid) + 1 || error("validation counts do not match the cache")
    return out
end

function export_v2(path, model, alphabet, training_commit, epoch)
    w, b, dilations = model
    dilations == [1, 1, 2, 2, 4, 4] && size(w[1], 1) == 96 || error("not the strip-ctc-v2 layout")
    text = alphabet_text(alphabet, length(b[end]))
    info = (architecture = "strip-ctc-v2", features = "rgb-strip-v1", classes = string(length(alphabet)),
            alphabet_sha256 = bytes2hex(SHA.sha256(text)), id = "inkcommons/offline",
            version = digest_weights(w, b) * "-$epoch", languages = "fr,en",
            training_commit = training_commit)
    tensors = Pair{String,Array{Float32}}[]
    for i in eachindex(w)
        name = i == length(w) ? "head" : "conv$(i-1)"
        push!(tensors, "$name.weight" => w[i], "$name.bias" => b[i])
    end
    write_tensors(path, text, info, tensors)
end

# Shared-host control, checked between minibatches: if the file named by
# INKCOMMONS_BLAS_THREADS_FILE holds a positive integer, use that many BLAS
# threads from the next minibatch on (e.g. 2 when the host asks for option 1).
function thread_gate()
    path = get(ENV, "INKCOMMONS_BLAS_THREADS_FILE", "")
    (isempty(path) || !isfile(path)) && return BLAS.get_num_threads()
    n = tryparse(Int, strip(read(path, String)))
    n !== nothing && n > 0 && n != BLAS.get_num_threads() && BLAS.set_num_threads(n)
    return BLAS.get_num_threads()
end

# The selection criterion: the mean over views (M7.7b) or one view (M7.7c).
selection_score(per_view, ::Nothing) = sum(last, per_view) / length(per_view)
selection_score(per_view, view::AbstractString) = Dict(per_view)[view]

# Learning rate of `epoch` from [{until, value}, ...], `until` inclusive.
function rate_at(schedule, epoch)
    for row in schedule
        epoch <= row["until"] && return Float32(row["value"])
    end
    error("no learning rate for epoch $epoch")
end

function train_v2(recipe_path, root, out, training_commit; seed = nothing, resume = false)
    recipe = TOML.parsefile(recipe_path)
    run_cfg, model_cfg, train_cfg = recipe["run"], recipe["model"], recipe["train"]
    model_cfg["architecture"] == "strip-ctc-v2" && model_cfg["kernel"] == 3 ||
        error("unsupported model")
    train_cfg["optimizer"] == "adam" &&
        train_cfg["select"] in ("min_validation_loss", "min_view_loss") ||
        error("unsupported training settings")
    # M7.7b: mean over views. M7.7c: the loss of one view (train.select_view).
    select_view = train_cfg["select"] == "min_view_loss" ? train_cfg["select_view"] : nothing
    seed = something(seed, first(run_cfg["seeds"]))
    # Thread counts are not settings: a resumed run may use fewer (option 1).
    Threads.nthreads() <= run_cfg["julia_threads"] || error("more Julia threads than the recipe")
    BLAS.set_num_threads(run_cfg["blas_threads"])
    memory_gate()
    file = joinpath(root, "manifest.json")
    data = JSON.parsefile(file)
    data["features"] == "rgb-strip-v1" || error("unsupported input")
    alphabet = readlines(joinpath(root, "alphabet.txt"))
    last(alphabet) == "<blank>" || error("expected final blank")
    text = alphabet_text(alphabet, length(alphabet))
    bytes2hex(SHA.sha256(text)) == data["alphabet_sha256"] || error("alphabet does not match the cache")
    classes = Dict(only(c) => i for (i, c) in enumerate(alphabet[1:end-1]))
    training, valid = map(("train", "valid")) do split
        path = joinpath(root, "$split.bin")
        digest(path) == data["sha256"][split] || error("corrupt features")
        samples(path, classes)
    end
    length(training) == sum(values(data["counts"])) || error("incomplete training split")
    views = [(v["name"], v["samples"]) for v in data["validation"]]
    select_view === nothing || select_view in first.(views) || error("no view $select_view")
    settings = (; root, recipe_sha256 = digest(recipe_path), training_commit, seed,
        epochs = train_cfg["epochs"], batch_size = train_cfg["batch"], rate = train_cfg["rate"],
        clip_norm = train_cfg["clip_norm"], channels = model_cfg["channels"],
        dilations = model_cfg["dilations"], blank_bias = model_cfg["initial_blank_bias"],
        architecture = "strip-ctc-v2",
        selection = select_view === nothing ? "mean over validation views of CTC per scalar" :
            "validation CTC per scalar of view $select_view",
        julia = string(VERSION), json = string(pkgversion(JSON)),
        script_sha256 = digest(@__FILE__), base_sha256 = digest(joinpath(@__DIR__, "offline.jl")),
        writer_sha256 = digest(joinpath(@__DIR__, "../src/safetensors.jl")),
        input_sha256 = digest(file), alphabet_sha256 = bytes2hex(SHA.sha256(text)),
        train_lines = length(training), train_frames = sum(size(x, 2) for (x, _) in training))
    checkpoint = joinpath(out, "checkpoint.bin")
    state = if resume
        saved = deserialize(checkpoint)  # our own trusted checkpoint only
        saved.settings == settings || error("checkpoint settings changed")
        saved
    else
        mkdir(out)
        rng = Xoshiro(seed)
        net = network_v2(rng, length(alphabet); channels = settings.channels,
            dilations = settings.dilations, blank_bias = Float32(settings.blank_bias))
        moments() = (zero.(net.weights), zero.(net.biases))
        (; settings, rng, net, step = Ref(0), m = moments(), v = moments(),
            history = NamedTuple[], best = Ref(Inf), epoch = Ref(0), model = folded_v2(net))
    end
    path = joinpath(out, "model.safetensors")
    for epoch in length(state.history)+1:settings.epochs
        start = time()
        rate = rate_at(settings.rate, epoch)
        loss, clipped, seen, blas = 0.0, 0, 0, 0
        for batch in Iterators.partition(shuffle(state.rng, training), settings.batch_size)
            memory_gate()
            blas = max(blas, thread_gate())
            l, norm = step_v2!(state, batch, rate, settings.clip_norm)
            loss += l * length(batch)
            seen += length(batch)
            clipped += norm > settings.clip_norm
        end
        loss /= seen
        model = folded_v2(state.net)
        per_view = view_losses(model, valid, views)
        dev = selection_score(per_view, select_view)
        if dev < state.best[]
            state.best[] = dev
            state.epoch[] = epoch
            for (dest, src) in zip(state.model[1:2], model[1:2]), (d, s) in zip(dest, src)
                copyto!(d, s)
            end
        end
        push!(state.history, (; epoch, rate, loss, dev, views = Dict(per_view), clipped,
            threads = Threads.nthreads(), max_blas_threads = blas, cpu = Sys.CPU_NAME,
            seconds = time() - start, peak_rss = Sys.maxrss()))
        serialize(checkpoint * ".tmp", state)
        mv(checkpoint * ".tmp", checkpoint; force = true)
        export_v2(path, state.model, alphabet, training_commit, state.epoch[])
        run = (; settings, history = state.history, best = state.epoch[], model_sha256 = digest(path),
            alphabet_sha256 = digest(joinpath(out, "model.alphabet.txt")))
        write(joinpath(out, "run.json"), JSON.json(run))
        println(last(state.history), " best=", state.epoch[])
        flush(stdout)
    end
end

if abspath(PROGRAM_FILE) == @__FILE__
    resume = !isempty(ARGS) && last(ARGS) == "--resume"
    args = resume ? ARGS[1:end-1] : ARGS
    length(args) in (4, 5) ||
        error("usage: m77b.jl RECIPE FEATURES OUT COMMIT [SEED] [--resume]")
    seed = length(args) == 5 ? parse(Int, args[5]) : nothing
    train_v2(args[1:4]...; seed, resume)
end
