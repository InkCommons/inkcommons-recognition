#!/usr/bin/env -S julia --project=ml
# Run from the repository root with julia --project=ml ml/scripts/symbols.jl --help
#
# M8.7: an isolated maths symbol classifier, a small MLP over the features
# written by `inkrec math-symbols` (inkcommons_recognizer::symbol, v1).
using InkCommonsML
import Flux, JSON, SHA
using LinearAlgebra: BLAS
using Random: AbstractRNG, Xoshiro, randperm

const SYMBOLS_USAGE = """
symbols.jl --features DIR --out NEW_DIR [--epochs 40] [--batch-size 256] [--hidden 256]
           [--seed 7] [--threads 1] [--patience 6] [--rate 0.001]
DIR comes from inkrec math-symbols. Training uses train, early stopping valid,
and the report test.
"""

digest(path) = bytes2hex(open(SHA.sha256, path))

function symbol_options(args)
    iseven(length(args)) || error(SYMBOLS_USAGE)
    flags = Dict(zip(args[1:2:end], args[2:2:end]))
    length(flags) * 2 == length(args) || error("duplicate argument")
    features = pop!(flags, "--features", nothing)
    out = pop!(flags, "--out", nothing)
    number(T, key, default) = parse(T, pop!(flags, key, default))
    o = (; features, out, epochs = number(Int, "--epochs", "40"),
         batch = number(Int, "--batch-size", "256"), hidden = number(Int, "--hidden", "256"),
         seed = number(UInt64, "--seed", "7"), threads = number(Int, "--threads", "1"),
         patience = number(Int, "--patience", "6"), rate = number(Float32, "--rate", "0.001"))
    isempty(flags) && !isnothing(features) && !isnothing(out) || error(SYMBOLS_USAGE)
    o.epochs > 0 && o.batch > 0 && o.hidden > 0 && o.patience > 0 && o.rate > 0 ||
        error("expected positive numbers")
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
Train with Adam on shuffled minibatches, keep the parameters with the best
validation top-1, and stop after `patience` epochs without improvement.
"""
function train_symbols(train, valid, classes, o; log = println)
    (x, y), (vx, vy) = train, valid
    rng = Xoshiro(o.seed)
    model = symbol_model(size(x, 1), o.hidden, length(classes), rng)
    w = class_weights(y, length(classes))
    state = Flux.setup(Flux.Adam(o.rate), model)
    best, best_epoch, history = -1.0, 0, []
    best_model = deepcopy(model)
    for epoch in 1:o.epochs
        order = randperm(rng, length(y))
        total = 0.0
        for start in 1:o.batch:length(order)
            batch = order[start:min(start + o.batch - 1, end)]
            loss, grads = Flux.withgradient(m -> weighted_loss(m, x[:, batch], y[batch], w), model)
            Flux.update!(state, model, grads[1])
            total += loss * length(batch)
        end
        top1 = count(==(0), ranks(scores(model, vx), vy)) / length(vy)
        push!(history, (; epoch, loss = total / length(y), valid_top1 = top1))
        log("epoch $epoch loss $(round(total / length(y); digits = 4)) valid top-1 $(round(top1; digits = 4))")
        if top1 > best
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

function symbols_main(args)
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
        counts = manifest["counts"], best_epoch = run.best_epoch, history = run.history,
        training_seconds = seconds, model_sha256 = digest(model_path))))
    t = metrics["test"]
    println("test top-1 $(round(t.top1; digits = 4)) top-3 $(round(t.top3; digits = 4)) ",
            "macro top-1 $(round(t.macro_top1; digits = 4))")
end

abspath(PROGRAM_FILE) == (@__FILE__) && symbols_main(ARGS)
