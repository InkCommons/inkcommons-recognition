# CPU experiments on isolated lowercase words. No test ink or decoder tuning.
include("train.jl")
include("gap_stats.jl")

# Each block covers every spelling once. Rotate through a seeded writer
# permutation, giving every spelling a different writer in each block.
function balanced_order(samples, writers, seed)
    rng = Xoshiro(seed)
    hands = shuffle!(rng, sort(unique(writers)))
    words = shuffle!(rng, sort(unique(s.truth for s in samples)))
    lookup = Dict((w, s.truth) => s for (w, s) in zip(writers, samples))
    length(lookup) == length(samples) == length(writers) == length(hands)*length(words) ||
        error("expected a complete writer × word grid")
    [lookup[(hands[mod1(i+j, length(hands))], word)]
     for j in 0:length(hands)-1 for (i,word) in enumerate(words)]
end

# Check actual labels too. The index hashes bind paths and writers, while
# the spelling lives inside each InkML file.
# `dev_ink = false`: the validation ink was not loaded (M2.13: it stays on the
# maintainer's machine), so only the adaptation spellings are checked.
function check_pools(ordered, dev, excluded; dev_ink = true)
    prompts = sort!(collect(excluded); by = w -> bytes2hex(SHA.sha256("1729:$w")))
    Set(s.truth for s in ordered) == Set(prompts[1:70]) &&
        (!dev_ink || Set(s.truth for s in dev) == Set(prompts[71:105])) ||
        error("unexpected NLUK adaptation or validation spellings")
end

# `dev_ink = false` keeps the validation split to its pinned index: `dev` is
# empty and no validation ink is read (M2.13, ml/scripts/m2_13.jl).
function adaptation_data(real, config, classes, seed, excluded; reorder = nothing, dev_ink = true)
    file = joinpath(real, "manifest.json")
    digest(file) == "2fc12a0cc53e84d23e420e98189da8edf76407abb4e286fc12ba7f61feeecec6" ||
        error("expected frozen NLUK v1 with upward Y")
    rows, indexes_sha = indexes(real, JSON.parsefile(file); nluk=true)
    indexes_sha["train/en"] == "75078e235d93007e95ad046f67bbc2180fc5529ddc07cce8352c5f14dbefa4c2" &&
        indexes_sha["valid/en"] == "8d28a4e066172f51aadfd2d40efce6b6ad21f64470b0217eb1283e0b140ab4f5" ||
        error("unexpected adaptation or validation index")
    load(split) = load_samples(rows[split], config, classes; y_up=true, reorder)
    ordered = balanced_order(load("train"), getfield.(rows["train"], :hand), seed)
    dev = dev_ink ? load("valid") : Sample[]
    check_pools(ordered, dev, excluded; dev_ink)
    data = (; real, real_sha256=digest(file), real_indexes=indexes_sha, y_up_real=true)
    return ordered, dev, data
end

function gap(synth, real, list, out)
    BLAS.set_num_threads(1)
    threads = Threads.nthreads()
    threads <= 4 || error("use at most four threads")
    excluded = exclusions(list)
    chars = collect('a':'z')
    classes = Dict(c => i for (i,c) in enumerate(chars))
    config = FeatureConfig(step=0.15f0)
    seed = 7
    path = joinpath(synth, "manifest.json")
    manifest = JSON.parsefile(path)
    manifest["config"]["word_probability"] == 1 || error("expected words only")
    groups, hashes = indexes(synth, manifest)
    function synthetic(split)
        entries = filter(e -> eligible(read_inkml(read(e.path, String)).truth, excluded), groups[split])
        load_samples(entries, config, classes)
    end
    train, valid = synthetic("train"), synthetic("valid")
    common = (; synth, synth_sha256=digest(path), synth_indexes=hashes, excluded_sha256=NLUK_SHA,
        julia=string(VERSION), flux=string(pkgversion(Flux)), seed, threads, blas_threads=1,
        training_commit=readchomp(`git -C $ROOT rev-parse HEAD`), script_sha256=digest(@__FILE__),
        config, layers=2, hidden=64, blank_bias=4f0, alphabet=String(chars), optimizer="Adam",
        batch_size=32, clip_norm=5f0, patience=4, decoder="greedy")
    model = CtcModel(length(chars)+1; common.layers, common.hidden, seed)
    for direction in (model.encoder[1].forward, model.encoder[1].backward)
        direction.cell.Wi[:, 1:2] ./= config.step
    end
    model.head.bias[end] = common.blank_bias
    function fit(initial, name, training, validation, settings)
        println(name)
        opts = (; common..., settings..., out=joinpath(out, name),
                train_ids=[s.id for s in training], valid_ids=[s.id for s in validation])
        first(fit_samples!(deepcopy(initial), opts, training, validation, chars, config,
                           "inkcommons/gap-$name"))
    end
    scratch = (; epochs=14, learning_rate=0.003f0)
    base = fit(model, "synthetic", train, valid, scratch)
    real == "-" && return
    ordered, dev, data = adaptation_data(real, config, classes, seed, excluded)
    fine = (; data..., epochs=8, learning_rate=0.001f0,
            base_sha256=digest(joinpath(out,"synthetic","model.safetensors")))
    for n in (70, 280, 1155, 2310)
        fit(base, "ft-$n", ordered[1:n], dev, (; fine..., real_count=n))
    end
    # Matched real exposure. The first 2310 IDs are real, the rest synthetic.
    replay = shuffle!(Xoshiro(seed), copy(train))[1:1155]
    fit(base, "mixed", [ordered; replay], dev, (; fine..., real_count=length(ordered)))
    fit(model, "real", ordered, dev, (; data..., scratch..., real_count=length(ordered)))
end

if abspath(PROGRAM_FILE) == @__FILE__
    length(ARGS) == 4 || error("gap.jl SYNTH PLUCOLL_OR_DASH NLUK.txt NEW_OUT")
    gap(ARGS...)
end
