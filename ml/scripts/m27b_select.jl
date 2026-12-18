# M2.7b decision rule, frozen before any validation or test score was read.
# Reads the validation output of scripts/m27b-score.sh and writes the choice.
# Usage: julia ml/scripts/m27b_select.jl VALID_OUT OUT.json
#
# Models are labelled "<arm>/<seed>". "baseline/<seed>" is the M2.4d french
# checkpoint that seed started from (seed 27 is the M2.5 preview). Each
# seed is compared with its own baseline; an arm is compared through sums
# over the three seeds (pooled edits and characters).
import JSON, SHA

const ARMS = ["numeric", "numeric-special"]  # (a) (b), table order
const SEEDS = ["7", "17", "27"]
const MODE = "strokes"  # the recogniser default; `off` enters only gate 4

# Gates, all on validation splits (held-out anglaise hand, PluColl dev).
const DIGIT_CER_MAX = 0.10       # 1. numeric eval, digits, outputType auto + LM
const PROSE_REGRESSION = 0.002   # 2. tablet native CER, each language
const REAL_REGRESSION = 0.01     # 3. PluColl English CER
                                 # 4. tablet after-the-letter edits, strokes and off

# Strict pooled CER weights for ranking eligible arms and seeds.
# Prose views are (corpus, order, language), numeric views ("numeric", language).
const WEIGHTS = [
    ("plucoll", "native", "en") => 0.35,
    ("numeric", "fr") => 0.10, ("numeric", "en") => 0.10,
    ("tablet", "native", "fr") => 0.075, ("tablet", "native", "en") => 0.075,
    ("tablet", "letter", "fr") => 0.075, ("tablet", "letter", "en") => 0.075,
    ("special", "native", "fr") => 0.075, ("special", "native", "en") => 0.075,
]

# (char edits, chars) per (model, corpus, order, mode, language) and per
# (model, "numeric", language, class).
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
    return rows
end

# Pooled (edits, chars) of a view over the given seeds.
function pooled(rows, arm, seeds, view; mode = MODE, class = "all")
    key(s) = length(view) == 2 ? ("$arm/$s", view..., class) : ("$arm/$s", view[1], view[2], mode, view[3])
    return reduce((a, b) -> a .+ b, (rows[key(s)] for s in seeds))
end

cer(c) = c[1] / c[2]
score(rows, arm, seeds) = sum(w * cer(pooled(rows, arm, seeds, v)) for (v, w) in WEIGHTS)

# Every gate for `arm` on `seeds` against the baseline on the same seeds.
function gates(rows, arm, seeds)
    base(v; kw...) = pooled(rows, "baseline", seeds, v; kw...)
    mine(v; kw...) = pooled(rows, arm, seeds, v; kw...)
    g = Dict{String,Bool}()
    g["digits"] = cer(mine(("numeric", "all"); class = "digits")) < DIGIT_CER_MAX
    for lang in ("fr", "en")
        v = ("tablet", "native", lang)
        g["prose_$lang"] = cer(mine(v)) <= cer(base(v)) + PROSE_REGRESSION
        for m in ("strokes", "off")
            l = ("tablet", "letter", lang)
            g["letter_$(lang)_$m"] = mine(l; mode = m)[1] <= base(l; mode = m)[1]
        end
    end
    real = ("plucoll", "native", "en")
    g["real"] = cer(mine(real)) <= cer(base(real)) + REAL_REGRESSION
    return g
end

# An arm is eligible when it passes every gate pooled over the three seeds
# and at least one seed passes every gate against its own baseline. The
# eligible arm with the lowest weighted CER wins, ties in table order; then
# the passing seed with the lowest weighted CER, ties 7, 17, 27. If no arm
# is eligible, nothing is chosen and the preview stays.
function choose(rows)
    passed(g) = all(values(g))
    arm_gates = Dict(a => gates(rows, a, SEEDS) for a in ARMS)
    seed_gates = Dict(a => Dict(s => gates(rows, a, [s]) for s in SEEDS) for a in ARMS)
    seeds_ok(a) = filter(s -> passed(seed_gates[a][s]), SEEDS)
    ok = filter(a -> passed(arm_gates[a]) && !isempty(seeds_ok(a)), ARMS)
    scores = Dict(a => score(rows, a, SEEDS) for a in [ARMS; "baseline"])
    seed_scores = Dict(a => Dict(s => score(rows, a, [s]) for s in SEEDS) for a in [ARMS; "baseline"])
    arm = seed = nothing
    if !isempty(ok)
        arm = ok[argmin([(scores[a], i) for (i, a) in enumerate(ARMS) if a in ok])]
        candidates = seeds_ok(arm)
        seed = candidates[argmin([(seed_scores[arm][s], i) for (i, s) in enumerate(candidates)])]
    end
    return (; eligible = ok, arm, seed, scores, seed_scores, arm_gates, seed_gates)
end

if abspath(PROGRAM_FILE) == @__FILE__
    length(ARGS) == 2 || error("m27b_select.jl VALID_OUT OUT.json")
    rows = read_scores(ARGS[1])
    choice = choose(rows)
    digest(path) = bytes2hex(open(SHA.sha256, path))
    inputs = (; prose_sha256 = digest(joinpath(ARGS[1], "prose", "summary.tsv")),
              numeric_sha256 = digest(joinpath(ARGS[1], "numeric.tsv")),
              rule_sha256 = digest(@__FILE__))
    write(ARGS[2], JSON.json((; choice..., inputs)))
    if isnothing(choice.arm)
        println("No arm is eligible")
    else
        println("Frozen $(choice.arm), seed $(choice.seed); eligible $(join(choice.eligible, ", "))")
    end
end
