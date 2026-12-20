#!/usr/bin/env -S julia --project=ml
# Run from the repository root with julia --project=ml ml/scripts/symbols.jl --help
#
# M8.7: an isolated maths symbol classifier, a small MLP over the features
# written by `inkrec math-symbols` (inkcommons_recognizer::symbol, v1).
using InkCommonsML
import Flux, JSON, SHA
using LinearAlgebra: BLAS
using Random: AbstractRNG, Xoshiro, randperm, shuffle

const SYMBOLS_USAGE = """
symbols.jl --features DIR --out NEW_DIR [--extra-train DIR] [--epochs 40] [--batch-size 256] [--hidden 256]
           [--seed 7] [--threads 1] [--patience 6] [--rate 0.001]
           [--init MODEL.safetensors] [--mix DIR --mix-share 0.15] [--replay DIR --replay-share 0.25]
           [--keep best|last] [--extend-classes yes]
symbols.jl evaluate --model FILE --features DIR --out NEW_FILE [--split test]
DIR comes from inkrec math-symbols. Training uses train, early stopping valid,
and the report test. --extra-train adds the train split of a second feature
directory with the same classes (M8.11: real Detexify symbols) to training
only. --init starts from a saved model with the same classes (fine-tuning,
M8.11d). --mix adds minibatches drawn with replacement from the train split
of a second feature directory, as a share of the steps of each epoch.
--replay takes a share of the steps of each epoch from a third directory,
the data the --init model was trained on (M8.12: old and new synthetic
layouts mixed), in place of as many steps of --features: the number of
steps per epoch is unchanged. The two shares together stay below 0.9.
--keep last keeps the last epoch instead of the best on valid, without
early stopping. evaluate scores a saved model on one split of any
feature directory with the same classes, for example real ink.
"""

digest(path) = bytes2hex(open(SHA.sha256, path))

function symbol_options(args)
    iseven(length(args)) || error(SYMBOLS_USAGE)
    flags = Dict(zip(args[1:2:end], args[2:2:end]))
    length(flags) * 2 == length(args) || error("duplicate argument")
    features = pop!(flags, "--features", nothing)
    out = pop!(flags, "--out", nothing)
    extra_train = pop!(flags, "--extra-train", nothing)
    init = pop!(flags, "--init", nothing)
    mix = pop!(flags, "--mix", nothing)
    replay = pop!(flags, "--replay", nothing)
    keep = pop!(flags, "--keep", "best")
    extend_classes = pop!(flags, "--extend-classes", "no")
    extend_classes in ("no", "yes") || error("--extend-classes is yes or no")
    number(T, key, default) = parse(T, pop!(flags, key, default))
    o = (; features, out, extra_train, init, mix, replay, keep, extend_classes = extend_classes == "yes",
         epochs = number(Int, "--epochs", "40"),
         batch = number(Int, "--batch-size", "256"), hidden = number(Int, "--hidden", "256"),
         seed = number(UInt64, "--seed", "7"), threads = number(Int, "--threads", "1"),
         patience = number(Int, "--patience", "6"), rate = number(Float32, "--rate", "0.001"),
         mix_share = number(Float32, "--mix-share", "0"),
         replay_share = number(Float32, "--replay-share", "0"))
    isempty(flags) && !isnothing(features) && !isnothing(out) || error(SYMBOLS_USAGE)
    o.epochs > 0 && o.batch > 0 && o.hidden > 0 && o.patience > 0 && o.rate > 0 ||
        error("expected positive numbers")
    o.keep in ("best", "last") || error("--keep is best or last")
    0 <= o.mix_share < 0.9 && (isnothing(o.mix) == (o.mix_share == 0)) ||
        error("--mix and a --mix-share between 0 and 0.9 go together")
    0 <= o.replay_share < 0.9 && (isnothing(o.replay) == (o.replay_share == 0)) ||
        error("--replay and a --replay-share between 0 and 0.9 go together")
    o.mix_share + o.replay_share < 0.9 || error("--mix-share and --replay-share add up to 0.9 or more")
    o.extend_classes && isnothing(o.init) && error("--extend-classes needs --init")
    return o
