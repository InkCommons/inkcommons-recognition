# The synthetic-only arm is a reference. Only adapted models can win.
include("full_scores.jl")
include("retention_grid.jl")

const CANDIDATES = ["mixed"; first.(RETENTION_GRID)]
const DECODER = "lm-0.35-1.0"

# Pooled strict CER. No regression in either synthetic language and at
# most one percentage point of real CER lost relative to mixed.
function eligible_retention(rows, baseline)
    cer(g) = g[2] // g[3]
    return cer(rows[1]) <= cer(baseline[1]) + 1//100 &&
        all(cer(rows[j]) <= cer(baseline[j]) for j in 2:3)
end

function choose_retention(results, names=CANDIDATES)
    pooled = Dict(n => sum(results[n][s] for s in SEEDS) for n in names)
    eligible = filter(n -> eligible_retention(pooled[n], pooled["mixed"]), names)
    arm = argmin(n -> objective(pooled[n]), eligible)
    seed = argmin(s -> objective(results[arm][s]), SEEDS)
    return (; eligible, arm, seed)
end

function retention_selection(out, inputs)
    function counts(arm, seed)
        root = joinpath(out, "valid", seed, arm)
        [first(scores(joinpath(root, dataset, DECODER, lang)))
         for (dataset,lang) in (("real","en"), ("tablet","fr"), ("tablet","en"))]
    end
    results = Dict(n => Dict(s => counts(n,s) for s in SEEDS) for n in CANDIDATES)
    return (; inputs, results, choose_retention(results)..., julia=string(VERSION))
end

function retention_scores(mode, prior, models, real, tablet, original, out, jobs)
    mode in ("valid", "test") || error("expected valid or test")
    lm = joinpath(prior, "lm")
    configs = [DECODER => Dict(full_grid(lm))[DECODER]]
    corpora = Dict("real" => real, "tablet" => tablet, "original" => original)
    arms = [CANDIDATES; "synthetic"]
    digest(path) = bytes2hex(open(SHA.sha256, path))
    function weight(seed, arm)
        root = arm in ("mixed", "synthetic") ? prior : models
        joinpath(root, seed, arm, "model.safetensors")
    end
    inputs = Dict(
        "models" => Dict("$s/$n" => digest(weight(s,n)) for s in SEEDS for n in arms),
        "lm" => Dict(lang => digest(joinpath(lm, "$lang-4.lm")) for lang in ("fr","en")),
        "corpora" => Dict(k => digest(joinpath(v, "manifest.json")) for (k,v) in corpora),
        "flags" => Dict(configs), "grid" => arms, "script" => digest(@__FILE__),
        "scorer" => digest(joinpath(@__DIR__, "full_scores.jl")))
    file = joinpath(out, "selection.json")
    if mode == "test"
        frozen = JSON.parsefile(file)
        frozen["inputs"] == inputs || error("inputs changed after validation")
        frozen == JSON.parse(JSON.json(retention_selection(out, inputs))) ||
            error("selection changed after validation")
    end
    datasets = mode == "valid" ? ["tablet", "real"] : ["tablet", "original", "real"]
    tasks = [(s,n,d,DECODER) for d in datasets for n in arms for s in SEEDS]
    full_batches(mode, tasks, weight, configs, corpora, out, jobs)
    if mode == "valid"
        selection = retention_selection(out, inputs)
        write(file, JSON.json(selection))
        println("Frozen $(selection.arm), seed $(selection.seed)")
    end
end

if abspath(PROGRAM_FILE) == @__FILE__
    length(ARGS) == 8 || error("retention_scores.jl valid|test M24C MODELS PLUCOLL TABLET M22 OUT JOBS")
    retention_scores(ARGS[1:7]..., parse(Int, ARGS[8]))
end
