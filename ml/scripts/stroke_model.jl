#!/usr/bin/env -S julia --project=ml
# Run from the repository root with julia --project=ml ml/scripts/stroke_model.jl --help
#
# M8.8: the two classifiers of the stroke model over the features written by
# `inkrec math-pairs` (inkcommons_recognizer::stroke_graph, v1): stroke pairs
# (none, merge or a relation in either direction) and symbols in context.
# Same MLP and training loop as the M8.7 symbol classifier.
include("symbols.jl")
include("corpus.jl")

const STROKE_USAGE = """
stroke_model.jl pairs|context --features DIR --out NEW_DIR [symbols.jl training options]
stroke_model.jl evaluate --model context.safetensors --features DIR --out NEW_FILE [--split valid]
DIR comes from inkrec math-pairs. Training uses train, early stopping valid,
and the report test. --extra-train DIR (context only) adds the train context
rows of DIR, for example real Detexify symbols. --init, --mix, --mix-share and
--keep (symbols.jl) fine-tune a saved model with minibatches of a second
feature directory, for example real formulas (M8.11d). --extend-classes yes
(M8.12) starts a vocabulary v2 model from a v1 --init: the v1 output rows are
copied, the new classes start fresh; a --mix of v1 features is accepted.
--replay DIR --replay-share S (symbols.jl) adds minibatches of the data the
--init model learnt, against forgetting (M8.12). evaluate scores a context
model on the context rows of one split of DIR, over every class and over the
classes present in the split only.
The train rows of --mix, --replay and --extra-train must pass the dataset
register, as named by dataset_sources in their manifest; held-out splits and
manifests without the field are refused (docs/data/math-capture.md).
"""

# Splits of a registered corpus that never feed training (held-out rule).
const HELD_OUT_SPLITS = ("valid", "test")
const REGENERATE = "rebuild it with the current inkrec: math-pairs on the corpus, " *
                   "and for real ink math-align and math-augment first " *
                   "(docs/data/math-capture.md#training-on-real-formulas)"

"""
    require_feature_sources(dir, flag; register = REGISTER)

Refuse the train rows of the feature directory `dir` (given with `flag`)
unless the `dataset_sources.train` field of its manifest, written by
`inkrec math-pairs`, names their source: every registered dataset there must
pass the dataset register (`require_training`, the mirror of
manifest::training_refusal) and come from a split other than `valid` or
`test`. An empty list is synthetic ink only (inksynth: prompt sources, not
datasets); bundled converter fixtures are synthetic too. A manifest without
the field, or with an unknown provenance (`null`), is refused.
"""
function require_feature_sources(dir, flag; register = REGISTER)
    m = JSON.parsefile(joinpath(dir, "manifest.json"))
    sources = get(m, "dataset_sources", nothing)
    sources isa AbstractDict ||
        error("$flag $dir: the features manifest records no dataset_sources; $REGENERATE")
    train = get(sources, "train", nothing)
    train isa AbstractVector ||
        error("$flag $dir: the source of the train rows is unknown (dataset_sources.train " *
              "is $(something(train, "null"))); $REGENERATE")
    for s in train
        id, split = get(s, "id", nothing), get(s, "split", nothing)
        id isa AbstractString && split isa AbstractString ||
            error("$flag $dir: a dataset_sources.train entry has no id or split; $REGENERATE")
        get(s, "synthetic", false) === true && startswith(id, "fixture-") && continue
        why = training_refusal(id; register)
        isnothing(why) || error("$flag $dir: $why")
        split in HELD_OUT_SPLITS &&
            error("$flag $dir: its train rows come from the $split split of $id, which is held out")
    end
    return nothing
end

"""
Per class `[predicted, correct]`: precision is `correct / predicted`.
"""
function precision_counts(logits, y, classes)
    counts = Dict(c => [0, 0] for c in classes)
    for (i, c) in enumerate(y)
        p = argmax(view(logits, :, i))
        counts[classes[p]][1] += 1
        counts[classes[p]][2] += p == c
    end
    return counts
end

"""
Merge decisions as a binary task: precision and recall of `merge`, the edge
that segmentation keeps.
"""
function merge_scores(logits, y, classes)
    m = findfirst(==("merge"), classes)
    isnothing(m) && return nothing
    predicted = [argmax(view(logits, :, i)) == m for i in axes(logits, 2)]
    truth = y .== m
    tp = count(predicted .& truth)
    return (; precision = tp / max(count(predicted), 1), recall = tp / max(count(truth), 1),
            pairs = length(y), merges = count(truth))
end

