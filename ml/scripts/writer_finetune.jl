#!/usr/bin/env -S julia --project=ml
# M5.1h. Fine-tune every layer of a checkpoint on one writer's confirmed words,
# with fresh geometric augmentation each epoch and a bounded, seeded replay of
# the original training corpora so the model keeps reading other writers.
# Run from the repository root with julia --project=ml ml/scripts/writer_finetune.jl --help
include("train.jl")

const FINETUNE_USAGE = """
writer_finetune.jl --base DIR --out NEW_DIR [--writer DIR [--train IDS.txt] --writer-ink own]
    [--synth CORPUS --synth-fr 0 --synth-en 0] [--real PLUCOLL --real-count 0]
    [--extra CORPUS --extra-fr 0 --extra-en 0] [--numeric CORPUS --numeric-fr 0 --numeric-en 0]
    [--copies 8] [--strength 1] [--epochs 8] [--rate 0.0005] [--freeze 0]
    [--batch-size 16] [--seed 7] [--keep-epochs 0]
--base holds model.safetensors and model.alphabet.txt. --writer holds refs.tsv
(id TAB text) and one <id>.inkml per row with downward Y, as written by the
capture page. --train lists the writer ids to use, one per line (default all).
--writer-ink own states that --writer holds the maintainer's own ink. Volunteer
words (inkcommons-volunteer-words-v1, the default) are refused: the dataset
register prohibits their use for training.
Without --writer the run continues training on replay only.
--keep-epochs 1 also saves epoch-<N>/model.safetensors after every epoch.
--synth and --extra are inksynth corpora (for example targeted words with
capitals, ligatures and cedillas) and --real a PluColl NLUK corpus. Replay
draws from their train splits once, with the seed. Keep private ink and every output
outside the repository. Build inkcommons-preprocess-ffi in release mode first.
"""

function finetune_options(args)
    iseven(length(args)) || error(FINETUNE_USAGE)
    flags = Dict(zip(args[1:2:end], args[2:2:end]))
    length(flags) * 2 == length(args) || error("duplicate argument")
    take(key, default) = pop!(flags, key, default)
    int(key, default) = parse(Int, take(key, string(default)))
    real32(key, default) = parse(Float32, take(key, string(default)))
    opts = (base = take("--base", nothing), writer = take("--writer", nothing),
            out = take("--out", nothing), train = take("--train", nothing),
            synth = take("--synth", nothing), synth_fr = int("--synth-fr", 0),
            synth_en = int("--synth-en", 0), extra = take("--extra", nothing),
            extra_fr = int("--extra-fr", 0), extra_en = int("--extra-en", 0),
            numeric = take("--numeric", nothing),
            numeric_fr = int("--numeric-fr", 0), numeric_en = int("--numeric-en", 0),
            keep_epochs = int("--keep-epochs", 0),
            writer_ink = take("--writer-ink", "volunteer"),
            real = take("--real", nothing),
            real_count = int("--real-count", 0), copies = int("--copies", 8),
            strength = real32("--strength", 1), epochs = int("--epochs", 8),
            rate = real32("--rate", 0.0005), freeze = int("--freeze", 0),
            batch_size = int("--batch-size", 16), seed = parse(UInt64, take("--seed", "7")))
    isempty(flags) && !any(isnothing, (opts.base, opts.out)) &&
        min(opts.synth_fr, opts.synth_en, opts.extra_fr, opts.extra_en, opts.numeric_fr, opts.numeric_en,
            opts.real_count, opts.copies, opts.freeze) >= 0 && opts.keep_epochs in (0, 1) &&
        min(opts.epochs, opts.batch_size) > 0 && 0 < opts.rate < 1 &&
        0 <= opts.strength <= 2 || error(FINETUNE_USAGE)
    opts.writer_ink in ("own", "volunteer") || error("--writer-ink must be own or volunteer")
    # Volunteer words (inkcommons-volunteer-words-v1) never train: the dataset
    # register refuses them. Only the maintainer's own ink may be fine-tuned on.
    !isnothing(opts.writer) && opts.writer_ink == "volunteer" && require_training(WORDS_DATASET)
    isnothing(opts.synth) && opts.synth_fr + opts.synth_en > 0 && error("--synth-fr/en need --synth")
    isnothing(opts.writer) && !isnothing(opts.train) && error("--train needs --writer")
    isnothing(opts.real) && opts.real_count > 0 && error("--real-count needs --real")
    isnothing(opts.extra) && opts.extra_fr + opts.extra_en > 0 && error("--extra-fr/en need --extra")
    !isnothing(opts.extra) && opts.extra == opts.synth && error("--extra must differ from --synth")
    isnothing(opts.numeric) && opts.numeric_fr + opts.numeric_en > 0 && error("--numeric-fr/en need --numeric")
    !isnothing(opts.numeric) && opts.numeric in (opts.synth, opts.extra) && error("--numeric must differ from --synth and --extra")
    return opts
