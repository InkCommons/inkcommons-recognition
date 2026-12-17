#!/usr/bin/env -S julia --project=ml
# Run from the repository root with julia --project=ml ml/scripts/train.jl --help
using LinearAlgebra: BLAS
include("corpus.jl")
include("batches.jl")

# Inverse of save_model for a trusted local v1 export with the same architecture.
function restore!(model, path)
    open(path) do io
        header = JSON.parse(read(io, Int(ltoh(read(io, UInt64)))))
        start = position(io)
        for (name, tensor) in InkCommonsML.model_tensors(model)
            info = header[name]
            first, last = info["data_offsets"]
            info["dtype"] == "F32" && Tuple(info["shape"]) == size(tensor) &&
                last - first == sizeof(tensor) || error("incompatible tensor $name")
            seek(io, start + first)
            values = reinterpret(Float32, ltoh.(read!(io, Vector{UInt32}(undef, length(tensor)))))
            tensor .= ndims(tensor) == 1 ? values : permutedims(reshape(values, reverse(size(tensor))))
        end
    end
end

const USAGE = """
train.jl --corpus DIR --out NEW_DIR [--epochs 40] [--batch-size 32] [--seed 7]
         [--threads 1] [--patience 10] [--step 0.15] [--texts data/texts.toml]
Build inkcommons-preprocess-ffi and inkcommons-eval in release mode first.
"""

function options(args)
    iseven(length(args)) || error(USAGE)
    flags = Dict(zip(args[1:2:end], args[2:2:end]))
    length(flags) * 2 == length(args) || error("duplicate argument")
    corpus = pop!(flags, "--corpus", nothing)
    out = pop!(flags, "--out", nothing)
    texts = pop!(flags, "--texts", joinpath(ROOT, "data", "texts.toml"))
    seed = parse(UInt64, pop!(flags, "--seed", "7"))
    threads = parse(Int, pop!(flags, "--threads", string(Threads.nthreads())))
    epochs = parse(Int, pop!(flags, "--epochs", "40"))
    patience = parse(Int, pop!(flags, "--patience", "10"))
    batch_size = parse(Int, pop!(flags, "--batch-size", "32"))
    step = parse(Float32, pop!(flags, "--step", "0.15"))
    isempty(flags) && !isnothing(corpus) && !isnothing(out) &&
        min(threads, epochs, patience, batch_size) > 0 && isfinite(step) && step > 0 ||
        error(USAGE)
    return (; corpus, out, texts, threads, seed, epochs, patience, batch_size, step)
end

function predictions(model, samples, chars, path)
    alphabet = [chars; '\0'] # the blank is removed by index
    hyps = Vector{String}(undef, length(samples))
    Threads.@threads for j in eachindex(samples)
        scores = model(samples[j].features)
        hyps[j] = ctc_greedy_decode(scores, alphabet; blank = length(alphabet))
    end
    open(path, "w") do io
        for (s, hyp) in zip(samples, hyps)
            println(io, s.id, '\t', hyp)
        end
    end
end

# Use inkrec's strict normalization and micro-average, without rounding ties.
function validation_cer(inkrec, refs, hyps)
    row = split(readlines(`$inkrec score $refs $hyps`)[2], '\t')
    row[2] == "strict" && row[4] == "0" || error("invalid validation score")
    return parse(Int, row[5]) / parse(Int, row[6])
end

# Keep a small numerical reference for the trained checkpoint in addition
# to the full-split greedy transcripts. Use the first index row per group.
function probe(model, sample)
    x = sample.features
    return (; id = sample.id, features = collect(eachcol(x)),
            logits = vec(logits(model, x)), log_probs = vec(model(x)))
end

