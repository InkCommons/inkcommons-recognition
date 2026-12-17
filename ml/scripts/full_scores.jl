# M2.4c. Select once on the mixed validation runs, then freeze for both arms.
include("decoding.jl")
include("plucoll_scores.jl")

const SEEDS = ["7", "17", "27"]

function full_grid(lm)
    configs = ["greedy" => String[], "beam" => BEAM]
    for weight in (0.15, 0.35), bonus in (0.0, 0.5, 1.0)
        push!(configs, "lm-$weight-$bonus" =>
              [BEAM; "--lm"; lm; "4"; string(weight); "1.5"; string(bonus)])
    end
    return configs
end

# Half the weight on real words and a quarter on each synthetic language.
# Each count vector holds sample count, character edits/total, word edits/total.
function objective(groups)
    rates(i) = sum(w * (g[i] // g[i+1]) for (w, g) in zip((2, 1, 1), groups))
    return (rates(2), rates(4))
end

function choose(results, names)
    baseline = results["beam"]
    eligible(name) = all(results[name][j][i] <= baseline[j][i] for j in 2:3 for i in (2, 4))
    candidates = filter(eligible, names)
    return argmin(n -> objective(results[n]), isempty(candidates) ? names : candidates)
end

function freeze(out, configs, inputs)
    results = Dict()
    for (name, _) in configs
        rows = Dict()
        for seed in SEEDS
            root = joinpath(out, "valid", seed, "mixed")
            rows[seed] = [first(scores(joinpath(root, dataset, name, lang)))
                          for (dataset,lang) in (("real","en"), ("tablet","fr"), ("tablet","en"))]
        end
        results[name] = rows
    end
    pooled = Dict(k => sum(values(v)) for (k,v) in results)
    lm = choose(pooled, first.(configs)[3:end])
    decoder = choose(pooled, ["beam", lm])
    seed = argmin(s -> objective(results[decoder][s]), SEEDS)
    selection = (; inputs, results, lm, decoder, seed, julia=string(VERSION))
    write(joinpath(out, "selection.json"), JSON.json(selection))
    println("Frozen LM $lm, recommended $decoder, mixed seed $seed")
end

function evaluate(mode, models, real, tablet, original, out, jobs)
    lm = joinpath(models, "lm")
    configs = full_grid(lm)
    digest(path) = bytes2hex(open(SHA.sha256, path))
    weight(seed, arm) = joinpath(models, seed, arm, "model.safetensors")
    inputs = Dict("models" => Dict(s => digest(weight(s, "mixed")) for s in SEEDS),
        "lm" => digest(joinpath(lm, "run.json")), "grid" => Dict(configs),
        "real" => digest(joinpath(real, "manifest.json")),
        "tablet" => digest(joinpath(tablet, "manifest.json")))
    corpora = Dict("real" => real, "tablet" => tablet, "original" => original)
    tasks = Tuple[]
    if mode == "valid"
        for (name, _) in configs, seed in SEEDS, corpus in ("tablet", "real")
            push!(tasks, (seed, "mixed", corpus, name))
        end
    elseif mode == "test"
        selection = JSON.parsefile(joinpath(out, "selection.json"))
        selection["inputs"] == inputs || error("inputs changed after validation")
        for arm in ("mixed", "synthetic"), seed in SEEDS, corpus in ("real", "tablet", "original")
            for name in ("greedy", "beam", selection["lm"])
                corpus == "original" && name == "beam" && continue
                push!(tasks, (seed, arm, corpus, name))
            end
        end
    else
        error("expected valid or test")
    end
    full_batches(mode, tasks, weight, configs, corpora, out, jobs)
    mode == "valid" && freeze(out, configs, inputs)
end

function full_batches(mode, tasks, weight, configs, corpora, out, jobs)
    1 <= jobs <= 8 || error("expected 1 to 8 workers")
    digest(path) = bytes2hex(open(SHA.sha256, path))
    mkpath(out)
    mkdir(joinpath(out, mode))
    # Real and synthetic batches differ substantially in duration. Take the
    # next job on completion so one worker doesn't get all the long lines.
    @sync for _ in 1:jobs
        @async while !isempty(tasks)
            seed, arm, corpus, name = popfirst!(tasks)
            model = weight(seed, arm)
            manifest = JSON.parsefile(joinpath(dirname(model), "run.json"))
            manifest["best"]["sha256"] == digest(model) &&
                manifest["best"]["epoch"] == manifest["settings"]["epochs"] ||
                error("incomplete or changed run $model")
            flags = Dict(configs)[name]
            dir = joinpath(out, mode, seed, arm, corpus, name)
            println(dir)
            flush(stdout)
            run(`$INKREC batch $model $(corpora[corpus]) $mode $dir $flags`)
            if mode == "valid" && name == "greedy" && corpus == "real"
                read(joinpath(dir, "hyps.tsv")) == read(joinpath(dirname(model), "valid.tsv")) ||
                    error("Julia/Rust greedy mismatch")
            end
            for lang in ("fr", "en", "nl"), unit in ("", "word", "line")
                group = joinpath(dir, lang, unit)
                isdir(group) || continue
                strict, lenient = scores(group)
                write(joinpath(group, "counts.json"), JSON.json((; strict, lenient)))
            end
        end
    end
end

if abspath(PROGRAM_FILE) == @__FILE__
    length(ARGS) == 7 || error("full_scores.jl valid|test MODELS PLUCOLL TABLET M22 OUT JOBS")
    evaluate(ARGS[1:6]..., parse(Int, ARGS[7]))
end