end

"""
    augment_ink(rng, xy, offsets; strength = 1)

Random similarity of one word: scale (±15 %), aspect (±10 %), slant shear
(±0.25), rotation (±4°), smoothed jitter (about 1 % of the height) and a
sampling warp that drops up to 10 % of inner points per stroke. Features
ignore time, so dropping points stands in for small time warps. Returns new
arrays and leaves the inputs untouched. Strength 0 returns copies.
"""
function augment_ink(rng, xy::AbstractMatrix, offsets::AbstractVector{<:Integer}; strength = 1f0)
    s = Float32(strength)
    xy = Float32.(xy)
    size(xy, 2) == 0 && return xy, collect(Int, offsets)
    lo, hi = extrema(xy; dims = 2)
    centre = (lo .+ hi) ./ 2
    height = max(hi[2] - lo[2], 1f-6)
    u() = 2rand(rng, Float32) - 1
    scale, aspect = exp(0.15f0 * s * u()), exp(0.10f0 * s * u())
    shear, angle = 0.25f0 * s * u(), deg2rad(4f0) * s * u()
    sigma = 0.012f0 * s * height
    A = [cos(angle) -sin(angle); sin(angle) cos(angle)] * [1 -shear; 0 1] *
        [scale*aspect 0; 0 scale/aspect]
    points, out = Vector{Float32}[], [0]
    for k in 1:length(offsets)-1
        first, last = offsets[k] + 1, offsets[k+1]
        jitter = zeros(Float32, 2)
        for i in first:last
            i == first || i == last || rand(rng, Float32) >= 0.1f0 * s || continue
            jitter .= 0.8f0 .* jitter .+ 0.4f0 .* sigma .* randn(rng, Float32, 2)
            push!(points, A * (xy[:, i] .- centre) .+ centre .+ jitter)
        end
        push!(out, length(points))
    end
    return reduce(hcat, points; init = zeros(Float32, 2, 0)), out
end

struct WriterInk
    id::String
    truth::String
    xy::Matrix{Float32}
    offsets::Vector{Int}
    labels::Vector{Int}
end

function load_writer(dir, classes; ids = nothing)
    rows = [split(line, '\t'; limit = 2) for line in eachline(joinpath(dir, "refs.tsv")) if !isempty(line)]
    all(r -> length(r) == 2 && occursin(r"^[\w.-]+$", r[1]), rows) || error("invalid refs.tsv")
    allunique(first.(rows)) || error("duplicate writer id")
    if !isnothing(ids)
        issubset(ids, first.(rows)) || error("unknown writer id in train list")
        rows = filter(r -> r[1] in ids, rows)
    end
    isempty(rows) && error("no writer words")
    map(rows) do (id, text)
        truth = Base.Unicode.normalize(String(text), :NFC)
        doc = read_inkml(read(joinpath(dir, "$id.inkml"), String))
        missing_chars = setdiff(Set(truth), keys(classes))
        isempty(missing_chars) || error("$id: characters outside the alphabet: $(join(missing_chars))")
        WriterInk(String(id), truth, Float32.(doc.xy), Int.(doc.offsets), [classes[c] for c in truth])
    end
end

function writer_sample(w::WriterInk, config, n, rng = nothing; strength = 1f0)
    xy, offsets = isnothing(rng) ? (w.xy, w.offsets) : augment_ink(rng, w.xy, w.offsets; strength)
    features = preprocess(xy, offsets; config).features
    repeats = count(j -> w.labels[j] == w.labels[j-1], 2:length(w.labels))
    length(w.labels) + repeats <= size(features, 2) || return nothing
    return Sample(-n, w.truth, features, w.labels)
end

# Draw a fixed replay subset per language from a corpus train split.
function replay_draw(entries, counts::Dict, rng)
    pool = shuffle!(rng, copy(entries))
    picked = eltype(entries)[]
    for (language, n) in sort!(collect(counts))
        available = filter(e -> e.language == language, pool)
        n <= length(available) || error("only $(length(available)) $language replay samples")
        append!(picked, available[1:n])
    end
    return picked
end

function load_replay(opts, config, classes, rng)
    samples, hashes = Sample[], Dict{String,Any}()
    for (corpus, counts, nluk) in ((opts.synth, Dict("fr" => opts.synth_fr, "en" => opts.synth_en), false),
                                   (opts.extra, Dict("fr" => opts.extra_fr, "en" => opts.extra_en), false),
                                   (opts.numeric, Dict("fr" => opts.numeric_fr, "en" => opts.numeric_en), false),
                                   (opts.real, Dict("en" => opts.real_count), true))
        (isnothing(corpus) || sum(values(counts)) == 0) && continue
        manifest = joinpath(corpus, "manifest.json")
        groups, index = indexes(corpus, JSON.parsefile(manifest); nluk)
        entries = replay_draw(groups["train"], filter(p -> p.second > 0, counts), rng)
        append!(samples, load_samples(entries, config, classes; y_up = nluk))
        hashes[corpus] = (; manifest_sha256 = digest(manifest), index_sha256 = index,
                          ids = [e.id for e in entries])
    end
    return samples, hashes
