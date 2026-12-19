#!/usr/bin/env -S julia --project=ml
# M8.11: choose the winning arm and seed from validation results only, with
# the rules of eval/thresholds/m8.11-real-gap.toml.
#
#   julia --project=ml ml/scripts/m8_11_select.jl RULES WORK OUT.json
#
# WORK/<arm>/<seed>/eval/ holds v1/scores.tsv and v2/scores.tsv (synthetic
# and realism validation, `inkrec score-math`), v3.json (Detexify valid,
# `stroke_model.jl evaluate`) and, once the real dev set exists,
# v4/scores.tsv. The real test set is never read here.
import JSON, TOML

const ORDER = Dict("baseline" => 0, "a" => 1, "b" => 1, "ab" => 2)

function scores_tsv(path)
    isfile(path) || return nothing
    out = Dict{String,Float64}()
    for line in eachline(path)
        parts = split(line, '\t')
        length(parts) == 2 || continue
        v = tryparse(Float64, parts[2])
        isnothing(v) || (out[parts[1]] = v)
    end
    return out
end

"""
Validation numbers of one arm and seed, in percent. `nothing` for V4 when
there is no dev set yet.
"""
function seed_scores(dir)
    v1, v2 = scores_tsv(joinpath(dir, "v1", "scores.tsv")), scores_tsv(joinpath(dir, "v2", "scores.tsv"))
    (isnothing(v1) || isnothing(v2)) && error("$dir: missing v1 or v2 scores")
    v3 = JSON.parsefile(joinpath(dir, "v3.json"))
    v4 = scores_tsv(joinpath(dir, "v4", "scores.tsv"))
    return (; v1_exact = 100v1["expression_rate"], v2_exact = 100v2["expression_rate"],
            v3_top1 = 100v3["all"]["top1"],
            v4 = isnothing(v4) ? nothing :
                 (; exact = 100v4["expression_rate"], within2 = 100v4["within_2_errors"],
                  symbols = 100v4["symbol_classes_recall"],
                  relations = 100v4["relation_classes_recall"]))
end

"""
Selection score S of the rules: mean of V2 exact and V3 top-1, or, when the
dev set is read, mean of V2 exact and the three V4 numbers (amendment 1).
"""
function score(s, with_dev)
    parts = [s.v2_exact, s.v3_top1]
    # Amendment 1 of the rules: with the dev set, V3 leaves the score.
    with_dev && return (s.v2_exact + s.v4.symbols + s.v4.relations + s.v4.within2) / 4
    return sum(parts) / length(parts)
end

mean(xs) = sum(xs) / length(xs)

function select(rules_path, work)
    rules = TOML.parsefile(rules_path)
    seeds = rules["training"]["seeds"]
    sel = rules["selection"]
    arms = Dict(a => Dict(s => seed_scores(joinpath(work, a, string(s), "eval")) for s in seeds)
                for a in keys(rules["arms"]))
    with_dev = all(!isnothing(x.v4) for per in values(arms) for x in values(per))
    summary = Dict(map(collect(arms)) do (a, per)
        xs = collect(values(per))
        a => (; v1_exact = mean(getfield.(xs, :v1_exact)), v2_exact = mean(getfield.(xs, :v2_exact)),
              v3_top1 = mean(getfield.(xs, :v3_top1)),
              v4 = with_dev ? (; (k => mean([getfield(x.v4, k) for x in xs])
                                  for k in (:exact, :within2, :symbols, :relations))...) : nothing,
              score = mean([score(x, with_dev) for x in xs]),
              seeds = Dict(string(s) => (; per[s]..., score = score(per[s], with_dev)) for s in seeds))
    end)
    floor = summary["baseline"].v1_exact - sel["v1_max_drop_points"]
    eligible = [a for a in keys(summary) if summary[a].v1_exact >= floor]
    best = maximum(summary[a].score for a in eligible)
    close = [a for a in eligible if summary[a].score >= best - sel["tie_points"]]
    winner = sort(close; by = a -> (ORDER[a], -summary[a].v2_exact))[1]
    per = summary[winner].seeds
    seed = sort(collect(keys(per)); by = s -> (-per[s].score, parse(Int, s)))[1]
    acc = rules["acceptance"]
    w, b = summary[winner], summary["baseline"]
    accepted = (; v1 = w.v1_exact >= 100acc["v1_exact_min"],
                v2 = w.v2_exact - b.v2_exact >= acc["v2_exact_gain_min_points"],
                v3 = w.v3_top1 >= 100acc["v3_top1_min"])
    return (; rule = with_dev ? "with real dev (V2, V4; amendment 1)" : "without real dev (V2, V3)",
            v1_floor = floor, eligible = sort(eligible), close = sort(close), winner,
            seed = parse(Int, seed), accepted, all_accepted = all(values(accepted)), arms = summary)
end

function main(args)
    length(args) == 3 || error("usage: m8_11_select.jl RULES WORK OUT.json")
    result = select(args[1], args[2])
    write(args[3], JSON.json(result, 2))
    for a in sort(collect(keys(result.arms)))
        s = result.arms[a]
        println(rpad(a, 9), " V1 ", round(s.v1_exact; digits = 2), " V2 ", round(s.v2_exact; digits = 2),
                " V3 ", round(s.v3_top1; digits = 2),
                isnothing(s.v4) ? "" : " V4 sym $(round(s.v4.symbols; digits = 2)) rel $(round(s.v4.relations; digits = 2)) ≤2 $(round(s.v4.within2; digits = 2))",
                " S ", round(s.score; digits = 2))
    end
    println("winner $(result.winner) seed $(result.seed) ($(result.rule)); acceptance $(result.accepted)")
end

abspath(PROGRAM_FILE) == (@__FILE__) && main(ARGS)
