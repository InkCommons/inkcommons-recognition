#!/usr/bin/env -S julia --project=ml
# M8.11e: apply the selection of eval/thresholds/m8.11e.toml (with amendment
# 1, the prior arm) to the dev readings of scripts/m8.11e.sh.
#
#   julia --project=ml ml/scripts/m8_11e_select.jl RULES WORK OUT.json
#
# WORK/eval/<arm>/<seed>/ holds v1 and v6 (synthetic, without a prior) and
# w<weight>/{l2,l4,d} (list 2, the list 4 dev half and both together, D);
# WORK/eval/<arm>/<seed>/ptext<weight>/l4 the p-text reading of step 4a;
# WORK/eval/decoding/<prior>-<weight>/<arm>/ the decoding arms of step 5.
# Each step is applied when its readings exist; OUT records what is pending.
# The test half of list 4 is never read here. Writes aggregates only: no
# formula, prompt or reading.
import JSON, TOML

const ORDER = Dict("m8.11d" => 0, "n00" => 1, "n05" => 2, "n15" => 3)
const TRAINED = ["n00", "n05", "n15"]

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

"Aggregates of one reading, in percent, with its selection score S."
function reading(dir)
    isfile(joinpath(dir, "scores.tsv")) || return nothing
    s = scores_tsv(joinpath(dir, "scores.tsv"))
    n = round(Int, s["expressions"])
    r = (; formulas = n, exact = 100s["expression_rate"], within1 = 100s["within_1_error"],
         within2 = 100s["within_2_errors"], symbols = 100s["symbol_classes_recall"],
         relations = 100s["relation_classes_recall"],
         structure = 100s["structure_rate"])
    return (; r..., S = (r.within2 + r.symbols + r.relations) / 3,
            within2_count = round(Int, r.within2 * n / 100))
end

# Category token recall (rule [categories]) from latex.tsv.
const GREEK = ["\\alpha", "\\beta", "\\gamma", "\\delta", "\\epsilon", "\\theta", "\\lambda",
               "\\mu", "\\pi", "\\rho", "\\sigma", "\\tau", "\\phi", "\\omega", "\\Delta",
               "\\Sigma", "\\Pi", "\\Omega"]
tokens(s) = [m.match for m in eachmatch(r"\\[A-Za-z]+|\S", s)]

"Capital letters inside the numerator or denominator of any \\frac."
function frac_capitals(s)
    t = tokens(s)
    depth_in_frac = zeros(Int, length(t))   # >0 when inside a \frac argument
    out = String[]
    stack = Bool[]      # per open brace: is it a \frac argument?
    pending = 0         # \frac arguments still to open
    inside = 0
    for (i, x) in enumerate(t)
        if x == "\\frac"
            pending += 2
        elseif x == "{"
            arg = pending > 0
            arg && (pending -= 1)
            push!(stack, arg)
            arg && (inside += 1)
        elseif x == "}"
            isempty(stack) || (pop!(stack) && (inside -= 1))
        elseif inside > 0 && occursin(r"^[A-Z]$", x)
            push!(out, x)
        end
    end
    return out
end

function categories(dir)
    rows = [split(l, '\t') for l in readlines(joinpath(dir, "latex.tsv"))[2:end] if !isempty(l)]
    pick = Dict("functions" => t -> filter(in(["\\sin", "\\cos", "\\tan", "\\ln", "\\log", "\\exp"]), tokens(t)),
                "integrals" => t -> filter(==("\\int"), tokens(t)),
                "greek" => t -> filter(in(GREEK), tokens(t)),
                "capitals" => frac_capitals)
    out = Dict{String,Any}()
    for (name, f) in pick
        hit = total = 0
        for r in rows
            ref, hyp = f(r[2]), f(length(r) >= 3 ? r[3] : "")
            for k in unique(ref)
                hit += min(count(==(k), ref), count(==(k), hyp))
                total += count(==(k), ref)
            end
        end
        out[name] = (; recall = total == 0 ? nothing : 100hit / total, tokens = total)
    end
    return out
end

mean(xs) = sum(xs) / length(xs)
means(rs) = (; (k => mean(getfield.(rs, k)) for k in (:exact, :within1, :within2, :symbols, :relations, :structure, :S))...)

