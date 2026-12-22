# M2.10 dev scoring and selection (eval/thresholds/m2.10-real.toml).
#
#   julia --project=ml ml/scripts/m2_10_select.jl READINGS.jsonl GUARD_DIR OUT.json
#
# READINGS: `inkinbox read-lines` rows on the line-heldout dev, models named
# `base` and `<arm>-<seed>` (arms f00 r05 r15 r30, seeds 7 17 27), each read
# with the four decoding arms (row field `decoding`). The training arms are
# chosen on plain decoding; the decoding arms are then chosen on the selected
# checkpoint (the baseline if no arm wins) and reported on the baseline. GUARD_DIR: the run's
# scores/<model>/<corpus>/cer.tsv (lang, errors, chars). Writes aggregates
# only (never a truth or a reading) and prints the decision. Category limits
# follow amendment 1 of the rule: max(2 points, one character error).
import JSON
using Unicode

const ARMS = ["f00", "r05", "r15", "r30"]
const SEEDS = [7, 17, 27]
const CATEGORIES = ["letters", "words", "sentences", "numbers", "symbols"]
const ORDER = ["baseline", "f00", "r05", "r15", "r30"]
const GUARD = ["m29/robust", "m29/numeric"]
const GUARD_MAX = 0.5
const CATEGORY_MAX = 2.0
# Amendment 1: a category may also lose one character error (max of both).
const CATEGORY_MIN_CHARS = 1.0
const NUMBERS_NO_SPACE_MAX = 1.0
const TIE = 0.5
const DEV_GAIN_MIN = 1.0
const REAL_OVER_CONTROL_MIN = 0.5
# Decoding arms, cheapest first (ties go to the cheaper).
const DECODINGS = ["plain", "lexicon", "tta", "lexicon_tta"]

# The strict CER normalisation: NFC, trimmed, runs of spaces collapsed.
norm(s) = replace(strip(Unicode.normalize(s, :NFC)), r"\s+" => " ")
nospace(s) = replace(Unicode.normalize(s, :NFC), r"\s+" => "")

function levenshtein(a, b)
    a, b = collect(a), collect(b)
    d = collect(0:length(b))
    for (i, x) in enumerate(a)
        prev, d[1] = d[1], i
        for (j, y) in enumerate(b)
            prev, d[j+1] = d[j+1], min(d[j+1] + 1, d[j] + 1, prev + (x == y ? 0 : 1))
        end
    end
    return d[end]
end

# Spaces removed, the reading is the truth without its last digit.
final_digit_missing(truth, top) =
    (t = nospace(truth); !isempty(t) && isdigit(last(t)) && nospace(top) == chop(t))

rate(e, n) = n == 0 ? 0.0 : 100 * e / n

# Amendment 1: the largest CER loss allowed in a category of n reference
# characters, the larger of CATEGORY_MAX points and CATEGORY_MIN_CHARS errors.
# The 1e-9 absorbs rounding: a loss of exactly one character is allowed.
category_limit(n) = max(CATEGORY_MAX, rate(CATEGORY_MIN_CHARS, n)) + 1e-9

function metrics(rows)
    e = n = exact = 0
    cat = Dict(c => [0, 0] for c in CATEGORIES)
    ns = [0, 0]; missing_last = numbers = 0
    for r in rows
        t, h = norm(r["truth"]), norm(r["top"])
        k = levenshtein(t, h)
        e += k; n += length(t); exact += t == h
        c = r["category"]
        haskey(cat, c) && (cat[c] .+= (k, length(t)))
        if c == "numbers"
            ns .+= (levenshtein(nospace(t), nospace(h)), length(nospace(t)))
            numbers += 1
            missing_last += final_digit_missing(t, h)
        end
    end
    return Dict("samples" => length(rows), "cer" => rate(e, n), "exact" => exact,
                "cer_by_category" => Dict(c => rate(v...) for (c, v) in cat),
                "chars_by_category" => Dict(c => v[2] for (c, v) in cat),
                "cer_numbers_no_space" => rate(ns...),
                "final_digit_missing" => missing_last, "numbers" => numbers)
end

function guard(dir, model)
    out = Dict{String,Float64}()
    for c in [GUARD; "m210/long-numbers"]
        e = n = 0
        for line in eachline(joinpath(dir, model, c, "cer.tsv"))
            f = split(line, '\t'); e += parse(Int, f[2]); n += parse(Int, f[3])
        end
        out[c] = rate(e, n)
    end
    return out
end

mean(x) = sum(x) / length(x)

