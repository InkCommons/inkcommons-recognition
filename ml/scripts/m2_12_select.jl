# M2.12 decision rule (eval/thresholds/m2.12-styles.toml), frozen before any
# training. Reads the readings written by scripts/m212/run.sh and prints
# aggregates only (no truth or reading text).
#
#   julia --project=ml ml/scripts/m2_12_select.jl select SCORES OUT.json --runs RUNS
#   julia --project=ml ml/scripts/m2_12_select.jl test SCORES OUT.json --budget BUDGET.json [--reference m2.11|m2.9]
#
# SCORES layout:
#   dev/writers.tsv                         id, hand of the PluColl sessions valid words
#   dev/<label>/<seed>/en/{refs,hyps}.tsv   valid-rep with the [decoder] decoding
#   guards/                                 scripts/m29-score.sh valid output, models "<label>/<seed>"
#   school/<label>/<seed>/{fr,en}/{refs,hyps}.tsv   school pool valid split, shipped decoder
#   test/writers-{en,nl}.tsv, test/<label>/{en,nl}/{refs,hyps}.tsv,
#   test-guards/ (models "<label>/test") and test-school/<label>/{fr,en}/,
#   written at the single test reading.
# Labels: "base" is the [start] checkpoint of each seed (the reference of
# every synthetic guard); the arms are those of [arms]; at the test,
# "candidate", "m2.11" (the M2.11 candidate, its own decoding) and "m2.9".
# RUNS is the training output (RUNS/<seed>/<arm>/run.json): the rejection
# rate of the coherence checks per arm is read from it.
include("m2_11_select.jl")

