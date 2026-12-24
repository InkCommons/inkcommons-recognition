# M2.11 decision rule (eval/thresholds/m2.11-plucoll.toml), frozen before any
# training. Reads the readings written by scripts/m211/score.sh and prints
# aggregates only (no truth or reading text).
#
#   julia --project=ml ml/scripts/m2_11_select.jl phase1 SCORES OUT.json
#   julia --project=ml ml/scripts/m2_11_select.jl phase2 SCORES OUT.json --budget BUDGET.json
#   julia --project=ml ml/scripts/m2_11_select.jl decoding SCORES OUT.json --eligible plain,lm06
#   julia --project=ml ml/scripts/m2_11_select.jl test SCORES OUT.json --budget BUDGET.json
#
# SCORES layout (scripts/m211/score.sh):
#   dev/writers.tsv                   id, hand of the PluColl sessions valid words
#   dev/<label>/<seed>/en/{refs,hyps}.tsv   shipped decoder on that split
#   guards/                           scripts/m29-score.sh valid output, models
#                                     named "<label>/<seed>"
#   decoding/<arm>/en/{refs,hyps}.tsv the chosen model and seed, one dir per
#                                     decoding arm of [decoding]
#   test/writers-{en,nl}.tsv, test/<label>/{en,nl}/{refs,hyps}.tsv and
#   test-guards/ (models "<label>/test"), written at the single test reading.
# Labels: "base" is the M2.9 delayed checkpoint of each seed (the start of
# phase 1, the reference of every synthetic guard); phase 1 arms are C, S,
# A and SA, phase 2 arms W64 and W128; at the test, "m2.9" and "candidate".
include("m29_select.jl")
include("noise.jl")

