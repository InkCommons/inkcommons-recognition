# M2.6b decision rule, frozen before any validation or test score was read.
# Reads the validation summary of scripts/m26b-score.sh and writes the choice.
# Usage: julia ml/scripts/m26b_select.jl VALID_SUMMARY.tsv OUT.json
import JSON, SHA

const ARMS = ["baseline", "marks", "special", "both"]  # (a) (b) (c) (d), table order
const SEEDS = ["7", "17", "27"]
const MODE = "strokes"  # the recogniser default; `off` enters only rule 3

# Strict pooled CER weights. Views are (corpus, order, language).
const WEIGHTS = [
    ("plucoll", "native", "en") => 0.40,
    ("tablet", "native", "fr") => 0.075, ("tablet", "native", "en") => 0.075,
    ("tablet", "school", "fr") => 0.075, ("tablet", "school", "en") => 0.075,
    ("tablet", "letter", "fr") => 0.075, ("tablet", "letter", "en") => 0.075,
    ("special", "native", "fr") => 0.075, ("special", "native", "en") => 0.075,
]

function read_summary(path)
    rows = Dict{NTuple{5,String},Tuple{Int,Int,Int,Int}}()
    for line in Iterators.drop(eachline(path), 1)
        f = split(line, '\t')
        rows[(f[1], f[2], f[3], f[4], f[5])] = Tuple(parse.(Int, f[6:9]))
    end
    return rows
end

# Pooled (char edits, chars, word edits, words) over the given seeds.
function pooled(rows, arm, seeds, view, mode)
    (corpus, order, lang) = view
    sum(collect(rows[("$arm/$s", corpus, order, mode, lang)]) for s in seeds)
end

cer(c) = c[1] / c[2]
wer(c) = c[3] / c[4]
score(rows, arm, seeds, f) = sum(w * f(pooled(rows, arm, seeds, v, MODE)) for (v, w) in WEIGHTS)

# 1. Real English CER at most one point above the baseline.
# 2. Native tablet CER at most 0.25 point above the baseline in each language.
# 3. No more after-the-letter character edits than the baseline in either
#    language, with markOrder strokes and off.
function eligible(rows, arm)
    base(v, m = MODE) = pooled(rows, "baseline", SEEDS, v, m)
    mine(v, m = MODE) = pooled(rows, arm, SEEDS, v, m)
    real = ("plucoll", "native", "en")
    cer(mine(real)) <= cer(base(real)) + 0.01 || return false
    for lang in ("fr", "en")
        v = ("tablet", "native", lang)
        cer(mine(v)) <= cer(base(v)) + 0.0025 || return false
        for m in ("strokes", "off")
            l = ("tablet", "letter", lang)
            mine(l, m)[1] <= base(l, m)[1] || return false
        end
    end
    return true
end

# 4. Lowest weighted CER wins, ties by weighted WER, then table order. The
#    baseline is always eligible. Within the arm, the seed with the lowest
#    weighted CER, then WER, then 7, 17, 27.
function choose(rows)
    ok = filter(a -> eligible(rows, a), ARMS)
    key(a) = (score(rows, a, SEEDS, cer), score(rows, a, SEEDS, wer), findfirst(==(a), ARMS))
    arm = ok[argmin(map(key, ok))]
    skey(s) = (score(rows, arm, [s], cer), score(rows, arm, [s], wer), findfirst(==(s), SEEDS))
    seed = SEEDS[argmin(map(skey, SEEDS))]
    scores = Dict(a => score(rows, a, SEEDS, cer) for a in ARMS)
    return (; eligible = ok, arm, seed, scores,
            seed_scores = Dict(s => score(rows, arm, [s], cer) for s in SEEDS))
end

if abspath(PROGRAM_FILE) == @__FILE__
    length(ARGS) == 2 || error("m26b_select.jl VALID_SUMMARY.tsv OUT.json")
    rows = read_summary(ARGS[1])
    choice = choose(rows)
    inputs = (; summary_sha256 = bytes2hex(open(SHA.sha256, ARGS[1])),
              rule_sha256 = bytes2hex(open(SHA.sha256, @__FILE__)))
    write(ARGS[2], JSON.json((; choice..., inputs)))
    println("Frozen $(choice.arm), seed $(choice.seed); eligible $(join(choice.eligible, ", "))")
end
