#!/usr/bin/env -S julia --project=ml
# M8.12: apply the selection of eval/thresholds/m8.12.toml (ADR 0041 cycle 2)
# to the dev readings, with the statistics of ml/scripts/noise.jl.
#
#   julia --project=ml ml/scripts/m8_12_select.jl RULES WORK OUT.json
#
# WORK/eval/<arm>/<seed>/<set>/ holds, for arm in base, c1, v_new, v_mix,
# seed in 7, 8, 9 and set in
#   v1    math-v1:valid, old layout, no prior
#   v1n   math-v1-e812:valid, current layout, no prior
#   v2    math-m812:valid, no prior
#   v2o   math-m812-order:valid, no prior (amendment 1: the same pages,
#         half the lines written in another order)
#   r     the real dev set R with the arm's prior (rule [prior])
#   r-syntax  R again with `--syntax 0` (decoding arm, release seed only)
#   r-orderfix  R with order-fix v3 on top of the kept syntax setting
#             (amendment 2, release seed only)
# the files of `inkrec math-recognize` (`scores.tsv`, `latex.tsv`) and
# `per-file.tsv` (`inkrec score-math --per-file`). WORK/r-groups.tsv maps
# each sample of R to its group and vocabulary (columns sample, group,
# vocabulary; groups: the list 5 categories, `list2`, `list4`; an optional
# fourth column `order`, `in` or `out`, amendment 1's diagnostic), written by
# the driver from the capture index: ids only, kept private like WORK.
# Each step is applied when its readings exist; OUT records what is pending.
# No test split is read here. Writes aggregates only: no formula, prompt or
# reading.
import JSON, TOML
using Random
using InkCommonsML
include(joinpath(@__DIR__, "noise.jl"))

const ARMS = ["base", "c1", "v_new", "v_mix", "v_order"]
const ELIGIBLE = ["v_mix", "v_new", "v_order"]      # the rule's fixed order
const SEEDS = ["7", "8", "9"]

# ---------------------------------------------------------------- reading ----

function scores_tsv(path)
    out = Dict{String,Float64}()
    for line in eachline(path)
        parts = split(line, '\t')
        length(parts) == 2 || continue
        v = tryparse(Float64, parts[2])
        isnothing(v) || (out[parts[1]] = v)
    end
    return out
end

"Exact rate (percent) of one synthetic reading, or `nothing` if missing."
function exact_rate(dir)
    f = joinpath(dir, "scores.tsv")
    isfile(f) ? 100 * scores_tsv(f)["expression_rate"] : nothing
end

# Labels of two commands or with braces (`\not\ni`, `\mathbb{R}`) are one token.
tokens(s) = [m.match for m in eachmatch(r"\\mathbb\{[A-Z]\}|\\not\\ni|\\[A-Za-z]+|\S", s)]
symbol_count(s) = count(t -> !(t in ("{", "}", "_", "^")), tokens(s))
# The canonical writer spells a one-symbol arrow group \vec.
label_token(t) = t == "\\vec" ? "\\overrightarrow" : t

"Per sample: label errors (`nothing`: wrong structure, counted as the reference's symbols)."
function per_file(dir)
    f = joinpath(dir, "per-file.tsv")
    isfile(f) || return nothing
    refs = Dict{String,String}()
    lt = joinpath(dir, "latex.tsv")
    if isfile(lt)
        for l in readlines(lt)[2:end]
            p = split(l, '\t')
            length(p) >= 3 && (refs[p[1]] = p[2])
        end
    end
    out = Dict{String,NamedTuple}()
    rows = readlines(f)
    header = split(rows[1], '\t')
    col = Dict(h => i for (i, h) in enumerate(header))
    for l in rows[2:end]
        p = split(l, '\t')
        length(p) == length(header) || continue
        e = tryparse(Int, p[col["label_errors"]])
        id = String(p[col["id"]])
        size = haskey(refs, id) ? symbol_count(refs[id]) : parse(Int, p[3])
        out[id] = (; errors = e, cost = something(e, size))
    end
    return out
end

"Token recall of `labels` from latex.tsv: sum of min(read, reference) over reference counts."
function token_recall(dir, labels)
    f = joinpath(dir, "latex.tsv")
    isfile(f) || return nothing
    hit, total = 0, 0
    for l in readlines(f)[2:end]
        p = split(l, '\t')
        length(p) >= 3 || continue
        ref = filter(in(labels), label_token.(tokens(p[2])))
        hyp = filter(in(labels), label_token.(tokens(p[3])))
        for t in unique(ref)
            r = count(==(t), ref)
            hit += min(r, count(==(t), hyp)); total += r
        end
    end
    return total == 0 ? nothing : hit / total
