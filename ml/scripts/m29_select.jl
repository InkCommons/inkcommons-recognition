# M2.9 decision rule, frozen before any training. Reads the validation
# output of scripts/m29-score.sh and writes the choice.
# Usage: julia ml/scripts/m29_select.jl VALID_OUT OUT.json
#
# Models are labelled "<arm>/<seed>". "baseline/<seed>" is the M2.8 (b)
# checkpoint that seed started from (seed 27 is the published
# m2.8-preview). "delayed" and "start" can be chosen; "control" (the M2.8
# (b) training set for six more epochs) measures what extra epochs alone do.
import JSON, SHA

const ARMS = ["control", "delayed", "start"]
const CANDIDATES = ["delayed", "start"]
const SEEDS = ["7", "17", "27"]
const MODE = "strokes"  # the recogniser default
const NEW_VIEWS = [("digits", "native"), ("digits", "school"), ("accents", "native"),
                   ("accents", "letter"), ("accents", "school"), ("shapes", "native")]
const DIGIT_VIEWS = NEW_VIEWS[1:2]
const ACCENT_VIEWS = NEW_VIEWS[3:5]
const M28_VARIANTS = ["broken", "print", "mouse"]

# Gates, on validation splits only (held-out hand, PluColl dev), preview
# decoder (beam 4, 4-gram LM, 0.35 / 1.5 / 1.0). Absolute points, compared
# exactly. The thresholds were set after the M2.8 baseline was measured on
# these sets and before any training (see the report): accented capitals
# (about 230 per seed) and leading characters (400 samples per set) vary
# too much between seeds for a zero tolerance.
const NEW_GAIN = 1 // 100            # 1. mean CER of the six M2.9 views, at least 1.0 point below M2.8
const CONTROL_GAIN = 1 // 200        # 2. ... and at least 0.5 point below the control arm
const DIGIT_GAIN = 1 // 100          # 3. delayed digit bars: mean of the two digit views, 1.0 point below M2.8
const ACCENT_REGRESSION = 0 // 1     # 4. delayed accents: mean of the three accent views, no worse than M2.8
const CAPITAL_LOSS = 1 // 100        # 5. accented capitals read exactly (special + accents, French), at most 1.0 point fewer than M2.8
const LEADING_REGRESSION = 1 // 200  # 6. leading character wrong (numeric + digits), at most 0.5 point more often than M2.8
const M28_REGRESSION = 2 // 1000     # 7. mean CER of the M2.8 broken, print and mouse sets
const PROSE_REGRESSION = 2 // 1000   # 8. tablet native CER, each language
const LETTER_REGRESSION = 2 // 1000  # 9. tablet after-the-letter CER, each language, strokes and off
const NUMERIC_REGRESSION = 2 // 1000 # 10. numeric evaluation CER, all classes, outputType auto
const SPECIAL_REGRESSION = 5 // 1000 # 11. special words CER, each language
const REAL_REGRESSION = 1 // 100     # 12. PluColl English CER

# Weights of the score that ranks eligible arms and their passing seeds.
const WEIGHTS = [
    [("m29", s, o) => 0.40 / 6 for (s, o) in NEW_VIEWS];
    ("first",) => 0.10;
    [("robust", v) => 0.10 / 3 for v in M28_VARIANTS];
    ("plucoll", "native", "en") => 0.15;
    ("numeric",) => 0.05;
    ("tablet", "native", "fr") => 0.05; ("tablet", "native", "en") => 0.05;
    ("tablet", "letter", "fr") => 0.025; ("tablet", "letter", "en") => 0.025;
    ("special", "native", "fr") => 0.025; ("special", "native", "en") => 0.025;
]