function train(opts)
    BLAS.set_num_threads(1)
    (; corpus, out, texts, seed, epochs, patience, batch_size, step) = opts
    isfile(INKREC) || error(USAGE)
    manifest_path = joinpath(corpus, "manifest.json")
    manifest = JSON.parsefile(manifest_path)
    manifest["texts_sha256"] == digest(texts) || error("wrong prompt source")
    groups, hashes = indexes(corpus, manifest)
    chars = repertoire(texts)
    alphabet = [string.(chars); "<blank>"]
    config = FeatureConfig(; step)
    training_commit = readchomp(`git -C $ROOT rev-parse HEAD`)
    settings = (; opts..., training_commit, julia = string(VERSION), flux = string(pkgversion(Flux)),
                manifest_sha256 = digest(manifest_path), index_sha256 = hashes,
                texts_sha256 = manifest["texts_sha256"], classes = length(alphabet),
                features_version = config.version, baseline = config.baseline, slant = config.slant,
                layers = 3, hidden = 64, blank_bias = 4f0, learning_rate = 0.003f0, clip_norm = 5f0,
                optimizer = "Adam", decoder = "greedy", blas_threads = BLAS.get_num_threads())
    model = CtcModel(length(alphabet); settings.layers, settings.hidden, seed)
    # Start with similarly scaled displacements and stroke flags. Scale the
    # input weights themselves so the exported model needs no extra transform.
    for direction in (model.encoder[1].forward, model.encoder[1].backward)
        direction.cell.Wi[:, 1:2] ./= step
    end
    model.head.bias[end] = settings.blank_bias
    best_model, valid = fit!(model, settings, groups, chars, config, "inkcommons/synthetic-ctc")
    # Test ink and labels are opened only after the checkpoint is frozen.
    classes = Dict(c => i for (i, c) in enumerate(chars))
    test = load_samples(groups["test"], config, classes)
    predictions(best_model, test, chars, joinpath(out, "test.tsv"))
    probes = [probe(best_model, samples[findfirst(e -> e.language == lang, groups[split])])
              for (split, samples) in (("valid", valid), ("test", test)) for lang in LANGUAGES]
    write(joinpath(out, "probes.json"), JSON.json(probes))
end

function fit!(model, settings, groups, chars, config, model_id; y_up = false)
    classes = Dict(c => i for (i, c) in enumerate(chars))
    training = load_samples(groups["train"], config, classes; y_up)
    valid = load_samples(groups["valid"], config, classes; y_up)
    fit_samples!(model, settings, training, valid, chars, config, model_id)
end

function fit_samples!(model, settings, training, valid, chars, config, model_id)
    (; out, seed, batch_size, epochs, patience, training_commit) = settings
    training = sort(training; by = frames)
    alphabet = [string.(chars); "<blank>"]
    mkpath(dirname(abspath(out)))
    mkdir(out)
    history = NamedTuple[]
    record(best) = write(joinpath(out, "run.json"), JSON.json((; settings, history, best)))
    record(nothing)
    refs, hyps = joinpath(out, "refs.tsv"), joinpath(out, "hyps.tsv")
    open(refs, "w") do io
        for s in valid
            println(io, s.id, '\t', s.truth)
        end
    end
    println("$(length(training)) training samples, $(sum(frames, training)) frames, ",
            "$(length(valid)) validation samples, $(length(alphabet)) classes")
    flush(stdout)
    rule = Flux.OptimiserChain(Flux.ClipNorm(settings.clip_norm), Flux.Adam(settings.learning_rate))
    opt = Flux.setup(rule, model)
    rng = Xoshiro(seed)
    best_cer, best_epoch = Inf, 0
    best_model = deepcopy(model)
    weights = joinpath(out, "model.safetensors")
    for epoch in 1:epochs
        start = time()
        loss = train_epoch!(model, opt, training, batch_size, rng)
        predictions(model, valid, chars, hyps)
        cer = validation_cer(INKREC, refs, hyps)
        # Matched-budget experiments always use the last update.
        if get(settings, :fixed_epochs, false) || cer < best_cer
            best_cer, best_epoch = cer, epoch
            best_model = deepcopy(model)
            params = reduce(vcat, vec.(Flux.trainables(model)))
            version = bytes2hex(SHA.sha256(reinterpret(UInt8, params)))[1:12] * "-$epoch"
            metadata = (; id = model_id, version, languages = LANGUAGES,
                        training_commit)
            save_model(weights, model, alphabet; metadata, config)
            cp(hyps, joinpath(out, "valid.tsv"); force = true)
        end
        seconds = time() - start
        push!(history, (; epoch, loss, cer, seconds))
        record((; epoch = best_epoch, cer = best_cer, sha256 = digest(weights)))
        println("epoch $epoch  loss $loss  valid CER $cer  best $best_epoch  seconds $seconds")
        flush(stdout)
        epoch - best_epoch >= patience && break
    end
    return best_model, valid
end

if abspath(PROGRAM_FILE) == @__FILE__
    "--help" in ARGS && (print(USAGE); exit())
    opts = options(ARGS)
    if opts.threads != Threads.nthreads()
        run(`$(Base.julia_cmd()) --project=$(dirname(@__DIR__)) --threads=$(opts.threads) $PROGRAM_FILE $ARGS`)
    else
        train(opts)
    end
end