end

"""
    load_split(dir, split, classes, values)

Features as a `values × n` matrix and one-based class indices, in file order.
"""
function load_split(dir, split, classes, values)
    raw = read(joinpath(dir, "$split.f32"))
    x = reshape(ltoh.(collect(reinterpret(Float32, raw))), values, :)
    index = Dict(c => i for (i, c) in enumerate(classes))
    y = [index[first(eachsplit(line, '\t'))] for line in eachline(joinpath(dir, "$split.tsv"))]
    size(x, 2) == length(y) || error("$split: features and labels differ in length")
    all(isfinite, x) || error("$split: non-finite features")
    return x, y
end

"""
Class weights for training: `(mean / count)^0.5` for each class seen, so
rare symbols count more without dominating. 0 for unseen classes.
"""
function class_weights(y, classes)
    counts = zeros(Int, classes)
    for c in y
        counts[c] += 1
    end
    seen = count(>(0), counts)
    mean = length(y) / seen
    return Float32[n == 0 ? 0 : sqrt(mean / n) for n in counts]
end

function symbol_model(values, hidden, classes, rng::AbstractRNG)
    init = Flux.glorot_uniform(rng)
    return Flux.Chain(Flux.Dense(values => hidden, Flux.relu; init),
                      Flux.Dropout(0.1; rng),
                      Flux.Dense(hidden => hidden, Flux.relu; init),
                      Flux.Dropout(0.1; rng),
                      Flux.Dense(hidden => classes; init))
end

function weighted_loss(model, x, y, w)
    logits = model(x)
    targets = Flux.onehotbatch(y, 1:size(logits, 1))
    losses = vec(Flux.logitcrossentropy(logits, targets; agg = identity))
    weights = w[y]
    return sum(losses .* weights) / sum(weights)
end

function scores(model, x; batch = 8192)
    Flux.testmode!(model)
    out = reduce(hcat, (model(x[:, i:min(i + batch - 1, end)]) for i in 1:batch:size(x, 2)))
    Flux.trainmode!(model)
    return out
end

"""
Zero-based rank of the true class in each column: 0 is a top-1 hit. Ties
count against the true class.
"""
ranks(logits, y) = [count(>=(logits[c, i]), view(logits, :, i)) - 1 for (i, c) in enumerate(y)]

"""
Accuracy summary: top-1 and top-3 over samples, macro top-1 over the classes
present, per-class `[samples, top-1 hits]`, and the most frequent confusions.
"""
function evaluate(logits, y, classes; confusions = 20)
    r = ranks(logits, y)
    predicted = [argmax(view(logits, :, i)) for i in axes(logits, 2)]
    per_class = Dict{String,Vector{Int}}()
    pairs = Dict{Tuple{Int,Int},Int}()
    for (i, c) in enumerate(y)
        counts = get!(per_class, classes[c], [0, 0])
        counts[1] += 1
        counts[2] += r[i] == 0
        predicted[i] == c || (pairs[(c, predicted[i])] = get(pairs, (c, predicted[i]), 0) + 1)
    end
    top = sort!(collect(pairs); by = p -> (-p[2], p[1]))[1:min(confusions, length(pairs))]
    rates = [hits / n for (n, hits) in values(per_class)]
    return (; samples = length(y), top1 = count(==(0), r) / length(y),
            top3 = count(<(3), r) / length(y), macro_top1 = sum(rates) / length(rates),
            per_class, confusions = [(; truth = classes[a], predicted = classes[b], count = n)
                                     for ((a, b), n) in top])
end