const M212_SEEDS = ["7", "17", "27"]
const M212_DRAWS = 10_000
const M212_SEED = 212
const PLAIN = ["C", "P", "R", "PR"]
const LEVER = ["C-SA", "P-SA", "R-SA", "PR-SA"]
# Fewer changes first on ties within M212_TIE ([selection]).
const M212_ORDER = ["P", "R", "PR", "P-SA", "R-SA", "PR-SA"]
const M212_MIN_GAIN = 1 // 1        # points
const M212_TIE = 1 // 2             # points
# [statistics]: Bonferroni for six comparisons, 1 - 0.05 / 6.
const LEVEL = 1 - 0.05 / 6
# [dev] guard_max_points (fractions), against "base", three seeds pooled.
const M212_GUARDS = (six_views = 1 // 200, robust_mean = 1 // 200, tablet = 3 // 1000, numeric = 3 // 1000,
                     special = 1 // 200)
const SCHOOL_MAX = 1 // 200
# [acceptance] item 4, against the reference: no tablet view at the test.
const M212_TEST_GUARDS = (six_views = 1 // 200, robust_mean = 1 // 200, tablet = nothing, numeric = 3 // 1000,
                          special = 1 // 200)
const IMPROVEMENT = (cer = 1 // 1, writer = 1 // 2, dutch = 1 // 2)

family_control(arm) = arm in PLAIN ? "C" : "C-SA"

"Paired resampling as noise.jl's paired_boot, at the [statistics] level."
function paired_boot_level(ea, eb, chars; cluster, level = LEVEL, draws = M212_DRAWS,
                           rng = Xoshiro(M212_SEED))
    g = clusters(cluster)
    a, b, n = csum(ea, g), csum(eb, g), csum(chars, g)
    k = length(g)
    stats = Vector{Float64}(undef, draws)
    for d in 1:draws
        sa = sb = sn = 0
        for _ in 1:k
            i = rand(rng, 1:k)
            sa += a[i]; sb += b[i]; sn += n[i]
        end
        stats[d] = rate(sa, sn) - rate(sb, sn)
    end
    s = sort(stats)
    tail = (1 - level) / 2
    return (; lo = quantile_sorted(s, tail), hi = quantile_sorted(s, 1 - tail), level)
end

"Pooled paired interval of CER(a) - CER(b) over the seeds (all seeds of a word together)."
function pooled_gain_level(words, a, b, ids, seeds)
    ea = reduce(vcat, (words[(a, s)].ce for s in seeds))
    eb = reduce(vcat, (words[(b, s)].ce for s in seeds))
    n = reduce(vcat, (words[(a, s)].cn for s in seeds))
    return paired_boot_level(ea, eb, n; cluster = repeat(ids, length(seeds)))
end

# ------------------------------------------------------------ school guard --

"Character edits and length of one reading of the school pool, French and English."
function school_errors(dir)
    ce = cn = 0
    for lang in ("fr", "en")
        refs = read_tsv(joinpath(dir, lang, "refs.tsv"))
        w = word_errors(joinpath(dir, lang), sort(collect(keys(refs))))
        ce += sum(w.ce); cn += sum(w.cn)
    end
    return ce, cn
end

"School-hand CER (fraction) of `label`, pooled over `seeds`."
function school_cer(root, label, seeds)
    e = [school_errors(joinpath(root, label, s)) for s in seeds]
    return sum(first.(e)) // sum(last.(e))
end

# ------------------------------------------------------------- comparison --

cer_points(words, l, s) = points(words[(l, s)].ce, words[(l, s)].cn)
mean_cer_points(words, l; seeds = M212_SEEDS) = sum(cer_points(words, l, s) for s in seeds) // length(seeds)

"Arm `x` against control `k`: gain, every seed, interval."
function against(words, ids, x, k; seeds = M212_SEEDS)
    per_seed = Dict(s => cer_points(words, k, s) - cer_points(words, x, s) for s in seeds)
    gain = sum(values(per_seed)) // length(seeds)
    boot = pooled_gain_level(words, k, x, ids, seeds)
    return (; gain, per_seed, interval = (boot.lo, boot.hi), level = boot.level)
end

"[selection] conditions 1 to 5 for arm `x`."
function qualify(words, rows, ids, school, x; seeds = M212_SEEDS)
    k = family_control(x)
    vs = against(words, ids, x, k; seeds)
    g = guards(rows, x, "base", seeds, M212_GUARDS)
    g["school"] = school[x] <= school["base"] + SCHOOL_MAX
    checks = Dict("1_gain" => vs.gain >= M212_MIN_GAIN, "2_every_seed" => all(>(0), values(vs.per_seed)),
                  "3_interval" => vs.interval[1] > 0, "4_guards" => all(values(g)))
    plain_c = nothing
    if k == "C-SA"
        plain_c = against(words, ids, x, "C"; seeds)
        checks["5_beats_C"] = plain_c.gain >= M212_MIN_GAIN && plain_c.interval[1] > 0
    end
    return (; arm = x, control = k, vs..., guards = g, against_C = plain_c, checks,
            qualifies = all(values(checks)))
end

"[selection]: lowest mean CER among qualifying arms; ties within M212_TIE to the first in M212_ORDER."
function m212_winner(words, results)
    ok = [r.arm for r in results if r.qualifies]
    isempty(ok) && return nothing
    cer = Dict(a => mean_cer_points(words, a) for a in ok)
    best = minimum(values(cer))
    return first(a for a in M212_ORDER if a in ok && cer[a] - best < M212_TIE)
end

"Coherence rejection rate per arm: extra samples drawn again over extra samples, all seeds and epochs."
function rejection(runs, arms; seeds = M212_SEEDS)
    out = Dict{String,Any}()
    for a in arms
        regenerated = total = 0
        sources = Dict{String,Int}()
        for s in seeds
            for h in JSON.parsefile(joinpath(runs, s, a, "run.json"))["history"]
                src = h["extra_sources"]
                regenerated += src["regenerated"]
                for p in ("control", "population", "random")
                    sources[p] = get(sources, p, 0) + src[p]
                end
            end
        end
        total = sum(values(sources))
        out[a] = (; regenerated, extra_samples = total, rate = regenerated / total, sources)
    end
    return out
end

const M212_LABELS = ["base"; PLAIN; LEVER]

function select_arms(scores, runs)
    ids, words = dev_readings(scores, M212_LABELS, M212_SEEDS)
    rows = read_scores(joinpath(scores, "guards"))
    school = Dict(l => school_cer(joinpath(scores, "school"), l, M212_SEEDS) for l in M212_LABELS)
    return (; select_arms(words, rows, ids, school)..., rejection = rejection(runs, [PLAIN; LEVER]))
end

"The [selection] decision on dev readings, guard rows and school-hand CERs (fractions)."
function select_arms(words, rows, ids, school)
    labels = M212_LABELS
    results = [qualify(words, rows, ids, school, x) for x in M212_ORDER]
    w = m212_winner(words, results)
    return (; phase = "select", winner = something(w, "none"),
            candidate_seed = isnothing(w) ? "none" : best_seed(words, w; seeds = M212_SEEDS),
            arms = results, dev_cer = cers(words, labels; seeds = M212_SEEDS),
            school_cer = Dict(l => Float64(100 * school[l]) for l in labels),
            session1_cer = Dict(l => session1(rows, l, M212_SEEDS) for l in labels),
            note = isnothing(w) ? "no arm qualifies: no candidate, the test is not read" : "")
end

# -------------------------------------------------------------------- test --

function m212_test(scores, budget, reference)
    reference in ("m2.11", "m2.9") || error("--reference is m2.11 or m2.9")
    bud = read_budget(budget)
    read_lang(lang, l) = begin
        ids, hand = writers(joinpath(scores, "test", "writers-$lang.tsv"))
        (; ids, hand, w = word_errors(joinpath(scores, "test", l, lang), ids))
    end
    boot(a, b, n) = paired_boot(a, b, n; draws = M212_DRAWS, rng = Xoshiro(M212_SEED))
    cand = Dict(lang => read_lang(lang, "candidate") for lang in ("en", "nl"))
    function versus(ref)
        r = Dict(lang => read_lang(lang, ref) for lang in ("en", "nl"))
        en, c = r["en"], cand["en"]
        cer_gain = points(en.w.ce, en.w.cn) - points(c.w.ce, c.w.cn)
        wer_gain = points(en.w.we, en.w.wn) - points(c.w.we, c.w.wn)
        cb, wb = boot(en.w.ce, c.w.ce, en.w.cn), boot(en.w.we, c.w.we, en.w.wn)
        writer_delta = Dict{String,Float64}()
        for h in sort(unique(values(en.hand)))
            k = [en.hand[i] == h for i in en.ids]
            writer_delta[h] = Float64(points(c.w.ce[k], c.w.cn[k]) - points(en.w.ce[k], en.w.cn[k]))
        end
        dutch_gain = points(r["nl"].w.ce, r["nl"].w.cn) - points(cand["nl"].w.ce, cand["nl"].w.cn)
        return (; cer_gain, cer_interval = (cb.lo, cb.hi), wer_gain, wer_interval = (wb.lo, wb.hi),
                writer_delta, dutch_gain)
    end
    ref = versus(reference)
    m29 = versus("m2.9")
    rows = read_scores(joinpath(scores, "test-guards"))
    g = guards(rows, "candidate", reference, ["test"], M212_TEST_GUARDS)
    sr = joinpath(scores, "test-school")
    g["school"] = school_cer(sr, "candidate", [""]) <= school_cer(sr, reference, [""]) + SCHOOL_MAX
    improvement = Dict("1_cer" => ref.cer_gain >= IMPROVEMENT.cer && ref.cer_interval[1] > 0,
                       "2_writers" => all(<=(IMPROVEMENT.writer), values(ref.writer_delta)),
                       "3_dutch" => ref.dutch_gain >= IMPROVEMENT.dutch,
                       "4_guards" => all(values(g)),
                       "5_budget" => bud["ok"])
    release = Dict("cer" => m29.cer_gain >= RELEASE.cer && m29.cer_interval[1] >= RELEASE.cer_lo,
                   "wer" => m29.wer_gain >= RELEASE.wer && m29.wer_interval[1] >= RELEASE.wer_lo,
                   "writers" => all(<=(RELEASE.writer), values(m29.writer_delta)),
                   "dutch" => m29.dutch_gain >= RELEASE.dutch)
    improved = all(values(improvement))
    grade = improved && all(values(release)) ? "release" : improved ? "improvement" : "none"
    reported = Dict(l => Dict(lang => (w = read_lang(lang, l).w; Float64(points(w.ce, w.cn))) for lang in ("en", "nl"))
                    for l in readdir(joinpath(scores, "test")) if isdir(joinpath(scores, "test", l)))
    return (; phase = "test", grade, reference, improvement, release, against_reference = ref,
            against_m29 = m29, guards = g, cer = reported)
end

# -------------------------------------------------------------------- main --

to_json(x) = x isa Rational ? Float64(x) : x isa NamedTuple ? map(to_json, x) : x isa Tuple ? map(to_json, x) :
             x isa AbstractVector ? map(to_json, x) : x isa AbstractDict ? Dict(k => to_json(v) for (k, v) in x) :
             x === nothing ? nothing : x

function m2_12_select(args)
    length(args) >= 3 || error("usage: see the header of ml/scripts/m2_12_select.jl")
    mode, scores, out = args[1:3]
    isodd(length(args) - 3) && error("options take one value each")
    opts = Dict(args[i] => args[i+1] for i in 4:2:length(args)-1)
    issubset(keys(opts), ("--budget", "--runs", "--reference")) || error("unknown option")
    result = mode == "select" ? select_arms(scores, opts["--runs"]) :
             mode == "test" ? m212_test(scores, opts["--budget"], get(opts, "--reference", "m2.11")) :
             error("unknown mode $mode")
    files = [joinpath(r, f) for (r, _, fs) in walkdir(scores) for f in fs]
    inputs = Dict(relpath(f, scores) => bytes2hex(open(sha256, f)) for f in sort(files))
    for (k, v) in opts
        k == "--budget" && (inputs["budget"] = bytes2hex(open(sha256, v)))
    end
    manifest = (; script = "ml/scripts/m2_12_select.jl", script_sha256 = bytes2hex(open(sha256, @__FILE__)),
                rule = "eval/thresholds/m2.12-styles.toml",
                rule_sha256 = bytes2hex(open(sha256, joinpath(@__DIR__, "..", "..", "eval", "thresholds",
                                                               "m2.12-styles.toml"))),
                mode, draws = M212_DRAWS, seed = M212_SEED, level = LEVEL, julia = string(VERSION), inputs)
    write(out, JSON.json(to_json((; result..., manifest))))
    println("M2.12 $mode: ", hasproperty(result, :grade) ? result.grade : result.winner)
    return result
end

if abspath(PROGRAM_FILE) == @__FILE__
    m2_12_select(ARGS)
end