# (count, total) per key:
#   (model, corpus, order, mode, language)  prose/summary.tsv: char edits, chars
#   (model, "capitals", corpus, order, language)  accented capitals read, total
#   (model, "numeric", language, class)     numeric.tsv
#   (model, "robust", variant, mode, language)  robust.tsv
#   (model, "m29", set, order, language)    m29.tsv
#   (model, "first", set)                   first.tsv: leading characters wrong, samples
function read_scores(dir)
    rows = Dict{Tuple,Tuple{Int,Int}}()
    lines(name) = Iterators.drop(eachline(joinpath(dir, name)), 1)
    header = split(first(eachline(joinpath(dir, "prose", "summary.tsv"))), '\t')
    ok, total = findfirst(==("accented_capitals_ok"), header), findfirst(==("accented_capitals"), header)
    for line in lines(joinpath("prose", "summary.tsv"))
        f = split(line, '\t')
        rows[Tuple(f[1:5])] = (parse(Int, f[6]), parse(Int, f[7]))
        rows[(f[1], "capitals", f[2], f[3], f[4], f[5])] = (parse(Int, f[ok]), parse(Int, f[total]))
    end
    for line in lines("numeric.tsv")
        f = split(line, '\t')
        rows[(f[1], "numeric", f[2], f[3])] = (parse(Int, f[4]), parse(Int, f[5]))
    end
    for line in lines("robust.tsv")
        f = split(line, '\t')
        rows[(f[1], "robust", f[2], f[3], f[4])] = (parse(Int, f[5]), parse(Int, f[6]))
    end
    mheader = split(first(eachline(joinpath(dir, "m29.tsv"))), '\t')
    mok, mtotal = findfirst(==("accented_capitals_ok"), mheader), findfirst(==("accented_capitals"), mheader)
    for line in lines("m29.tsv")
        f = split(line, '\t')
        rows[(f[1], "m29", f[2], f[3], f[4])] = (parse(Int, f[5]), parse(Int, f[6]))
        rows[(f[1], "capitals", f[2], f[3], MODE, f[4])] = (parse(Int, f[mok]), parse(Int, f[mtotal]))
    end
    for line in lines("first.tsv")
        f = split(line, '\t')
        rows[(f[1], "first", f[2])] = (parse(Int, f[4]), parse(Int, f[3]))
    end
    return rows
end

add(a, b) = a .+ b
sumrows(rows, keys) = reduce(add, (rows[k] for k in keys))

# Pooled (count, total) of a view over the given seeds.
function pooled(rows, arm, seeds, view; mode = MODE)
    function keys(s)
        m = "$arm/$s"
        kind = view[1]
        kind == "numeric" && return [(m, "numeric", "all", "all")]
        kind == "first" && return [(m, "first", "numeric"), (m, "first", "digits")]
        kind == "robust" && return [(m, "robust", view[2], mode, l) for l in ("fr", "en")]
        kind == "m29" && return [(m, "m29", view[2], view[3], l) for l in ("fr", "en")]
        kind == "capitals" && return [(m, "capitals", "special", "native", mode, "fr"),
                                      (m, "capitals", "accents", "native", mode, "fr")]
        return [(m, kind, view[2], mode, view[3])]
    end
    return reduce(add, (sumrows(rows, keys(s)) for s in seeds))
end

# Exact rationals: a gate at its threshold passes, whatever the rounding.
rate(c) = c[1] // c[2]
score(rows, arm, seeds) = sum(w * rate(pooled(rows, arm, seeds, v)) for (v, w) in WEIGHTS)
# Mean of the per-view CER (each pooled over both languages).
mean_cer(rows, arm, seeds, views) =
    sum(rate(pooled(rows, arm, seeds, ("m29", s, o))) for (s, o) in views) // length(views)
m28_mean(rows, arm, seeds) =
    sum(rate(pooled(rows, arm, seeds, ("robust", v))) for v in M28_VARIANTS) // length(M28_VARIANTS)

