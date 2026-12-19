#!/usr/bin/env -S julia --project=ml
# M8.11d: choose the winning arm and seed from validation results only, with
# the rules of eval/thresholds/m8.11d-real.toml.
#
#   julia --project=ml ml/scripts/m8_11d_select.jl RULES WORK OUT.json
#
# WORK/<arm>/<seed>/eval/ holds v1 (synthetic validation, without the prior)
# and v4 (real dev set, list v2, with the prior), each with scores.tsv from
# `inkrec score-math`. The real test sets (lists v1 and v3) are never read
# here. Writes aggregates only.
import JSON, TOML

const ORDER = Dict("baseline" => 0, "f00" => 1, "r05" => 2, "r15" => 3, "r30" => 4)

function scores_tsv(path)
    isfile(path) || error("missing $path")
    out = Dict{String,Float64}()
    for line in eachline(path)
        parts = split(line, '\t')
        length(parts) == 2 || continue
        v = tryparse(Float64, parts[2])
        isnothing(v) || (out[parts[1]] = v)
    end
    return out
end

"Validation numbers of one arm and seed, in percent."
function seed_scores(dir)
    v1, v4 = (scores_tsv(joinpath(dir, v, "scores.tsv")) for v in ("v1", "v4"))
    return (; v1_exact = 100v1["expression_rate"],
            v4 = (; exact = 100v4["expression_rate"], within2 = 100v4["within_2_errors"],
                  symbols = 100v4["symbol_classes_recall"],
                  relations = 100v4["relation_classes_recall"]))
end

"Selection score S: mean of the V4 within-2 rate, symbol and relation recall."
score(s) = (s.v4.within2 + s.v4.symbols + s.v4.relations) / 3

mean(xs) = sum(xs) / length(xs)

function select(rules_path, work)
    rules = TOML.parsefile(rules_path)
    seeds = rules["training"]["seeds"]
    sel = rules["selection"]
    arms = Dict(a => Dict(s => seed_scores(joinpath(work, a, string(s), "eval")) for s in seeds)
                for a in keys(rules["arms"]))
    summary = Dict(map(collect(arms)) do (a, per)
        xs = collect(values(per))
        a => (; v1_exact = mean(getfield.(xs, :v1_exact)),
              v4 = (; (k => mean([getfield(x.v4, k) for x in xs])
                       for k in (:exact, :within2, :symbols, :relations))...),
              score = mean(score.(xs)),
              seeds = Dict(string(s) => (; per[s]..., score = score(per[s])) for s in seeds))
    end)
    floor = summary["baseline"].v1_exact - sel["v1_max_drop_points"]
    eligible = [a for a in keys(summary) if summary[a].v1_exact >= floor]
    best = maximum(summary[a].score for a in eligible)
    close = [a for a in eligible if summary[a].score >= best - sel["tie_points"]]
    winner = sort(close; by = a -> ORDER[a])[1]
    per = summary[winner].seeds
    seed = sort(collect(keys(per)); by = s -> (-per[s].score, parse(Int, s)))[1]
    acc = rules["acceptance"]
    w, b, c = summary[winner], summary["baseline"], summary["f00"]
    accepted = (; new_model = winner != "baseline",
                v1 = w.v1_exact >= 100acc["v1_exact_min"],
                v4_within2 = w.v4.within2 - b.v4.within2 >= acc["v4_within2_gain_min_points"],
                v4_symbols = w.v4.symbols - b.v4.symbols >= acc["v4_symbol_recall_gain_min_points"])
    real_over_control = w.v4.within2 - c.v4.within2 >= acc["real_over_control_min_points"]
    return (; rule = "V1 guard and real dev V4 with the prior (eval/thresholds/m8.11d-real.toml)",
            v1_floor = floor, eligible = sort(eligible), close = sort(close), winner,
            seed = parse(Int, seed), accepted, all_accepted = all(values(accepted)),
            real_over_control, arms = summary)
end

function main(args)
    length(args) == 3 || error("usage: m8_11d_select.jl RULES WORK OUT.json")
    result = select(args[1], args[2])
    write(args[3], JSON.json(result, 2))
    r(x) = round(x; digits = 2)
    for a in sort(collect(keys(result.arms)); by = a -> ORDER[a])
        s = result.arms[a]
        println(rpad(a, 9), " V1 ", r(s.v1_exact),
                " V4 exact $(r(s.v4.exact)) ≤2 $(r(s.v4.within2)) sym $(r(s.v4.symbols)) rel $(r(s.v4.relations))",
                " S ", r(s.score))
    end
    println("winner $(result.winner) seed $(result.seed); acceptance $(result.accepted); ",
            "real over control $(result.real_over_control)")
end

abspath(PROGRAM_FILE) == (@__FILE__) && main(ARGS)
