# Paired full-alphabet continuations from a shared tablet pretraining run.
include("gap.jl")

function audit_text(prompts, excluded)
    hits = [m.match for s in prompts for m in eachmatch(r"\p{L}+", lowercase(s))
            if m.match in excluded]
    isempty(hits) || error("found $(length(hits)) forbidden NLUK tokens")
    return length(hits)
end

function full_setup(synth, real, list, texts, out, seed)
    BLAS.set_num_threads(1)
    threads = Threads.nthreads()
    threads <= 4 || error("use at most four threads")
    excluded = exclusions(list)
    path = joinpath(synth, "manifest.json")
    manifest = JSON.parsefile(path)
    manifest["exclude_nluk_tokens"]["sha256"] == NLUK_SHA &&
        manifest["texts_sha256"] == digest(texts) || error("unexpected prompt filter or source")
    groups, hashes = indexes(synth, manifest)
    chars = repertoire(texts)
    classes = Dict(c => i for (i,c) in enumerate(chars))
    config = FeatureConfig(step=0.15f0)
    train, valid = (load_samples(groups[k], config, classes) for k in ("train", "valid"))
    audit = Dict(k => audit_text((s.truth for s in pool), excluded)
                 for (k, pool) in (("train", train), ("valid", valid)))
    ordered, dev, data = adaptation_data(real, config, classes, seed, excluded)
    common = (; synth, synth_sha256=digest(path), synth_indexes=hashes, texts, texts_sha256=digest(texts),
        excluded_sha256=NLUK_SHA, audit, julia=string(VERSION), flux=string(pkgversion(Flux)),
        training_commit=readchomp(`git -C $ROOT rev-parse HEAD`), script_sha256=digest(@__FILE__),
        seed, threads, blas_threads=1, config, layers=3, hidden=64, blank_bias=4f0,
        optimizer="Adam", batch_size=32, clip_norm=5f0, fixed_epochs=true, decoder="greedy")
    model = CtcModel(length(chars)+1; common.layers, common.hidden, seed)
    for direction in (model.encoder[1].forward, model.encoder[1].backward)
        direction.cell.Wi[:, 1:2] ./= config.step
    end
    model.head.bias[end] = common.blank_bias
    function fit(initial, name, training, validation, settings)
        println(name)
        opts = (; common..., settings..., out=joinpath(out, name), patience=settings.epochs,
                train_ids=[s.id for s in training], valid_ids=[s.id for s in validation])
        first(fit_samples!(deepcopy(initial), opts, training, validation, chars, config,
                           "inkcommons/full-$name"))
    end
    return (; common, model, fit, train, valid, ordered, dev, data, chars, excluded)
end

function full_model(synth, real, list, texts, out, seed)
    (; model, fit, train, valid, ordered, dev, data) = full_setup(synth, real, list, texts, out, seed)
    base = fit(model, "base", train, valid, (; epochs=12, learning_rate=0.003f0))
    fine = (; epochs=6, learning_rate=0.001f0,
            base_sha256=digest(joinpath(out,"base","model.safetensors")))
    replay = shuffle!(Xoshiro(seed), copy(train))
    fit(base, "mixed", [ordered; replay[1:1155]], dev, (; fine..., data..., real_count=length(ordered)))
    fit(base, "synthetic", replay[1:length(ordered)+1155], valid, (; fine..., real_count=0))
end

if abspath(PROGRAM_FILE) == @__FILE__
    length(ARGS) == 6 || error("full_model.jl TABLET PLUCOLL NLUK.txt TEXTS.toml NEW_OUT SEED")
    full_model(ARGS[1:5]..., parse(Int, ARGS[6]))
end