end

const V2_NEW = Set(first.(InkCommonsML.MATH_SYMBOLS[119:end]))

# -------------------------------------------------------------- statistics ----

"""
Per-formula outcomes of one arm on R over its seeds: within-2 indicator per
seed, its mean (the arm's score) and the majority (2 of 3).
"""
function outcomes(work, arm, set, ids)
    per_seed = Dict(s => per_file(joinpath(work, "eval", arm, s, set)) for s in SEEDS)
    any(isnothing, values(per_seed)) && return nothing
    w = Dict(id => [!isnothing(per_seed[s][id].errors) && per_seed[s][id].errors <= 2 for s in SEEDS]
             for id in ids)
    cost = Dict(id => mean([per_seed[s][id].cost for s in SEEDS]) for id in ids)
    return (; mean = Dict(id => mean(v) for (id, v) in w),
            majority = Dict(id => count(v) >= 2 for (id, v) in w),
            seed_rates = Dict(s => 100 * count(w[id][i] for id in ids) / length(ids)
                              for (i, s) in enumerate(SEEDS)),
            cost)
end

"Paired bootstrap of the mean difference a - b (points), noise.jl's draws and seed."
function paired_mean(a, b, ids; draws = DRAWS, rng = Xoshiro(SEED))
    d = [a.mean[id] - b.mean[id] for id in ids]
    n = length(d)
    stats = [100 * mean(d[rand(rng, 1:n, n)]) for _ in 1:draws]
    lo, hi = interval(stats)
    return (; diff = 100 * mean(d), lo, hi)
end

"Sign test on the majority outcomes: b fixes, b breaks (b against a)."
function sign_majority(a, b, ids)
    fixed = count(id -> !a.majority[id] && b.majority[id], ids)
    broken = count(id -> a.majority[id] && !b.majority[id], ids)
    return (; fixed, broken, p = sign_test(fixed, broken))
end

seed_sd(o) = sd(collect(values(o.seed_rates)))

# --------------------------------------------------------------- selection ----

function groups(work)
    f = joinpath(work, "r-groups.tsv")
    isfile(f) || return nothing
    rows = [split(l, '\t') for l in readlines(f)[2:end] if !isempty(l)]
    return Dict(String(r[1]) => (; group = String(r[2]), vocabulary = String(r[3]),
                                 order = length(r) >= 4 ? String(r[4]) : "")
                for r in rows)
end