function select(rules_path, work)
    rules = TOML.parsefile(rules_path)
    seeds = rules["training"]["seeds"]
    sel, acc, pa = rules["selection"], rules["acceptance"], rules["prior_arm"]
    w0 = rules["prior"]["selection_weight"]
    ev(parts...) = joinpath(work, "eval", parts...)
    pending = String[]

    arms = Dict{String,Any}()
    for a in ["m8.11d"; TRAINED]
        per = Dict(string(s) => (; v1 = reading(ev(a, string(s), "v1")), v6 = reading(ev(a, string(s), "v6")),
                                 l2 = reading(ev(a, string(s), "w$w0", "l2")), l4 = reading(ev(a, string(s), "w$w0", "l4")),
                                 d = reading(ev(a, string(s), "w$w0", "d")))
                   for s in seeds)
        if any(isnothing(getfield(p, k)) for p in values(per) for k in (:v1, :d, :l4))
            push!(pending, "readings of $a"); continue
        end
        xs = collect(values(per))
        arms[a] = (; v1_exact = mean([x.v1.exact for x in xs]),
                   v6 = all(!isnothing(x.v6) for x in xs) ? means([x.v6 for x in xs]) : nothing,
                   d = means([x.d for x in xs]), l2 = means([x.l2 for x in xs]), l4 = means([x.l4 for x in xs]),
                   seeds = Dict(s => (; v1_exact = p.v1.exact, d = p.d, l4 = p.l4) for (s, p) in per))
    end
    m811c = reading(ev("m8.11c", "7", "w$w0", "d"))
    result = Dict{String,Any}("rule" => "eval/thresholds/m8.11e.toml with amendment 1",
                              "selection_weight" => w0, "arms" => arms,
                              "m8.11c" => isnothing(m811c) ? nothing :
                                  (; d = m811c, l4 = reading(ev("m8.11c", "7", "w$w0", "l4"))))
    if !isempty(pending)
        result["pending"] = pending
        return result
    end

    # Steps 1 to 3.
    floor = arms["m8.11d"].v1_exact - sel["v1_max_drop_points"]
    eligible = sort([a for a in keys(arms) if arms[a].v1_exact >= floor]; by = a -> ORDER[a])
    best = maximum(arms[a].d.S for a in eligible)
    close = [a for a in eligible if arms[a].d.S >= best - sel["tie_points"]]
    winner = close[1]
    per = arms[winner].seeds
    seed = sort(collect(keys(per)); by = s -> (-per[s].d.S, parse(Int, s)))[1]
    merge!(result, Dict("v1_floor" => floor, "eligible" => eligible, "close" => close,
                        "winner" => winner, "seed" => parse(Int, seed),
                        "checkpoint" => "$winner/$seed"))

    # Step 4: prior weight of the checkpoint. P2 is the trained arms' prior;
    # the baseline is read with its published prior (M8.11c at 0.25), and
    # step 4a then compares that prior with p-text at the same weight.
    base = winner == "m8.11d" ? "M8.11c" : "P2"
    if winner == "m8.11d"
        result["prior_weight"] = w0
    else
        ws = rules["prior"]["weights"]
        rs = Dict(w => reading(ev(winner, seed, "w$w", "d")) for w in ws)
        if any(isnothing, values(rs))
            push!(pending, "step 4: the checkpoint at every P2 weight (weights)")
            result["pending"] = pending
            return result
        end
        top = maximum(r.S for r in values(rs))
        near = [w for w in ws if rs[w].S >= top - sel["tie_points"]]
        w = w0 in near ? w0 : sort(near; by = x -> (abs(x - w0), x))[1]
        result["weights"] = Dict(string(k) => v for (k, v) in rs)
        result["prior_weight"] = w
    end
    w = result["prior_weight"]

    # Step 4a: the checkpoint's prior against p-text on the list 4 dev half.
    p2 = reading(ev(winner, seed, "w$w", "l4"))
    pt = reading(ev(winner, seed, "ptext$w", "l4"))
    result["prior"] = base
    if isnothing(pt)
        push!(pending, "step 4a: p-text reading (prior-arm)")
        result["pending"] = pending
        return result
    end
    adopt = pt.within2_count - p2.within2_count >= pa["min_gain_formulas"] && pt.S >= p2.S
    result["prior_arm"] = (; against = base, base = p2, p_text = pt, adopt_p_text = adopt,
                           base_categories = categories(ev(winner, seed, "w$w", "l4")),
                           p_text_categories = categories(ev(winner, seed, "ptext$w", "l4")))
    result["prior"] = adopt ? "p-text" : base

    # Step 5: decoding arms on the list 4 dev half.
    w = result["prior_weight"]
    default_dir = result["prior"] == "p-text" ? ev(winner, seed, "ptext$w", "l4") : ev(winner, seed, "w$w", "l4")
    dd = ev("decoding", "$(result["prior"])-$w")
    arms5 = Dict("single-off" => default_dir, "single-s0.5" => joinpath(dd, "single-s0.5"),
                 "fusion-off" => joinpath(dd, "fusion-off"), "fusion-s0.5" => joinpath(dd, "fusion-s0.5"))
    rs = Dict(k => reading(v) for (k, v) in arms5)
    if any(isnothing, values(rs))
        push!(pending, "step 5: decoding arms (decoding)")
        result["pending"] = pending
        return result
    end
    d = rs["single-off"]
    better = [k for k in keys(rs) if k != "single-off" &&
              rs[k].within2_count - d.within2_count >= sel["decoding_min_gain_formulas"] && rs[k].S >= d.S]
    decoding = isempty(better) ? "single-off" : sort(better; by = k -> -rs[k].S)[1]
    result["decoding"] = Dict("arms" => rs, "chosen" => decoding)
    final_dir = arms5[decoding]
    seconds(k) = JSON.parsefile(joinpath(arms5[k], "run.json"))["seconds"]
    result["decoding"]["seconds"] = Dict(k => seconds(k) for k in keys(arms5))

    # Acceptance against the m8.11d baseline (means over seeds on D; the
    # categories of the final configuration against the published m8.11d
    # seed 9, list 4 dev half).
    wa, b = arms[winner], arms["m8.11d"]
    cw = categories(final_dir)
    cb = categories(ev("m8.11d", "9", "w$w0", "l4"))
    gain(k) = (isnothing(cw[k].recall) || isnothing(cb[k].recall)) ? nothing : cw[k].recall - cb[k].recall
    checks = Dict("new_model" => winner != "m8.11d",
                  "v1_exact" => wa.v1_exact >= 100acc["v1_exact_min"],
                  "d_within2" => wa.d.within2 - b.d.within2 >= acc["d_within2_gain_min_points"],
                  "d_symbols" => wa.d.symbols - b.d.symbols >= acc["d_symbol_recall_gain_min_points"],
                  "functions" => something(gain("functions"), -Inf) >= acc["functions_recall_gain_min_points"],
                  "integrals" => something(gain("integrals"), -Inf) >= acc["integrals_recall_gain_min_points"],
                  "greek" => something(gain("greek"), 0.0) >= -acc["greek_recall_max_drop_points"],
                  "capitals" => something(gain("capitals"), 0.0) >= -acc["capitals_recall_max_drop_points"])
    result["categories"] = Dict("final" => cw, "m8.11d_seed9" => cb,
                                "gain_points" => Dict(k => gain(k) for k in keys(cw)))
    result["acceptance"] = checks
    result["all_accepted"] = all(values(checks))
    result["real_over_control"] = winner in ("n05", "n15") ?
        wa.d.within2 - arms["n00"].d.within2 >= acc["real_over_control_min_points"] : nothing
    result["pending"] = pending
    return result
end

function main(args)
    length(args) == 3 || error("usage: m8_11e_select.jl RULES WORK OUT.json")
    result = select(args[1], args[2])
    write(args[3], JSON.json(result, 2))
    r(x) = isnothing(x) ? "-" : string(round(x; digits = 2))
    for a in sort(collect(keys(result["arms"])); by = a -> ORDER[a])
        s = result["arms"][a]
        println(rpad(a, 7), " V1 ", r(s.v1_exact), "  V6 ", isnothing(s.v6) ? "-" : r(s.v6.exact),
                "  D exact $(r(s.d.exact)) ≤2 $(r(s.d.within2)) sym $(r(s.d.symbols)) rel $(r(s.d.relations)) S $(r(s.d.S))",
                "  L4 ≤2 $(r(s.l4.within2)) S $(r(s.l4.S))")
    end
    for k in ("winner", "seed", "prior", "prior_weight", "pending")
        haskey(result, k) && println(k, ": ", result[k])
    end
end

abspath(PROGRAM_FILE) == (@__FILE__) && main(ARGS)