"""
    with_extra(train, o, split, classes, values)

Training rows, followed by the rows of `split` in `o.extra_train` when set.
The class weights then count both sources.
"""
function with_extra(train, o, split, classes, values)
    isnothing(o.extra_train) && return train
    x, y = load_split(o.extra_train, split, classes, values)
    return hcat(train[1], x), vcat(train[2], y)
end

"""
    initialised(path, values, hidden, classes, rng)

A trainable model (with dropout) holding the weights of the saved model at
`path`, which must have the same inputs, width and classes.
"""
function initialised(path, values, hidden, classes, rng::AbstractRNG; extend = false)
    saved, saved_classes = load_symbols(path)
    n = length(saved_classes)
    # M8.12: a model of vocabulary v1 starts a v2 model. v2 appends classes,
    # so the saved classes must be the first ones; their output rows are
    # copied and the new rows keep the seeded fresh initialisation.
    same = saved_classes == classes
    prefix = extend && n < length(classes) && classes[1:n] == saved_classes
    same || prefix || error("$path: classes differ")
    model = symbol_model(values, hidden, length(classes), rng)
    dense = [l for l in model.layers if l isa Flux.Dense]
    length(dense) == length(saved.layers) || error("$path: layer count differs")
    for (k, (d, s)) in enumerate(zip(dense, saved.layers))
        last = k == length(dense)
        if last && prefix
            size(d.weight, 2) == size(s.weight, 2) && size(s.weight, 1) == n ||
                error("$path: layer shapes differ")
            d.weight[1:n, :] .= s.weight
            d.bias[1:n] .= s.bias
        else
            size(d.weight) == size(s.weight) || error("$path: layer shapes differ")
            d.weight .= s.weight
            d.bias .= s.bias
        end
    end
    return model
end

option(o, key, default) = hasproperty(o, key) ? getproperty(o, key) : default

"""
Train with Adam on shuffled minibatches, keep the parameters with the best
validation top-1, and stop after `patience` epochs without improvement.
With `o.keep == "last"`, keep the last epoch and run every epoch. With
`init`, start from a saved model. With `mix` (features and labels), each
epoch adds `round(share / (1 - share) × synthetic steps)` minibatches drawn
with replacement from `mix`, shuffled among the others. With `replay`,
`round(replay share × all steps)` of the epoch's minibatches are drawn with
replacement from `replay` in place of as many minibatches of `train` (the
last ones of the epoch's order), so every arm takes the same number of
steps. Without `replay`, training is as before, draw for draw.
"""
function train_symbols(train, valid, classes, o; log = println, init = nothing, mix = nothing,
                       replay = nothing)
    (x, y), (vx, vy) = train, valid
    rng = Xoshiro(o.seed)
    model = isnothing(init) ? symbol_model(size(x, 1), o.hidden, length(classes), rng) :
        initialised(init, size(x, 1), o.hidden, classes, rng; extend = option(o, :extend_classes, false))
    labels = y
    isnothing(mix) || (labels = vcat(labels, mix[2]))
    isnothing(replay) || (labels = vcat(labels, replay[2]))
    w = class_weights(labels, length(classes))
    state = Flux.setup(Flux.Adam(o.rate), model)
    keep = option(o, :keep, "best")
    share = option(o, :mix_share, 0f0)
    steps = cld(length(y), o.batch)
    extra = isnothing(mix) ? 0 : round(Int, share / (1 - share) * steps)
    rextra = isnothing(replay) ? 0 : round(Int, option(o, :replay_share, 0f0) * (steps + extra))
    rextra < steps || error("replay share too large for the synthetic steps")
    best, best_epoch, history = -1.0, 0, []
    best_model = deepcopy(model)
    for epoch in 1:o.epochs
        order = randperm(rng, length(y))
        total = 0.0
        plan = extra == 0 && rextra == 0 ? collect(1:steps) :
            rextra == 0 ? shuffle(rng, vcat(1:steps, zeros(Int, extra))) :
            shuffle(rng, vcat(1:steps - rextra, zeros(Int, extra), fill(-1, rextra)))
        for step in plan
            if step == 0
                pick = rand(rng, 1:length(mix[2]), o.batch)
                bx, by = mix[1][:, pick], mix[2][pick]
            elseif step == -1
                pick = rand(rng, 1:length(replay[2]), o.batch)
                bx, by = replay[1][:, pick], replay[2][pick]
            else
                batch = order[(step - 1) * o.batch + 1:min(step * o.batch, end)]
                bx, by = x[:, batch], y[batch]
            end
            loss, grads = Flux.withgradient(m -> weighted_loss(m, bx, by, w), model)
            Flux.update!(state, model, grads[1])
            step > 0 && (total += loss * length(by))
        end
        top1 = count(==(0), ranks(scores(model, vx), vy)) / length(vy)
        push!(history, (; epoch, loss = total / length(y), valid_top1 = top1, mixed_steps = extra,
                        replayed_steps = rextra))
        log("epoch $epoch loss $(round(total / length(y); digits = 4)) valid top-1 $(round(top1; digits = 4))")
        if keep == "last"
            best, best_epoch, best_model = top1, epoch, model
        elseif top1 > best
            best, best_epoch, best_model = top1, epoch, deepcopy(model)
        elseif epoch - best_epoch >= o.patience
            break
        end
    end
    return (; model = best_model, best_epoch, history)
