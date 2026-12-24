#!/usr/bin/env -S julia --project=ml
# M8.12 amendment 3: the single test reading, c1 against the base, with
# the statistics of [statistics] (ml/scripts/noise.jl, as m8_12_select.jl).
#
#   julia --project=ml ml/scripts/m8_12_test.jl RULES WORK OUT.json
#
# WORK/eval/<arm>/<seed>/t/ holds the merged test reading (list 4 test half
# and list 5 test split, `l4-` and `l5-` ids) for arm in base, c1 and seed
# in 7, 8, 9; WORK/t-groups.tsv maps each test sample to its group and
# vocabulary (columns sample, group, vocabulary). Writes aggregates only:
# no formula, prompt or reading.
import JSON, TOML
include(joinpath(@__DIR__, "m8_12_select.jl"))

"Per-formula outcomes over the seeds with `ok(errors)` as the success (k errors at most)."
function outcomes_k(work, arm, set, ids, k)
    per_seed = Dict(s => per_file(joinpath(work, "eval", arm, s, set)) for s in SEEDS)
    any(isnothing, values(per_seed)) && return nothing
    w = Dict(id => [!isnothing(per_seed[s][id].errors) && per_seed[s][id].errors <= k for s in SEEDS]
             for id in ids)
    return (; mean = Dict(id => mean(v) for (id, v) in w),
            majority = Dict(id => count(v) >= 2 for (id, v) in w),
            seed_rates = Dict(s => 100 * count(w[id][i] for id in ids) / length(ids)
                              for (i, s) in enumerate(SEEDS)))
end

function t_groups(work)
    f = joinpath(work, "t-groups.tsv")
    isfile(f) || return nothing
    rows = [split(l, '\t') for l in readlines(f)[2:end] if !isempty(l)]
    return Dict(String(r[1]) => (; group = String(r[2]), vocabulary = String(r[3])) for r in rows)
end

summary(x, ids) = (; formulas = length(ids), mean = mean(collect(values(x.seed_rates))),
                   seed_sd = seed_sd(x), seeds = x.seed_rates)

function m812_test(rules_path, work)
    rules = TOML.parsefile(rules_path)
    a3 = rules["amendment3"]
    ref, cand = a3["reference"], a3["candidate"]
    margin, alpha = a3["non_inferiority_margin_points"], a3["alpha"]
    out = Dict{String,Any}("rule" => rules_path, "amendment" => 3, "reference" => ref,
                           "candidate" => cand, "draws" => DRAWS, "seed" => SEED,
                           "release_seed" => a3["release_seed"], "single_writer" => true)
    g = t_groups(work)
    isnothing(g) && error("t-groups.tsv missing")
    v1_ids = sort([id for (id, x) in g if x.vocabulary == "v1"])
    v2_ids = sort([id for (id, x) in g if x.vocabulary == "v2"])
    res = Dict{String,Any}()
    for (name, k) in (("within2", 2), ("exact", 0))
        b = outcomes_k(work, ref, "t", v1_ids, k)
        c = outcomes_k(work, cand, "t", v1_ids, k)
        (isnothing(b) || isnothing(c)) && error("a test reading is missing")
        res[name] = (; reference = summary(b, v1_ids), candidate = summary(c, v1_ids),
                     difference = paired_mean(c, b, v1_ids), sign = sign_majority(b, c, v1_ids),
                     twice_seed_sd = 2 * max(seed_sd(b), seed_sd(c)))
        # Per group (v1 formulas): majority-of-seeds counts, descriptive.
        res["$(name)_groups"] = Dict(grp => begin
                                         ids = [id for id in v1_ids if g[id].group == grp]
                                         (; formulas = length(ids), reference = count(id -> b.majority[id], ids),
                                          candidate = count(id -> c.majority[id], ids))
                                     end for grp in unique(g[id].group for id in v1_ids))
    end
    out["t_v1"] = res
    # The v2-vocabulary formulas: descriptive only (outside both models' vocabulary).
    if !isempty(v2_ids)
        out["t_v2"] = Dict(arm => begin
                               w = outcomes_k(work, arm, "t", v2_ids, 2)
                               e = outcomes_k(work, arm, "t", v2_ids, 0)
                               (; formulas = length(v2_ids), within2_majority = count(values(w.majority)),
                                exact_majority = count(values(e.majority)))
                           end for arm in (ref, cand))
    end
    # Verdict (primary: within 2 errors on T_v1): non-inferior (lower bound
    # above -margin and no sign test at p < alpha in favour of the
    # reference) and the point estimate above the reference.
    p = res["within2"]
    s = p.sign
    favours_ref = s.broken > s.fixed && s.p < alpha
    ni = p.difference.lo > -margin && !favours_ref
    out["non_inferior"] = ni
    out["point_estimate_above"] = p.difference.diff > 0
    out["accepted"] = ni && p.difference.diff > 0
    out["gain_claimed"] = out["accepted"] && p.difference.lo > 0 && s.fixed > s.broken && s.p < alpha &&
                          p.difference.diff > p.twice_seed_sd   # [selection]'s gain rule
    return out
end

function m812_test_main(args)
    length(args) == 3 || error("usage: m8_12_test.jl RULES WORK OUT.json")
    out = m812_test(args[1], args[2])
    write(args[3], JSON.json(out, 2))
    w = out["t_v1"]["within2"]
    println("c1 - base within 2 on T_v1: ", round(w.difference.diff; digits = 2), " [",
            round(w.difference.lo; digits = 2), ", ", round(w.difference.hi; digits = 2), "]; sign ",
            w.sign.fixed, "/", w.sign.broken, " p ", round(w.sign.p; digits = 4),
            "; accepted: ", out["accepted"])
end

abspath(PROGRAM_FILE) == (@__FILE__) && m812_test_main(ARGS)
