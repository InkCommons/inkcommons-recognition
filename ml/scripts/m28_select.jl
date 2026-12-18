# M2.8 decision rule. First frozen in fcd5e30 before any score. Revised
# after the M2.7b baseline was measured and before any training, with no
# score of the new arms seen: the augmented gains were 2 and 1 points, the
# baseline showed 2 points would need an augmented CER below M2.7b's native
# CER. Every other condition is unchanged.
# Reads the validation output of scripts/m28-score.sh and writes the choice.
# Usage: julia ml/scripts/m28_select.jl VALID_OUT OUT.json
#
# Models are labelled "<arm>/<seed>". "baseline/<seed>" is the M2.7b (b)
# checkpoint that seed started from (seed 27 is the demo candidate). Only
# "robust" can be chosen; "control" (the same continuation without the
# augmented samples) measures what extra epochs alone do.
import JSON, SHA

const ARMS = ["control", "robust"]
const CANDIDATE = "robust"
const SEEDS = ["7", "17", "27"]
const MODE = "strokes"  # the recogniser default
const VARIANTS = ["broken", "print", "mouse"]

# Gates, on validation splits only (held-out anglaise hand, PluColl dev),
# preview decoder (beam 4, 4-gram LM, 0.35 / 1.5 / 1.0). Absolute points,
# compared exactly.
const ROBUST_GAIN = 1 // 100       # 1. mean augmented CER at least 1.0 point below the baseline
const CONTROL_GAIN = 1 // 200     # 2. ... and at least 0.5 point below the control arm
const PROSE_REGRESSION = 2 // 1000   # 3. tablet native CER, each language
const LETTER_REGRESSION = 2 // 1000  # 4. tablet after-the-letter CER, each language, strokes and off
const NUMERIC_REGRESSION = 2 // 1000 # 5. numeric evaluation CER, all classes, outputType auto
const REAL_REGRESSION = 1 // 100    # 6. PluColl English CER

# Weights of the strict pooled CER that ranks the passing seeds.
const WEIGHTS = [
    [("robust", v, l) => 0.40 / 6 for v in VARIANTS for l in ("fr", "en")];
    ("plucoll", "native", "en") => 0.25;
    ("numeric", "fr") => 0.05; ("numeric", "en") => 0.05;
    ("tablet", "native", "fr") => 0.05; ("tablet", "native", "en") => 0.05;
    ("tablet", "letter", "fr") => 0.0375; ("tablet", "letter", "en") => 0.0375;
    ("special", "native", "fr") => 0.0375; ("special", "native", "en") => 0.0375;
]

# (char edits, chars) per (model, corpus, order, mode, language), per
# (model, "numeric", language, class) and per (model, "robust", variant, mode, language).
function read_scores(dir)
    rows = Dict{Tuple,Tuple{Int,Int}}()
    for line in Iterators.drop(eachline(joinpath(dir, "prose", "summary.tsv")), 1)
        f = split(line, '\t')
        rows[Tuple(f[1:5])] = (parse(Int, f[6]), parse(Int, f[7]))
    end
    for line in Iterators.drop(eachline(joinpath(dir, "numeric.tsv")), 1)
        f = split(line, '\t')
        rows[(f[1], "numeric", f[2], f[3])] = (parse(Int, f[4]), parse(Int, f[5]))
    end
    for line in Iterators.drop(eachline(joinpath(dir, "robust.tsv")), 1)
        f = split(line, '\t')
        rows[(f[1], "robust", f[2], f[3], f[4])] = (parse(Int, f[5]), parse(Int, f[6]))
    end
    return rows
end

# Pooled (edits, chars) of a view over the given seeds.
function pooled(rows, arm, seeds, view; mode = MODE, class = "all")
    function key(s)
        m = "$arm/$s"
        view[1] == "numeric" && return (m, "numeric", view[2], class)
        view[1] == "robust" && return (m, "robust", view[2], mode, view[3])
        return (m, view[1], view[2], mode, view[3])
    end
    return reduce((a, b) -> a .+ b, (rows[key(s)] for s in seeds))