end

function save_symbols(path, model, classes; metadata)
    dense = [layer for layer in model.layers if layer isa Flux.Dense]
    tensors = Pair{String,Array{Float32}}[]
    for (i, layer) in enumerate(dense)
        push!(tensors, "$(i - 1).weight" => layer.weight, "$(i - 1).bias" => layer.bias)
    end
    info = (architecture = "symbol-mlp-v1", layers = string(length(dense)),
            hidden = string(size(dense[1].weight, 1)), classes = string(length(classes)),
            inputs = string(size(dense[1].weight, 2)), activation = "relu", metadata...)
    InkCommonsML.write_tensors(path, join(classes, "\n") * "\n", info, tensors)
end

"""
    load_symbols(path)

Model and classes saved by [`save_symbols`](@ref), in test mode.
"""
function load_symbols(path)
    bytes = read(path)
    n = Int(ltoh(reinterpret(UInt64, bytes[1:8])[1]))
    header = JSON.parse(String(bytes[9:8 + n]))
    info = header["__metadata__"]
    info["architecture"] == "symbol-mlp-v1" || error("$path: expected symbol-mlp-v1")
    data = bytes[9 + n:end]
    function tensor(name)
        t = header[name]
        t["dtype"] == "F32" || error("$path: $name is not F32")
        a, b = t["data_offsets"]
        values = ltoh.(reinterpret(Float32, data[a + 1:b]))
        shape = Int.(t["shape"])
        # Row-major on disk: read the transpose, then swap back.
        return length(shape) == 2 ? permutedims(reshape(values, reverse(shape)...)) : collect(values)
    end
    layers = parse(Int, info["layers"])
    dense = [Flux.Dense(tensor("$(i - 1).weight"), tensor("$(i - 1).bias"),
                        i < layers ? Flux.relu : identity) for i in 1:layers]
    model = Flux.Chain(dense...)
    Flux.testmode!(model)
    classes = readlines(splitext(path)[1] * ".alphabet.txt")
    length(classes) == parse(Int, info["classes"]) || error("$path: class count differs")
    return model, classes
end