const M211_SEEDS = ["7", "17", "27"]
const M211_DRAWS = 10_000
const M211_SEED = 211
const PHASE1 = ["C", "S", "A", "SA"]
# Fewer changes first on ties within TIE (arm P was dropped: no tooling).
const PREFERENCE = ["A", "S", "SA"]
const MIN_GAIN = 1 // 1          # points, [selection1] and [selection2]
const TIE = 1 // 2               # points, [selection1]
const DECODING = ["plain", "lm06", "tta", "tta_lm06"]   # cheapest first
const DECODING_TIE = 3 // 10
# [dev] guard_max_points, against "base", three seeds pooled.
const GUARDS = (six_views = 1 // 200, robust_mean = 1 // 200, tablet = 3 // 1000, numeric = 3 // 1000,
                special = 1 // 200)
# [acceptance], test views: 0.3 point for the means and numeric, 0.5 for special words.
const TEST_GUARDS = (six_views = 3 // 1000, robust_mean = 3 // 1000, tablet = nothing, numeric = 3 // 1000,
                     special = 1 // 200)
const RELEASE = (cer = 3 // 1, cer_lo = 1.0, wer = 8 // 1, wer_lo = 2.0, writer = 1 // 2, dutch = 3 // 2)

# ---------------------------------------------------------------- readings --

read_tsv(path) = Dict(let f = split(l, '\t'; limit = 2); f[1] => f[2] end for l in eachline(path))

# Per-word strict character and word edits of one reading directory, in `ids` order.
function word_errors(dir, ids)
    refs, hyps = read_tsv(joinpath(dir, "refs.tsv")), read_tsv(joinpath(dir, "hyps.tsv"))
    Set(keys(refs)) == Set(ids) == Set(keys(hyps)) || error("$dir does not read the expected words")
    ce, cn, we, wn = Int[], Int[], Int[], Int[]
    for id in ids
        r, h = strict(refs[id]), strict(hyps[id])
        push!(ce, levenshtein(r, h)); push!(cn, length(r))
        push!(we, levenshtein(split(r), split(h))); push!(wn, length(split(r)))
    end
    return (; ce, cn, we, wn)
end

function writers(path)
    rows = [split(l, '\t') for l in eachline(path)]
    ids = String.(first.(rows))
    allunique(ids) || error("duplicate id in $path")
    return ids, Dict(String(r[1]) => String(r[2]) for r in rows)
end

points(e, n) = 100 * sum(e) // sum(n)

"Dev CER (points, exact) per label and seed, and the per-word errors."
function dev_readings(scores, labels, seeds = M211_SEEDS)
    ids, _ = writers(joinpath(scores, "dev", "writers.tsv"))
    words = Dict((l, s) => word_errors(joinpath(scores, "dev", l, s, "en"), ids) for l in labels, s in seeds)
    return ids, words
end

"Pooled paired interval of CER(a) - CER(b) over the seeds, resampling words (all seeds of a word together)."
function pooled_gain(words, a, b, ids, seeds)
    ea = reduce(vcat, (words[(a, s)].ce for s in seeds))
    eb = reduce(vcat, (words[(b, s)].ce for s in seeds))
    n = reduce(vcat, (words[(a, s)].cn for s in seeds))
    cluster = repeat(ids, length(seeds))
    return paired_boot(ea, eb, n; cluster, draws = M211_DRAWS, rng = Xoshiro(M211_SEED))
end

# ------------------------------------------------------------------ guards --

"Every synthetic guard of `label` against `ref` on `seeds` (m29-score.sh rows), exact rationals."
function guards(rows, label, ref, seeds, limits)
    g = Dict{String,Bool}()
    mine(v) = rate(pooled(rows, label, seeds, v))
    theirs(v) = rate(pooled(rows, ref, seeds, v))
    g["six_views"] = mean_cer(rows, label, seeds, NEW_VIEWS) <= mean_cer(rows, ref, seeds, NEW_VIEWS) + limits.six_views
    g["robust_mean"] = m28_mean(rows, label, seeds) <= m28_mean(rows, ref, seeds) + limits.robust_mean
    for lang in ("fr", "en")
        isnothing(limits.tablet) ||
            (g["tablet_$lang"] = mine(("tablet", "native", lang)) <= theirs(("tablet", "native", lang)) + limits.tablet)
        g["special_$lang"] = mine(("special", "native", lang)) <= theirs(("special", "native", lang)) + limits.special
    end
    g["numeric"] = mine(("numeric",)) <= theirs(("numeric",)) + limits.numeric
    return g
end

"PluColl valid session 1 (m28-score.sh rows), reported only."
session1(rows, label, seeds) = Float64(100 * rate(pooled(rows, label, seeds, ("plucoll", "native", "en"))))

# ---------------------------------------------------------- arm comparison --

"Arm `x` against control `c` on the dev: [selection1] conditions 1 to 4."
function compare(words, rows, ids, x, c; seeds = M211_SEEDS)
    cer(l, s) = points(words[(l, s)].ce, words[(l, s)].cn)
    per_seed = Dict(s => cer(c, s) - cer(x, s) for s in seeds)
    gain = sum(values(per_seed)) // length(seeds)
    boot = pooled_gain(words, c, x, ids, seeds)
    g = guards(rows, x, "base", seeds, GUARDS)
    checks = Dict("gain" => gain >= MIN_GAIN, "every_seed" => all(>(0), values(per_seed)),
                  "interval" => boot.lo > 0, "guards" => all(values(g)))
    return (; arm = x, control = c, gain, per_seed, interval = (boot.lo, boot.hi), guards = g, checks,
            qualifies = all(values(checks)))
end

"[selection1]: the first arm in PREFERENCE within TIE of the best qualifying gain, else C."
function winner(results)
    ok = filter(r -> r.qualifies, results)
    isempty(ok) && return "C"
    best = maximum(r.gain for r in ok)
    gains = Dict(r.arm => r.gain for r in ok)
    return first(a for a in PREFERENCE if haskey(gains, a) && best - gains[a] < TIE)
end

"The seed with the lowest dev CER of `label` (ties: 7, 17, 27)."
best_seed(words, label; seeds = M211_SEEDS) =
    seeds[argmin([(points(words[(label, s)].ce, words[(label, s)].cn), i) for (i, s) in enumerate(seeds)])]

cers(words, labels; seeds = M211_SEEDS) =
    Dict(l => Dict(s => Float64(points(words[(l, s)].ce, words[(l, s)].cn)) for s in seeds) for l in labels)

function phase1(scores)
    ids, words = dev_readings(scores, ["base"; PHASE1])
    return phase1(words, read_scores(joinpath(scores, "guards")), ids)
end

function phase1(words, rows, ids)
    results = [compare(words, rows, ids, x, "C") for x in PHASE1[2:end]]
    w1 = winner(results)
    return (; phase = 1, winner = w1, best_seed = best_seed(words, w1), arms = results,
            dev_cer = cers(words, ["base"; PHASE1]),
            session1_cer = Dict(l => session1(rows, l, M211_SEEDS) for l in ["base"; PHASE1]))
end

function read_budget(path)
    b = JSON.parsefile(path)
    b["valid"] || error("$path: the baseline missed the live budget, so the measurement is void; repeat it on an idle machine")
    return b
end

function phase2(scores, budget)
    ids, words = dev_readings(scores, ["base", "W64", "W128"])
    return phase2(words, read_scores(joinpath(scores, "guards")), ids, read_budget(budget))
end

function phase2(words, rows, ids, b)
    r = compare(words, rows, ids, "W128", "W64")
    chosen = r.qualifies && b["ok"] ? "W128" : "W64"
    return (; phase = 2, winner = chosen, best_seed = best_seed(words, chosen), arms = [r], budget_ok = b["ok"],
            dev_cer = cers(words, ["base", "W64", "W128"]),
            session1_cer = Dict(l => session1(rows, l, M211_SEEDS) for l in ("base", "W64", "W128")))
end

"[decoding]: the cheapest eligible arm within DECODING_TIE of the lowest dev CER."
function decoding(scores, eligible)
    issubset(eligible, DECODING) && "plain" in eligible || error("eligible decodings: plain and any of $(join(DECODING, ", "))")
    ids, _ = writers(joinpath(scores, "dev", "writers.tsv"))
    cer = Dict(a => (w = word_errors(joinpath(scores, "decoding", a, "en"), ids); points(w.ce, w.cn)) for a in eligible)
    low = minimum(values(cer))
    chosen = first(a for a in DECODING if a in eligible && cer[a] - low < DECODING_TIE)
    return (; phase = 3, winner = chosen, eligible, dev_cer = Dict(a => Float64(v) for (a, v) in cer))
end

# -------------------------------------------------------------------- test --

function test_reading(scores, budget)
    bud = read_budget(budget)
    out = Dict{String,Any}()
    read_lang(lang) = begin
        ids, hand = writers(joinpath(scores, "test", "writers-$lang.tsv"))
        m, c = (word_errors(joinpath(scores, "test", l, lang), ids) for l in ("m2.9", "candidate"))
        (; ids, hand, m, c)
    end
    en, nl = read_lang("en"), read_lang("nl")
    boot(a, b, n) = paired_boot(a, b, n; draws = M211_DRAWS, rng = Xoshiro(M211_SEED))
    cer_gain = points(en.m.ce, en.m.cn) - points(en.c.ce, en.c.cn)
    wer_gain = points(en.m.we, en.m.wn) - points(en.c.we, en.c.wn)
    cer_boot, wer_boot = boot(en.m.ce, en.c.ce, en.m.cn), boot(en.m.we, en.c.we, en.m.wn)
    writer_delta = Dict{String,Float64}()
    for h in sort(unique(values(en.hand)))
        k = [en.hand[i] == h for i in en.ids]
        writer_delta[h] = Float64(points(en.c.ce[k], en.c.cn[k]) - points(en.m.ce[k], en.m.cn[k]))
    end
    dutch_gain = points(nl.m.ce, nl.m.cn) - points(nl.c.ce, nl.c.cn)
    rows = read_scores(joinpath(scores, "test-guards"))
    g = guards(rows, "candidate", "m2.9", ["test"], TEST_GUARDS)
    c = Dict("1_cer" => cer_gain >= RELEASE.cer && cer_boot.lo >= RELEASE.cer_lo,
             "2_wer" => wer_gain >= RELEASE.wer && wer_boot.lo >= RELEASE.wer_lo,
             "3_writers" => all(<=(RELEASE.writer), values(writer_delta)),
             "4_dutch" => dutch_gain >= RELEASE.dutch,
             "5_guards" => all(values(g)),
             "6_budget" => bud["ok"])
    rest = all(c[k] for k in ("3_writers", "4_dutch", "5_guards", "6_budget"))
    grade = rest && c["1_cer"] && c["2_wer"] ? "release" : rest && cer_boot.lo > 0 ? "improvement" : "none"
    reported = Dict(l => Dict(lang => (w = word_errors(joinpath(scores, "test", l, lang), ids); Float64(points(w.ce, w.cn)))
                              for (lang, ids) in (("en", en.ids), ("nl", nl.ids)))
                    for l in readdir(joinpath(scores, "test")) if isdir(joinpath(scores, "test", l)))
    return (; phase = "test", grade, conditions = c, cer_gain = Float64(cer_gain), cer_interval = (cer_boot.lo, cer_boot.hi),
            wer_gain = Float64(wer_gain), wer_interval = (wer_boot.lo, wer_boot.hi), writer_delta,
            dutch_gain = Float64(dutch_gain), guards = g, cer = reported)
end

# -------------------------------------------------------------------- main --

function m2_11_select(args)
    length(args) >= 3 || error("usage: see the header of ml/scripts/m2_11_select.jl")
    mode, scores, out = args[1:3]
    isodd(length(args) - 3) && error("options take one value each")
    opts = Dict(args[i] => args[i+1] for i in 4:2:length(args)-1)
    issubset(keys(opts), ("--budget", "--eligible")) || error("unknown option")
    result = mode == "phase1" ? phase1(scores) :
             mode == "phase2" ? phase2(scores, opts["--budget"]) :
             mode == "decoding" ? decoding(scores, String.(split(get(opts, "--eligible", "plain,lm06"), ','))) :
             mode == "test" ? test_reading(scores, opts["--budget"]) : error("unknown mode $mode")
    files = [joinpath(r, f) for (r, _, fs) in walkdir(scores) for f in fs]
    inputs = Dict(relpath(f, scores) => bytes2hex(open(sha256, f)) for f in sort(files))
    haskey(opts, "--budget") && (inputs["budget"] = bytes2hex(open(sha256, opts["--budget"])))
    manifest = (; script = "ml/scripts/m2_11_select.jl", script_sha256 = bytes2hex(open(sha256, @__FILE__)),
                rule = "eval/thresholds/m2.11-plucoll.toml", mode, draws = M211_DRAWS, seed = M211_SEED,
                julia = string(VERSION), inputs)
    # Exact rationals decide; the file holds them as floats (points).
plain(x) = x isa Rational ? Float64(x) : x isa NamedTuple ? map(plain, x) : x isa Tuple ? map(plain, x) :
           x isa AbstractVector ? map(plain, x) : x isa AbstractDict ? Dict(k => plain(v) for (k, v) in x) : x
write(out, JSON.json(plain((; result..., manifest))))
    println("M2.11 $mode: ", hasproperty(result, :grade) ? result.grade : result.winner)
    return result
end

if abspath(PROGRAM_FILE) == @__FILE__
    m2_11_select(ARGS)
end