function m812_select(rules_path, work)
    rules = TOML.parsefile(rules_path)
    sel = rules["selection"]
    out = Dict{String,Any}("rule" => rules_path, "pending" => String[],
                           "draws" => DRAWS, "seed" => SEED, "single_writer" => true)
    pending(x) = push!(out["pending"], x)
    # Synthetic sets: exact rates per arm and seed, mean and spread.
    synth = Dict{String,Any}()
    for arm in ARMS, set in ("v1", "v1n", "v2", "v2o")
        v = Dict(s => exact_rate(joinpath(work, "eval", arm, s, set)) for s in SEEDS)
        any(isnothing, values(v)) && (pending("$arm $set"); continue)
        x = collect(values(v))
        synth["$arm/$set"] = (; mean = mean(x), sd = sd(x), seeds = v)
    end
    recall = Dict{String,Any}()
    for arm in ("v_new", "v_mix", "v_order")
        r = [token_recall(joinpath(work, "eval", arm, s, "v2"), V2_NEW) for s in SEEDS]
        any(isnothing, r) || (recall[arm] = mean(r))
    end
    out["synthetic"] = synth
    out["v2_new_class_recall"] = recall
    g = groups(work)
    isnothing(g) && (pending("r-groups.tsv"); return out)
    v1_ids = sort([id for (id, x) in g if x.vocabulary == "v1"])
    v2_ids = sort([id for (id, x) in g if x.vocabulary == "v2"])
    o = Dict{String,Any}()
    for arm in ARMS
        x = outcomes(work, arm, "r", v1_ids)
        isnothing(x) ? pending("$arm r") : (o[arm] = x)
    end
    haskey(o, "base") || return out
    out["r_v1"] = Dict(arm => (; formulas = length(v1_ids), mean = mean(collect(values(x.seed_rates))),
                              seed_sd = seed_sd(x), seeds = x.seed_rates) for (arm, x) in o)
    # R_v2: counts only (no v1 model can read them).
    out["r_v2"] = Dict(arm => begin
                           x = outcomes(work, arm, "r", v2_ids)
                           isnothing(x) ? nothing : (; formulas = length(v2_ids),
                                                     within2_majority = count(values(x.majority)))
                       end for arm in ("v_new", "v_mix", "v_order"))
    # Amendment 1, diagnostic count: R_v1 split by writing order (counts of
    # formulas within 2 errors, majority of seeds), never selecting.
    if any(x -> !isempty(x.order), values(g))
        out["r_v1_order"] = Dict(k => Dict("formulas" => count(id -> g[id].order == k, v1_ids),
                                           (arm => count(id -> g[id].order == k && x.majority[id], v1_ids)
                                            for (arm, x) in o)...)
                                 for k in ("in", "out"))
    else
        pending("order column of r-groups.tsv")
    end
    # Diagnostic comparisons (not decisions).
    diag = Dict{String,Any}()
    for (a, b) in (("base", "c1"), ("c1", "v_new"), ("v_new", "v_mix"), ("v_mix", "v_order"))
        haskey(o, a) && haskey(o, b) || continue
        diag["$b - $a"] = (; paired_mean(o[b], o[a], v1_ids)..., sign_majority(o[a], o[b], v1_ids)...)
    end
    for (a, b) in (("base", "c1"), ("c1", "v_new"), ("v_new", "v_mix"), ("v_mix", "v_order")),
        set in ("v1", "v1n", "v2", "v2o")
        haskey(synth, "$a/$set") && haskey(synth, "$b/$set") || continue
        diag["$b - $a $set exact"] = synth["$b/$set"].mean - synth["$a/$set"].mean
    end
    out["diagnosis"] = diag
    # Group limits (rule [selection] 2c).
    gl = sel["category_max_error_rise"]
    function group_check(arm)
        res = Dict{String,Any}()
        ok = true
        for grp in unique(x.group for x in values(g))
            ids = [id for id in v1_ids if g[id].group == grp]
            isempty(ids) && continue
            base = sum(o["base"].cost[id] for id in ids)
            rise = sum(o[arm].cost[id] for id in ids) - base
            left = count(id -> o["base"].majority[id] && !o[arm].majority[id], ids)
            entered = count(id -> !o["base"].majority[id] && o[arm].majority[id], ids)
            lost = left - entered
            pass = rise <= max(gl["absolute"], gl["relative"] * base) &&
                   lost <= sel["category_max_loss_formulas"]
            ok &= pass
            res[grp] = (; formulas = length(ids), error_rise = rise, formulas_lost = lost, pass)
        end
        return ok, res
    end
    # Decision per eligible arm, in the fixed order.
    alpha = rules["statistics"]["alpha_per_comparison"]
    decisions = Dict{String,Any}()
    for arm in ELIGIBLE
        haskey(o, arm) || continue
        d = paired_mean(o[arm], o["base"], v1_ids)
        s = sign_majority(o["base"], o[arm], v1_ids)
        noninf = d.lo > -sel["non_inferiority_margin_points"] &&
                 !(s.broken > s.fixed && s.p < alpha)
        guards = Dict{String,Any}()
        if haskey(synth, "$arm/v1n") && haskey(synth, "c1/v1n")
            guards["v1n"] = synth["$arm/v1n"].mean >= synth["c1/v1n"].mean - sel["v1n_max_drop_below_c1_points"]
        else
            pending("$arm guard v1n")
        end
        if haskey(recall, arm)
            guards["v2_new_class_recall"] = recall[arm] >= sel["v2_new_class_recall_min"]
        else
            pending("$arm guard v2 recall")
        end
        if haskey(synth, "$arm/v1") && haskey(synth, "base/v1")
            guards["v1_old_layout"] = synth["$arm/v1"].mean >= synth["base/v1"].mean - sel["v1_old_layout_max_drop_points"]
        else
            pending("$arm guard v1")
        end
        if arm == "v_order"
            # Amendment 1: reading in-order synthetic ink does not regress.
            if haskey(synth, "v_order/v2") && haskey(synth, "v_mix/v2")
                guards["in_order"] = synth["v_order/v2"].mean >=
                                     synth["v_mix/v2"].mean - sel["in_order_max_drop_points"]
            else
                pending("v_order guard in-order")
            end
        end
        gok, gres = group_check(arm)
        guards["categories"] = gok
        spread = 2 * max(seed_sd(o[arm]), seed_sd(o["base"]))
        gain = d.lo > 0 && s.fixed > s.broken && s.p < alpha && d.diff > spread
        decisions[arm] = (; difference = d, sign = s, non_inferior = noninf, guards,
                          groups = gres, passes = noninf && all(values(guards)),
                          gain_claimed = gain, twice_seed_sd = spread)
    end
    out["decisions"] = decisions
    # Winner (rule [selection] 3).
    passing = [a for a in ("v_mix", "v_new") if haskey(decisions, a) && decisions[a].passes]
    winner = isempty(passing) ? "base" : first(passing)
    if passing == ["v_mix", "v_new"]
        d = paired_mean(o["v_new"], o["v_mix"], v1_ids)
        s = sign_majority(o["v_mix"], o["v_new"], v1_ids)
        out["v_new_over_v_mix"] = (; d..., s...)
        d.lo > 0 && s.fixed > s.broken && s.p < 0.05 && (winner = "v_new")
    end
    # Amendment 1: v_order, if it passes 1 and 2, replaces the base, or the
    # winner when it reads out-of-order synthetic ink (V2o) better by at
    # least order_gain_min_points.
    if haskey(decisions, "v_order") && decisions["v_order"].passes
        if winner == "base"
            winner = "v_order"
        elseif haskey(synth, "v_order/v2o") && haskey(synth, "$winner/v2o")
            gain = synth["v_order/v2o"].mean - synth["$winner/v2o"].mean
            out["v_order_v2o_gain"] = gain
            gain >= sel["order_gain_min_points"] && (winner = "v_order")
        else
            pending("v2o readings for the order preference")
        end
    end
    out["winner"] = winner
    winner == "base" && return out
    # Release seed (uses R once more).
    rates = o[winner].seed_rates
    seed = first(sort(SEEDS; by = s -> (-rates[s], s)))
    out["release_seed"] = seed
    # Decoding arm: --syntax 0 against the default, release seed, all of R.
    all_ids = sort(collect(keys(g)))
    dflt = per_file(joinpath(work, "eval", winner, seed, "r"))
    syn = per_file(joinpath(work, "eval", winner, seed, "r-syntax"))
    if isnothing(syn)
        pending("$winner $seed r-syntax")
        return out
    end
    a = decoding_arm(dflt, syn, all_ids, g, rules["decoding"]["alpha"], sel["category_max_loss_formulas"])
    out["syntax_arm"] = a
    # Amendment 2: order-fix v3 on top of the kept syntax setting.
    ref = a.kept ? syn : dflt
    fix = per_file(joinpath(work, "eval", winner, seed, "r-orderfix"))
    if get(get(rules["decoding"], "order", Dict()), "status", "") != "registered"
        return out
    elseif isnothing(fix)
        pending("$winner $seed r-orderfix")
    else
        b = decoding_arm(ref, fix, all_ids, g, rules["decoding"]["order"]["alpha"],
                         sel["category_max_loss_formulas"])
        in_ids = [id for id in all_ids if g[id].order == "in"]
        w(x, id) = !isnothing(x[id].errors) && x[id].errors <= 2
        in_fixed = count(id -> !w(ref, id) && w(fix, id), in_ids)
        in_broken = count(id -> w(ref, id) && !w(fix, id), in_ids)
        in_known = !isempty(in_ids)
        in_known || pending("order column of r-groups.tsv (order-fix in-order check)")
        out["order_arm"] = (; b..., in_order_fixed = in_fixed, in_order_broken = in_broken,
                            kept = b.kept && in_known && in_broken <= in_fixed)
    end
    return out
end

"A decoding arm against a reference reading on all of R (rule [decoding])."
function decoding_arm(ref, new, ids, g, alpha, max_loss)
    w(x, id) = !isnothing(x[id].errors) && x[id].errors <= 2
    fixed = count(id -> !w(ref, id) && w(new, id), ids)
    broken = count(id -> w(ref, id) && !w(new, id), ids)
    p = sign_test(fixed, broken)
    lost = Dict(grp => count(id -> g[id].group == grp && w(ref, id) && !w(new, id), ids) -
                       count(id -> g[id].group == grp && !w(ref, id) && w(new, id), ids)
                for grp in unique(x.group for x in values(g)))
    keep = fixed > broken && p < alpha && all(<=(max_loss), values(lost))
    return (; fixed, broken, p, groups_lost = lost, kept = keep)
end

function m812_main(args)
    length(args) == 3 || error("usage: m8_12_select.jl RULES WORK OUT.json")
    out = m812_select(args[1], args[2])
    write(args[3], JSON.json(out, 2))
    println("winner: ", get(out, "winner", "pending"), "; pending: ", join(out["pending"], ", "))
end

abspath(PROGRAM_FILE) == (@__FILE__) && m812_main(ARGS)