# The [decoding] rule on one checkpoint: against its plain decoding, no
# category loses more than 2 points (amendment 1: or one character error of
# the category, whichever is larger) and numbers without spaces at most 1;
# winner the lowest dev CER, ties within 0.5 going to the cheaper arm.
function decode(m, model)
    plain = m[model]
    arms = Dict{String,Any}()
    for d in DECODINGS
        x = m[d == "plain" ? model : "$d:$model"]
        ok = all(x["cer_by_category"][c] <= plain["cer_by_category"][c] + category_limit(plain["chars_by_category"][c]) for c in CATEGORIES) &&
             x["cer_numbers_no_space"] <= plain["cer_numbers_no_space"] + NUMBERS_NO_SPACE_MAX
        arms[d] = Dict("cer" => x["cer"], "eligible" => ok)
    end
    eligible = [d for d in DECODINGS if arms[d]["eligible"]]
    best = minimum(arms[d]["cer"] for d in eligible)
    return Dict("arms" => arms, "winner" => first(d for d in eligible if arms[d]["cer"] <= best + TIE))
end

function main(readings, guard_dir, out)
    rows = [JSON.parse(l) for l in eachline(readings) if !isempty(l)]
    by = Dict{String,Vector{Any}}()
    for r in rows
        d = get(r, "decoding", "plain")
        d in DECODINGS || error("unknown decoding $d")
        push!(get!(by, d == "plain" ? r["model"] : "$d:$(r["model"])", Any[]), r)
    end
    samples = Set(r["sample"] for r in rows if r["model"] == "base")
    all(Set(r["sample"] for r in v) == samples for v in values(by)) ||
        error("every model must read the same samples")
    m = Dict(k => metrics(v) for (k, v) in by)
    g = Dict(k => guard(guard_dir, k) for k in keys(m) if !occursin(':', k))
    base = m["base"]
    arm_scores = Dict{String,Any}("baseline" => Dict("cer" => base["cer"], "eligible" => true,
                                                    "cer_by_category" => base["cer_by_category"],
                                                    "cer_numbers_no_space" => base["cer_numbers_no_space"]))
    for a in ARMS
        names = ["$a-$s" for s in SEEDS]
        ms = [m[n] for n in names]
        cat = Dict(c => mean([x["cer_by_category"][c] for x in ms]) for c in CATEGORIES)
        nsp = mean([x["cer_numbers_no_space"] for x in ms])
        guard_ok = all(g[n][c] <= g["base"][c] + GUARD_MAX for n in names for c in GUARD)
        cat_ok = all(cat[c] <= base["cer_by_category"][c] + category_limit(base["chars_by_category"][c]) for c in CATEGORIES)
        ns_ok = nsp <= base["cer_numbers_no_space"] + NUMBERS_NO_SPACE_MAX
        arm_scores[a] = Dict("cer" => mean([x["cer"] for x in ms]), "cer_by_category" => cat,
                             "cer_numbers_no_space" => nsp, "guard_ok" => guard_ok,
                             "eligible" => guard_ok && cat_ok && ns_ok,
                             "seeds" => Dict(string(s) => m["$a-$s"]["cer"] for s in SEEDS))
    end
    eligible = [a for a in ORDER if arm_scores[a]["eligible"]]
    best = minimum(arm_scores[a]["cer"] for a in eligible)
    winner = first(a for a in eligible if arm_scores[a]["cer"] <= best + TIE)
    seed = winner == "baseline" ? nothing :
           SEEDS[argmin([m["$winner-$s"]["cer"] for s in SEEDS])]
    accepted = winner != "baseline" &&
               base["cer"] - arm_scores[winner]["cer"] >= DEV_GAIN_MIN
    from_real = winner in ("r05", "r15", "r30") &&
                arm_scores["f00"]["cer"] - arm_scores[winner]["cer"] >= REAL_OVER_CONTROL_MIN
    chosen = winner == "baseline" ? "base" : "$winner-$seed"
    decoding = Dict(k => decode(m, k) for k in unique([chosen, "base"]))
    result = Dict("rule" => "eval/thresholds/m2.10-real.toml", "dev_samples" => length(samples),
                  "models" => m, "guard" => g, "arms" => arm_scores, "winner" => winner,
                  "seed" => seed, "accepted" => accepted, "gain_from_real_ink" => from_real,
                  "checkpoint" => chosen, "decoding" => decoding,
                  "decoding_winner" => decoding[chosen]["winner"])
    open(io -> JSON.print(io, result, 2), out, "w")
    println("winner $winner seed $(something(seed, "-")) accepted $accepted from_real $from_real")
    for a in ORDER
        s = arm_scores[a]
        println(rpad(a, 9), " dev CER ", round(s["cer"]; digits = 2), " eligible ", s["eligible"])
    end
    for k in keys(decoding), d in DECODINGS
        s = decoding[k]["arms"][d]
        println(rpad("$k $d", 20), " dev CER ", round(s["cer"]; digits = 2), " eligible ", s["eligible"])
    end
    println("decoding on $chosen: ", decoding[chosen]["winner"])
end

if abspath(PROGRAM_FILE) == @__FILE__
    main(ARGS...)
end