end

# Exact rationals: a gate at its threshold passes, whatever the rounding.
cer(c) = c[1] // c[2]
score(rows, arm, seeds) = sum(w * cer(pooled(rows, arm, seeds, v)) for (v, w) in WEIGHTS)

# Mean over the new sets (broken, print, mouse) of each set's CER, pooled
# over both languages. The sets are twins with the same characters, so this
# equals the CER pooled over all of them.
augmented(rows, arm, seeds) =
    sum(cer(pooled(rows, arm, seeds, ("robust", v, "fr")) .+ pooled(rows, arm, seeds, ("robust", v, "en")))
        for v in VARIANTS) // length(VARIANTS)

# Every gate for `arm` on `seeds` against the baseline and the control.
function gates(rows, arm, seeds)
    base(v; kw...) = cer(pooled(rows, "baseline", seeds, v; kw...))
    mine(v; kw...) = cer(pooled(rows, arm, seeds, v; kw...))
    g = Dict{String,Bool}()
    a = augmented(rows, arm, seeds)
    g["robust_vs_baseline"] = a <= augmented(rows, "baseline", seeds) - ROBUST_GAIN
    g["robust_vs_control"] = a <= augmented(rows, "control", seeds) - CONTROL_GAIN
    for lang in ("fr", "en")
        v = ("tablet", "native", lang)
        g["prose_$lang"] = mine(v) <= base(v) + PROSE_REGRESSION
        for m in ("strokes", "off")
            l = ("tablet", "letter", lang)
            g["letter_$(lang)_$m"] = mine(l; mode = m) <= base(l; mode = m) + LETTER_REGRESSION
        end
    end
    n = ("numeric", "all")
    g["numeric"] = mine(n) <= base(n) + NUMERIC_REGRESSION
    r = ("plucoll", "native", "en")
    g["real"] = mine(r) <= base(r) + REAL_REGRESSION
    return g
end

# The candidate is eligible when it passes every gate pooled over the three
# seeds and at least one seed passes every gate against its own baseline
# and control. Its passing seed with the lowest weighted CER is chosen,
# ties 7, 17, 27. Otherwise nothing is chosen and M2.7b stays.
function choose(rows)
    passed(g) = all(values(g))
    arm_gates = gates(rows, CANDIDATE, SEEDS)
    seed_gates = Dict(s => gates(rows, CANDIDATE, [s]) for s in SEEDS)
    passing = filter(s -> passed(seed_gates[s]), SEEDS)
    eligible = passed(arm_gates) && !isempty(passing)
    names = [ARMS; "baseline"]
    scores = Dict(a => score(rows, a, SEEDS) for a in names)
    seed_scores = Dict(a => Dict(s => score(rows, a, [s]) for s in SEEDS) for a in names)
    augmented_cer = Dict(a => Float64(augmented(rows, a, SEEDS)) for a in names)
    seed = nothing
    if eligible
        seed = passing[argmin([(seed_scores[CANDIDATE][s], i) for (i, s) in enumerate(passing)])]
    end
    return (; arm = eligible ? CANDIDATE : nothing, seed, eligible, arm_gates, seed_gates,
            scores, seed_scores, augmented_cer)
end

if abspath(PROGRAM_FILE) == @__FILE__
    length(ARGS) == 2 || error("m28_select.jl VALID_OUT OUT.json")
    rows = read_scores(ARGS[1])
    choice = choose(rows)
    digest(path) = bytes2hex(open(SHA.sha256, path))
    inputs = (; prose_sha256 = digest(joinpath(ARGS[1], "prose", "summary.tsv")),
              numeric_sha256 = digest(joinpath(ARGS[1], "numeric.tsv")),
              robust_sha256 = digest(joinpath(ARGS[1], "robust.tsv")),
              rule_sha256 = digest(@__FILE__))
    write(ARGS[2], JSON.json((; choice..., inputs)))
    if isnothing(choice.arm)
        println("Nothing chosen: M2.7b stays")
    else
        println("Frozen $(choice.arm), seed $(choice.seed)")
    end
end