"""
Evaluate a saved model on one split. Besides the scores over every class,
`within` restricts the argmax to the classes present in the split, which
separates confusions with absent classes (digits, letters) from the rest.
"""
function symbols_evaluate(args)
    flags = Dict(zip(args[1:2:end], args[2:2:end]))
    iseven(length(args)) && length(flags) * 2 == length(args) &&
        issubset(keys(flags), ("--model", "--features", "--out", "--split")) &&
        all(haskey.(Ref(flags), ("--model", "--features", "--out"))) || error(SYMBOLS_USAGE)
    split = get(flags, "--split", "test")
    ispath(flags["--out"]) && error("$(flags["--out"]) exists")
    manifest_path = joinpath(flags["--features"], "manifest.json")
    manifest = JSON.parsefile(manifest_path)
    manifest["features"] == "inkcommons-symbol" && manifest["features_version"] == 1 ||
        error("expected inkcommons-symbol v1 features")
    model, classes = load_symbols(flags["--model"])
    classes == String.(manifest["classes"]) || error("model and features differ in classes")
    x, y = load_split(flags["--features"], split, classes, manifest["values"])
    logits = scores(model, x)
    present = falses(length(classes))
    present[unique(y)] .= true
    within = copy(logits)
    within[.!present, :] .= -Inf32
    result = (; split, model = flags["--model"], model_sha256 = digest(flags["--model"]),
              features = flags["--features"], features_manifest_sha256 = digest(manifest_path),
              features_sha256 = manifest["sha256"], classes_present = count(present),
              all = evaluate(logits, y, classes), within = evaluate(within, y, classes))
    write(flags["--out"], JSON.json(result))
    a, w = result.all, result.within
    println("$split: $(a.samples) symbols, top-1 $(round(a.top1; digits = 4)) ",
            "top-3 $(round(a.top3; digits = 4)) macro top-1 $(round(a.macro_top1; digits = 4)); ",
            "within present classes top-1 $(round(w.top1; digits = 4))")
end

function symbols_main(args)
    !isempty(args) && args[1] == "evaluate" && return symbols_evaluate(args[2:end])
    o = symbol_options(args)
    BLAS.set_num_threads(o.threads)
    manifest_path = joinpath(o.features, "manifest.json")
    manifest = JSON.parsefile(manifest_path)
    manifest["features"] == "inkcommons-symbol" && manifest["features_version"] == 1 ||
        error("expected inkcommons-symbol v1 features")
    classes = String.(manifest["classes"])
    values = manifest["values"]
    mkdir(o.out)
    data = Dict(s => load_split(o.features, s, classes, values) for s in ("train", "valid", "test"))
    data["train"] = with_extra(data["train"], o, "train", classes, values)
    started = time()
    run = train_symbols(data["train"], data["valid"], classes, o)
    seconds = time() - started
    metrics = Dict(s => evaluate(scores(run.model, data[s][1]), data[s][2], classes)
                   for s in ("valid", "test"))
    model_path = joinpath(o.out, "symbols.safetensors")
    save_symbols(model_path, run.model, classes;
                 metadata = (features = "inkcommons-symbol", features_version = "1",
                             vocabulary = manifest["vocabulary"]))
    write(joinpath(o.out, "metrics.json"), JSON.json(metrics))
    write(joinpath(o.out, "run.json"), JSON.json((;
        script = "ml/scripts/symbols.jl", options = o, julia = string(VERSION),
        flux = string(pkgversion(Flux)), features = o.features,
        features_manifest_sha256 = digest(manifest_path),
        features_sha256 = manifest["sha256"], engine_commit = manifest["engine_commit"],
        extra_train_manifest_sha256 = isnothing(o.extra_train) ? nothing :
            digest(joinpath(o.extra_train, "manifest.json")),
        train_rows = length(data["train"][2]),
        counts = manifest["counts"], best_epoch = run.best_epoch, history = run.history,
        training_seconds = seconds, model_sha256 = digest(model_path))))
    t = metrics["test"]
    println("test top-1 $(round(t.top1; digits = 4)) top-3 $(round(t.top3; digits = 4)) ",
            "macro top-1 $(round(t.macro_top1; digits = 4))")
end

abspath(PROGRAM_FILE) == (@__FILE__) && symbols_main(ARGS)
