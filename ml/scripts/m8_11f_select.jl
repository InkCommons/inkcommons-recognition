# M8.11f selection: apply eval/thresholds/m8.11f-latex-prior.toml to the dev
# readings of scripts/m8.11f.sh and write the selection with aggregates only.
# Usage: julia --project=ml ml/scripts/m8_11f_select.jl RULES WORK OUT
using TOML, JSON, SHA

function m811f_scores(dir)
    d = Dict{String,Float64}()
    for line in eachline(joinpath(dir, "scores.tsv"))
        k, v = split(line, '\t')
        k == "metric" && continue
        x = tryparse(Float64, v)
        x === nothing || (d[k] = x)
    end
    return (; formulas = Int(d["expressions"]), exact = 100d["expression_rate"],
        within2 = 100d["within_2_errors"], symbols = 100d["symbol_classes_recall"],
        relations = 100d["relation_classes_recall"])
end

m811f_row(arm, w, s) = Dict{String,Any}("arm" => arm, "weight" => w, "S" => m811f_S(s),
    (string(k) => v for (k, v) in pairs(s))...)

"Mean of the within-two-errors rate and the symbol and relation recalls, in points."
m811f_S(s) = (s.within2 + s.symbols + s.relations) / 3

"""
    m811f_choose(rules, work) -> Dict

Best weight per arm, then the pick among the four new arms: within
`tie_points` of the best, prefer permissive, then text only, then the
smaller file. Adopt it if it beats the trigram's best by `gain_points` and
does not lower the within-two-errors rate.
"""
function m811f_choose(rules, work)
    sel = rules["selection"]
    rows = Dict{String,Any}[]
    let s = m811f_scores(joinpath(work, "eval", "none"))
        push!(rows, m811f_row("none", 0.0, s))
    end
    for arm in rules["priors"]["arms"], w in rules["priors"]["weights"]
        arm == "none" && continue
        s = m811f_scores(joinpath(work, "eval", arm, string(w)))
        push!(rows, m811f_row(arm, w, s))
    end
    best = Dict{String,Any}()
    for row in rows
        a = row["arm"]
        (!haskey(best, a) || row["S"] > best[a]["S"]) && (best[a] = row)
    end
    size_of(a) = a in ("none", "trigram") ? 0 : filesize(joinpath(work, "priors", "$a.tsv"))
    new = ["p-text", "s-text", "p-lm", "s-lm"]
    top = maximum(best[a]["S"] for a in new)
    rank(a) = (startswith(a, "s-"), endswith(a, "-lm"), size_of(a))
    pick = first(sort([a for a in new if best[a]["S"] >= top - sel["tie_points"]]; by = rank))
    t, p = best["trigram"], best[pick]
    adopt = p["S"] - t["S"] >= sel["gain_points"] && p["within2"] >= t["within2"]
    return Dict("readings" => rows, "best_per_arm" => best, "pick" => pick, "adopt" => adopt,
        "trigram_S" => t["S"], "pick_S" => p["S"])
end

function m811f_main(rules_path, work, out)
    result = m811f_choose(TOML.parsefile(rules_path), work)
    result["rules_sha256"] = bytes2hex(open(sha256, rules_path))
    open(out, "w") do io
        JSON.print(io, result, 2)
    end
    r(x) = round(x; digits = 2)
    println("arm      weight  exact  ≤2     sym    rel    S")
    for row in sort(result["readings"]; by = x -> (x["arm"], x["weight"]))
        println(rpad(row["arm"], 9), rpad(row["weight"], 8), rpad(r(row["exact"]), 7),
            rpad(r(row["within2"]), 7), rpad(r(row["symbols"]), 7), rpad(r(row["relations"]), 7),
            r(row["S"]))
    end
    p, t = result["best_per_arm"][result["pick"]], result["best_per_arm"]["trigram"]
    println("pick $(result["pick"]) (weight $(p["weight"]), S $(r(p["S"]))) vs trigram ",
        "(weight $(t["weight"]), S $(r(t["S"]))): ", result["adopt"] ? "adopt" : "keep the trigram")
end

if abspath(PROGRAM_FILE) == @__FILE__
    m811f_main(ARGS...)
end