# Every gate for `arm` on `seeds` against the baseline and the control.
function gates(rows, arm, seeds)
    base(v; kw...) = rate(pooled(rows, "baseline", seeds, v; kw...))
    mine(v; kw...) = rate(pooled(rows, arm, seeds, v; kw...))
    g = Dict{String,Bool}()
    new = mean_cer(rows, arm, seeds, NEW_VIEWS)
    g["new_vs_baseline"] = new <= mean_cer(rows, "baseline", seeds, NEW_VIEWS) - NEW_GAIN
    g["new_vs_control"] = new <= mean_cer(rows, "control", seeds, NEW_VIEWS) - CONTROL_GAIN
    g["digits"] = mean_cer(rows, arm, seeds, DIGIT_VIEWS) <=
                  mean_cer(rows, "baseline", seeds, DIGIT_VIEWS) - DIGIT_GAIN
    g["accents"] = mean_cer(rows, arm, seeds, ACCENT_VIEWS) <=
                   mean_cer(rows, "baseline", seeds, ACCENT_VIEWS) + ACCENT_REGRESSION
    g["capitals"] = mine(("capitals",)) >= base(("capitals",)) - CAPITAL_LOSS
    g["leading"] = mine(("first",)) <= base(("first",)) + LEADING_REGRESSION
    g["m28_sets"] = m28_mean(rows, arm, seeds) <= m28_mean(rows, "baseline", seeds) + M28_REGRESSION
    for lang in ("fr", "en")
        v = ("tablet", "native", lang)
        g["prose_$lang"] = mine(v) <= base(v) + PROSE_REGRESSION
        for m in ("strokes", "off")
            l = ("tablet", "letter", lang)
            g["letter_$(lang)_$m"] = mine(l; mode = m) <= base(l; mode = m) + LETTER_REGRESSION
        end
        s = ("special", "native", lang)
        g["special_$lang"] = mine(s) <= base(s) + SPECIAL_REGRESSION
    end
    g["numeric"] = mine(("numeric",)) <= base(("numeric",)) + NUMERIC_REGRESSION
    r = ("plucoll", "native", "en")
    g["real"] = mine(r) <= base(r) + REAL_REGRESSION
    return g
end

# A candidate arm is eligible when it passes every gate pooled over the
# three seeds and at least one seed passes every gate against its own
# baseline and control. Among eligible arms the lowest pooled score wins
# (ties: delayed, then start), then its passing seed with the lowest score
# (ties 7, 17, 27). Otherwise nothing is chosen and M2.8 stays.
function choose(rows)
    passed(g) = all(values(g))
    arm_gates = Dict(a => gates(rows, a, SEEDS) for a in CANDIDATES)
    seed_gates = Dict(a => Dict(s => gates(rows, a, [s]) for s in SEEDS) for a in CANDIDATES)
    passing = Dict(a => filter(s -> passed(seed_gates[a][s]), SEEDS) for a in CANDIDATES)
    eligible = filter(a -> passed(arm_gates[a]) && !isempty(passing[a]), CANDIDATES)
    names = [ARMS; "baseline"]
    scores = Dict(a => score(rows, a, SEEDS) for a in names)
    seed_scores = Dict(a => Dict(s => score(rows, a, [s]) for s in SEEDS) for a in names)
    new_cer = Dict(a => Float64(mean_cer(rows, a, SEEDS, NEW_VIEWS)) for a in names)
    leading = Dict(a => Float64(rate(pooled(rows, a, SEEDS, ("first",)))) for a in names)
    arm = seed = nothing
    if !isempty(eligible)
        arm = eligible[argmin([(scores[a], i) for (i, a) in enumerate(eligible)])]
        p = passing[arm]
        seed = p[argmin([(seed_scores[arm][s], i) for (i, s) in enumerate(p)])]
    end
    return (; arm, seed, eligible, arm_gates, seed_gates,
            scores = Dict(a => Float64(v) for (a, v) in scores),
            seed_scores = Dict(a => Dict(s => Float64(v) for (s, v) in d) for (a, d) in seed_scores),
            new_cer, leading)
end

if abspath(PROGRAM_FILE) == @__FILE__
    length(ARGS) == 2 || error("m29_select.jl VALID_OUT OUT.json")
    rows = read_scores(ARGS[1])
    choice = choose(rows)
    digest(path) = bytes2hex(open(SHA.sha256, path))
    inputs = Dict(name => digest(joinpath(ARGS[1], path))
                  for (name, path) in (("prose", joinpath("prose", "summary.tsv")), ("numeric", "numeric.tsv"),
                                       ("robust", "robust.tsv"), ("m29", "m29.tsv"), ("first", "first.tsv")))
    inputs["rule"] = digest(@__FILE__)
    write(ARGS[2], JSON.json((; choice..., inputs)))
    if isnothing(choice.arm)
        println("Nothing chosen: M2.8 stays")
    else
        println("Frozen $(choice.arm), seed $(choice.seed)")
    end
end