end

function finetune(opts)
    BLAS.set_num_threads(1)
    weights = joinpath(opts.base, "model.safetensors")
    labels = joinpath(opts.base, "model.alphabet.txt")
    alphabet = readlines(labels)
    last(alphabet) == "<blank>" && all(c -> length(c) == 1, alphabet[1:end-1]) ||
        error("expected one scalar per class and a final blank")
    chars = only.(alphabet[1:end-1])
    classes = Dict(c => i for (i, c) in enumerate(chars))
    header = open(io -> JSON.parse(read(io, Int(ltoh(read(io, UInt64))))), weights)
    info = header["__metadata__"]
    info["architecture"] == "bilstm-ctc-v1" || error("unsupported architecture")
    layers, hidden = parse(Int, info["layers"]), parse(Int, info["hidden"])
    opts.freeze <= layers || error("cannot freeze more than $layers layers")
    config = FeatureConfig(step = parse(Float32, info["step"]),
                           baseline = parse(Float32, info["baseline"]),
                           slant = parse(Float32, info["slant"]))
    model = CtcModel(length(alphabet); layers, hidden, seed = opts.seed)
    restore!(model, weights)
    ids = isnothing(opts.train) ? nothing : filter(!isempty, strip.(readlines(opts.train)))
    writer = isnothing(opts.writer) ? WriterInk[] : load_writer(opts.writer, classes; ids)
    rng = Xoshiro(opts.seed)
    replay, replay_inputs = load_replay(opts, config, classes, rng)
    isempty(writer) && isempty(replay) && error("nothing to train on")
    training_commit = readchomp(`git -C $ROOT rev-parse HEAD`)
    settings = (; opts..., base_sha256 = digest(weights), alphabet_sha256 = digest(labels),
                writer_refs_sha256 = isnothing(opts.writer) ? nothing : digest(joinpath(opts.writer, "refs.tsv")),
                writer_ink_sha256 = bytes2hex(SHA.sha256(join(digest(joinpath(opts.writer, "$(w.id).inkml"))
                                                              for w in writer))),
                writer_words = length(writer), replay = replay_inputs, replay_count = length(replay),
                training_commit, script_sha256 = digest(@__FILE__), julia = string(VERSION),
                flux = string(pkgversion(Flux)), threads = Threads.nthreads(), blas_threads = 1,
                config, optimizer = "Adam", clip_norm = 5f0, decoder = "none")
    mkpath(dirname(abspath(opts.out)))
    mkdir(opts.out)
    history = NamedTuple[]
    record() = write(joinpath(opts.out, "run.json"), JSON.json((; settings, history)))
    record()
    function save(dir, epoch)
        mkpath(dir)
        params = reduce(vcat, vec.(Flux.trainables(model)))
        version = bytes2hex(SHA.sha256(reinterpret(UInt8, params)))[1:12] * "-$epoch"
        metadata = (; id = "inkcommons/writer-finetune", version,
                    languages = split(get(info, "languages", "fr,en"), ','), training_commit)
        save_model(joinpath(dir, "model.safetensors"), model, alphabet; metadata, config)
        read(joinpath(dir, "model.alphabet.txt")) == read(labels) || error("alphabet changed")
    end
    rule = Flux.OptimiserChain(Flux.ClipNorm(settings.clip_norm), Flux.Adam(opts.rate))
    state = Flux.setup(rule, model)
    for i in 1:opts.freeze
        Flux.freeze!(state.encoder.layers[i])
    end
    println("$(length(writer)) writer words × $(1 + opts.copies), $(length(replay)) replay samples")
    flush(stdout)
    for epoch in 1:opts.epochs
        start = time()
        own = Sample[]
        for (n, w) in enumerate(writer), copy in 0:opts.copies
            s = writer_sample(w, config, n, copy == 0 ? nothing : rng; opts.strength)
            isnothing(s) || push!(own, s)
        end
        loss = train_epoch!(model, state, sort([own; replay]; by = frames), opts.batch_size, rng)
        push!(history, (; epoch, loss, writer_samples = length(own), seconds = time() - start))
        record()
        opts.keep_epochs == 1 && save(joinpath(opts.out, "epoch-$epoch"), epoch)
        println("epoch $epoch  loss $loss  seconds $(round(time() - start; digits = 1))")
        flush(stdout)
    end
    save(opts.out, opts.epochs)
    return model
end

if abspath(PROGRAM_FILE) == @__FILE__
    "--help" in ARGS && (print(FINETUNE_USAGE); exit())
    finetune(finetune_options(ARGS))
end