function context_evaluate(args)
    flags = Dict(zip(args[1:2:end], args[2:2:end]))
    iseven(length(args)) && length(flags) * 2 == length(args) &&
        issubset(keys(flags), ("--model", "--features", "--out", "--split")) &&
        all(haskey.(Ref(flags), ("--model", "--features", "--out"))) || error(STROKE_USAGE)
    split = get(flags, "--split", "valid")
    ispath(flags["--out"]) && error("$(flags["--out"]) exists")
    manifest_path = joinpath(flags["--features"], "manifest.json")
    manifest = JSON.parsefile(manifest_path)
    manifest["features"] == "inkcommons-stroke-graph" && manifest["features_version"] == 1 ||
        error("expected inkcommons-stroke-graph v1 features")
    model, classes = load_symbols(flags["--model"])
    classes == String.(manifest["classes"]) || error("model and features differ in classes")
    x, y = load_split(flags["--features"], "$split.context", classes, manifest["context_values"])
    logits = scores(model, x)
    present = falses(length(classes))
    present[unique(y)] .= true
    within = copy(logits)
    within[.!present, :] .= -Inf32
    result = (; split, model = flags["--model"], model_sha256 = digest(flags["--model"]),
              features = flags["--features"], features_manifest_sha256 = digest(manifest_path),
              classes_present = count(present), all = evaluate(logits, y, classes),
              within = evaluate(within, y, classes))
    write(flags["--out"], JSON.json(result))
    println("$split: $(result.all.samples) symbols, top-1 $(round(result.all.top1; digits = 4)) ",
            "within present classes $(round(result.within.top1; digits = 4))")
end

function stroke_main(args)
    !isempty(args) && args[1] == "evaluate" && return context_evaluate(args[2:end])
    !isempty(args) && args[1] in ("pairs", "context") || error(STROKE_USAGE)
    kind = args[1]
    o = symbol_options(args[2:end])
    BLAS.set_num_threads(o.threads)
    manifest_path = joinpath(o.features, "manifest.json")
    manifest = JSON.parsefile(manifest_path)
    manifest["features"] == "inkcommons-stroke-graph" && manifest["features_version"] == 1 ||
        error("expected inkcommons-stroke-graph v1 features")
    classes = String.(manifest[kind == "pairs" ? "pair_labels" : "classes"])
    values = manifest[kind == "pairs" ? "pair_values" : "context_values"]
    kind == "pairs" && !isnothing(o.extra_train) && error("--extra-train applies to context only")
    # Every second source of training rows passes the register first.
    for (flag, dir) in (("--mix", o.mix), ("--replay", o.replay), ("--extra-train", o.extra_train))
        isnothing(dir) || require_feature_sources(dir, flag)
    end
    mkdir(o.out)
    data = Dict(s => load_split(o.features, "$s.$kind", classes, values)
                for s in ("train", "valid", "test"))
    kind == "context" && (data["train"] = with_extra(data["train"], o, "train.context", classes, values))
    # A mix or replay may name an earlier vocabulary (v1 formulas for a v2
    # model, M8.12): its classes must then be the first ones.
    function second(dir, flag)
        isnothing(dir) && return nothing
        m = JSON.parsefile(joinpath(dir, "manifest.json"))
        key = kind == "pairs" ? "pair_labels" : "classes"
        own = String.(m[key])
        m["features"] == manifest["features"] &&
            m["features_version"] == manifest["features_version"] &&
            length(own) <= length(classes) && classes[1:length(own)] == own ||
            error("$flag features differ from --features")
        load_split(dir, "train.$kind", classes, values)
    end
    mix = second(o.mix, "--mix")
    replay = second(o.replay, "--replay")
    started = time()
    run = train_symbols(data["train"], data["valid"], classes, o; init = o.init, mix, replay)
    seconds = time() - started
    metrics = Dict(map(("valid", "test")) do s
        logits = scores(run.model, data[s][1])
        s => (; evaluate(logits, data[s][2], classes)...,
              precision = precision_counts(logits, data[s][2], classes),
              merge = merge_scores(logits, data[s][2], classes))
    end)
    model_path = joinpath(o.out, "$kind.safetensors")
    save_symbols(model_path, run.model, classes;
                 metadata = (features = "inkcommons-stroke-graph", features_version = "1",
                             kind, vocabulary = manifest["vocabulary"]))
    write(joinpath(o.out, "metrics.json"), JSON.json(metrics))
    write(joinpath(o.out, "run.json"), JSON.json((;
        script = "ml/scripts/stroke_model.jl", kind, options = o, julia = string(VERSION),
        flux = string(pkgversion(Flux)), features = o.features,
        features_manifest_sha256 = digest(manifest_path),
        features_sha256 = manifest["sha256"], engine_commit = manifest["engine_commit"],
        extra_train_manifest_sha256 = isnothing(o.extra_train) ? nothing :
            digest(joinpath(o.extra_train, "manifest.json")),
        init_sha256 = isnothing(o.init) ? nothing : digest(o.init),
        mix_manifest_sha256 = isnothing(o.mix) ? nothing : digest(joinpath(o.mix, "manifest.json")),
        replay_manifest_sha256 = isnothing(o.replay) ? nothing :
            digest(joinpath(o.replay, "manifest.json")),
        mix_rows = isnothing(mix) ? 0 : length(mix[2]),
        train_rows = length(data["train"][2]),
        counts = manifest["counts"], best_epoch = run.best_epoch, history = run.history,
        training_seconds = seconds, model_sha256 = digest(model_path))))
    t = metrics["test"]
    println("$kind test top-1 $(round(t.top1; digits = 4)) macro top-1 ",
            "$(round(t.macro_top1; digits = 4))",
            isnothing(t.merge) ? "" :
            " merge precision $(round(t.merge.precision; digits = 4)) recall $(round(t.merge.recall; digits = 4))")
end

abspath(PROGRAM_FILE) == (@__FILE__) && stroke_main(ARGS)
