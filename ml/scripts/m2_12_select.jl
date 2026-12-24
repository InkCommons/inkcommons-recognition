# M2.12 decision rule (eval/thresholds/m2.12-styles.toml, amendment 1),
# frozen before any training. Reads the readings written by
# scripts/m212/run.sh and prints aggregates only (no truth or reading text).
#
#   julia --project=ml ml/scripts/m2_12_select.jl select SCORES OUT.json --runs RUNS
#   julia --project=ml ml/scripts/m2_12_select.jl test SCORES OUT.json --budget BUDGET.json
#
# SCORES layout:
#   dev/writers.tsv                         id, hand of valid-cross (plucoll-m212 valid/en)
#   dev/<label>/<seed>/en/{refs,hyps}.tsv   valid-cross with lm06
#   rep/writers.tsv, rep/<label>/<seed>/en/ valid-rep (plucoll-sessions valid/en), reported only
#   guards/                                 scripts/m29-score.sh valid output, models "<label>/<seed>"
#   school/<label>/<seed>/{fr,en}/{refs,hyps}.tsv   school pool valid split, shipped decoder
# and, written at the single test reading:
#   test-late/{writers,sessions}.tsv, test-late/<label>/en/   test-late (plucoll-m212 test/en)
#   test/writers-{en,nl}.tsv, test/<label>/{en,nl}/           NLUK v1 test, continuity only
#   test-guards/ (models "<label>/test") and test-school/<label>/{fr,en}/
# Labels: "base" is the M2.9 delayed checkpoint of each seed (the start of
# every arm but I-SA, and the reference of every guard); the arms are those
# of amendment 1; at the test, "candidate", "m2.9" (the reference) and
# "m2.11" (the M2.11 candidate, continuity only).
# RUNS is the training output (RUNS/<seed>/<arm>/run.json): the rejection
# rate of the coherence checks per arm is read from it.
include("m2_11_select.jl")

const M212_SEEDS = ["7", "17", "27"]
const M212_DRAWS = 10_000
const M212_SEED = 212
const M212_CONTROL = "C-SA"
# The arms compared with C-SA, in the tie order of amendment 1.
const M212_ORDER = ["P-SA", "R-SA", "PR-SA", "I-SA"]
const M212_ARMS = [M212_CONTROL; M212_ORDER]
const M212_LABELS = ["base"; M212_ARMS]
const MIN_OVER_CONTROL = 1 // 2     # points
const MIN_OVER_BASE = 1 // 1        # points
const M212_TIE = 1 // 2             # points
# [statistics] of amendment 1: Bonferroni for five comparisons, 1 - 0.05 / 5.
const LEVEL = 1 - 0.05 / 5
# [dev] guard_max_points (fractions), against "base", three seeds pooled.
const M212_GUARDS = (six_views = 1 // 200, robust_mean = 1 // 200, tablet = 3 // 1000, numeric = 3 // 1000,
                     special = 1 // 200)
const SCHOOL_MAX = 1 // 200
# Amendment 1 [acceptance] item 4, against M2.9: no tablet view at the test.
const M212_TEST_GUARDS = (six_views = 3 // 1000, robust_mean = 3 // 1000, tablet = nothing, numeric = 3 // 1000,
                          special = 1 // 200)
const IMPROVEMENT = (cer = 3 // 2, writer = 1 // 2, session = 0 // 1)
const M212_RELEASE = (cer = 3 // 1, cer_lo = 1.0, wer = 8 // 1, wer_lo = 2.0)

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

"Pooled paired interval of CER(a) - CER(b) over the seeds; `cluster` per word, repeated for each seed."
function pooled_gain_level(words, a, b, cluster, seeds)
    ea = reduce(vcat, (words[(a, s)].ce for s in seeds))
    eb = reduce(vcat, (words[(b, s)].ce for s in seeds))
    n = reduce(vcat, (words[(a, s)].cn for s in seeds))
    return paired_boot_level(ea, eb, n; cluster = repeat(cluster, length(seeds)))
end

# ---------------------------------------------------------------- readings --

"Ids and per-word errors of SCORES/<sub> for `labels` and `seeds`."
function readings(scores, sub, labels, seeds = M212_SEEDS)
    ids, _ = writers(joinpath(scores, sub, "writers.tsv"))
    words = Dict((l, s) => word_errors(joinpath(scores, sub, l, s, "en"), ids) for l in labels, s in seeds)
    return ids, words
end

"""
Resampling unit of each word: its writer and spelling, so the sessions of the
same word by the same writer move together (amendment 1).
"""
function word_clusters(writers_tsv, refs_tsv, ids)
    _, hand = writers(writers_tsv)
    refs = read_tsv(refs_tsv)
    return [hand[i] * "\t" * refs[i] for i in ids]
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

"Arm `x` against `k`: mean gain over seeds, per seed, interval."
function against(words, cluster, x, k; seeds = M212_SEEDS)
    per_seed = Dict(s => cer_points(words, k, s) - cer_points(words, x, s) for s in seeds)
    gain = sum(values(per_seed)) // length(seeds)
    boot = pooled_gain_level(words, k, x, cluster, seeds)
    return (; gain, per_seed, interval = (boot.lo, boot.hi), level = boot.level)
end

clear(vs, min) = vs.gain >= min && all(>(0), values(vs.per_seed)) && vs.interval[1] > 0

"Every guard of `x` against base, the school pool included."
function base_guards(rows, school, x; seeds = M212_SEEDS)
    g = guards(rows, x, "base", seeds, M212_GUARDS)
    g["school"] = school[x] <= school["base"] + SCHOOL_MAX
    return g
end

"Amendment 1 [selection] conditions 1 to 5 for arm `x`."
function qualify(words, rows, cluster, school, x; seeds = M212_SEEDS)
    vs = against(words, cluster, x, M212_CONTROL; seeds)
    vb = against(words, cluster, x, "base"; seeds)
    g = base_guards(rows, school, x; seeds)
    checks = Dict("1_gain" => vs.gain >= MIN_OVER_CONTROL, "2_every_seed" => all(>(0), values(vs.per_seed)),
                  "3_interval" => vs.interval[1] > 0, "4_beats_base" => clear(vb, MIN_OVER_BASE),
                  "5_guards" => all(values(g)))
    return (; arm = x, control = M212_CONTROL, vs..., against_base = vb, guards = g, checks,
            qualifies = all(values(checks)))
end

"The fallback: C-SA meets conditions 4 and 5."
function fallback(words, rows, cluster, school; seeds = M212_SEEDS)
    vb = against(words, cluster, M212_CONTROL, "base"; seeds)
    g = base_guards(rows, school, M212_CONTROL; seeds)
    checks = Dict("4_beats_base" => clear(vb, MIN_OVER_BASE), "5_guards" => all(values(g)))
    return (; arm = M212_CONTROL, against_base = vb, guards = g, checks, qualifies = all(values(checks)))
end

"Lowest mean CER among qualifying arms; ties within M212_TIE to the first in M212_ORDER."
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
        regenerated = 0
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

function select_arms(scores, runs)
    ids, words = readings(scores, "dev", M212_LABELS)
    cluster = word_clusters(joinpath(scores, "dev", "writers.tsv"),
                            joinpath(scores, "dev", "base", first(M212_SEEDS), "en", "refs.tsv"), ids)
    rows = read_scores(joinpath(scores, "guards"))
    school = Dict(l => school_cer(joinpath(scores, "school"), l, M212_SEEDS) for l in M212_LABELS)
    result = select_arms(words, rows, cluster, school)
    rep = isdir(joinpath(scores, "rep")) ? cers(readings(scores, "rep", M212_LABELS)[2], M212_LABELS; seeds = M212_SEEDS) :
          nothing
    return (; result..., valid_rep_cer = rep, rejection = rejection(runs, M212_ARMS))
end

"The amendment 1 [selection] decision on dev readings, guard rows and school-hand CERs (fractions)."
function select_arms(words, rows, cluster, school)
    labels = M212_LABELS
    results = [qualify(words, rows, cluster, school, x) for x in M212_ORDER]
    fb = fallback(words, rows, cluster, school)
    w = m212_winner(words, results)
    isnothing(w) && fb.qualifies && (w = M212_CONTROL)
    return (; phase = "select", winner = something(w, "none"),
            candidate_seed = isnothing(w) ? "none" : best_seed(words, w; seeds = M212_SEEDS),
            arms = results, fallback = fb, dev_cer = cers(words, labels; seeds = M212_SEEDS),
            school_cer = Dict(l => Float64(100 * school[l]) for l in labels),
            session1_cer = Dict(l => session1(rows, l, M212_SEEDS) for l in labels),
            note = isnothing(w) ? "no arm qualifies and C-SA does not beat base: no candidate, the test is not read" :
                   w == M212_CONTROL ? "no arm beats C-SA: the fallback C-SA is the candidate" : "")
end

# -------------------------------------------------------------------- test --

"Test-late: the candidate against M2.9 (amendment 1 [acceptance])."
function test_late(dir; ref = "m2.9", cand = "candidate")
    ids, hand = writers(joinpath(dir, "writers.tsv"))
    _, session = writers(joinpath(dir, "sessions.tsv"))
    r = word_errors(joinpath(dir, ref, "en"), ids)
    c = word_errors(joinpath(dir, cand, "en"), ids)
    cluster = word_clusters(joinpath(dir, "writers.tsv"), joinpath(dir, ref, "en", "refs.tsv"), ids)
    boot(a, b, n) = paired_boot(a, b, n; cluster, draws = M212_DRAWS, rng = Xoshiro(M212_SEED))
    gain(k) = points(r.ce[k], r.cn[k]) - points(c.ce[k], c.cn[k])
    all_words = trues(length(ids))
    cb, wb = boot(r.ce, c.ce, r.cn), boot(r.we, c.we, r.wn)
    writer_delta = Dict(h => Float64(-gain([hand[i] == h for i in ids])) for h in sort(unique(values(hand))))
    session_gain = Dict(s => Float64(gain([session[i] == s for i in ids])) for s in sort(unique(values(session))))
    return (; words = length(ids), cer_gain = gain(all_words), cer_interval = (cb.lo, cb.hi),
            wer_gain = points(r.we, r.wn) - points(c.we, c.wn), wer_interval = (wb.lo, wb.hi),
            writer_delta, session_gain)
end

"CER (points) of every label read on `dir` (continuity, no decision)."
function continuity(dir, langs)
    isdir(dir) || return nothing
    out = Dict{String,Any}()
    for l in readdir(dir)
        isdir(joinpath(dir, l)) || continue
        out[l] = Dict(lang => begin
                          suffix = langs == ("en",) ? "" : "-$lang"
                          ids, _ = writers(joinpath(dir, "writers$suffix.tsv"))
                          w = word_errors(joinpath(dir, l, lang), ids)
                          Float64(points(w.ce, w.cn))
                      end for lang in langs if isdir(joinpath(dir, l, lang)))
    end
    return out
end

function m212_test(scores, budget)
    bud = read_budget(budget)
    t = test_late(joinpath(scores, "test-late"))
    rows = read_scores(joinpath(scores, "test-guards"))
    g = guards(rows, "candidate", "m2.9", ["test"], M212_TEST_GUARDS)
    sr = joinpath(scores, "test-school")
    g["school"] = school_cer(sr, "candidate", [""]) <= school_cer(sr, "m2.9", [""]) + SCHOOL_MAX
    improvement = Dict("1_cer" => t.cer_gain >= IMPROVEMENT.cer && t.cer_interval[1] > 0,
                       "2_writers" => all(<=(IMPROVEMENT.writer), values(t.writer_delta)),
                       "3_sessions" => all(>(IMPROVEMENT.session), values(t.session_gain)),
                       "4_guards" => all(values(g)),
                       "5_budget" => bud["ok"])
    release = Dict("cer" => t.cer_gain >= M212_RELEASE.cer && t.cer_interval[1] >= M212_RELEASE.cer_lo,
                   "wer" => t.wer_gain >= M212_RELEASE.wer && t.wer_interval[1] >= M212_RELEASE.wer_lo)
    improved = all(values(improvement))
    grade = improved && all(values(release)) ? "release" : improved ? "improvement" : "none"
    return (; phase = "test", grade, reference = "m2.9", improvement, release, against_m29 = t, guards = g,
            test_late_cer = continuity(joinpath(scores, "test-late"), ("en",)),
            nluk_v1_cer = continuity(joinpath(scores, "test"), ("en", "nl")))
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
    issubset(keys(opts), ("--budget", "--runs")) || error("unknown option")
    result = mode == "select" ? select_arms(scores, opts["--runs"]) :
             mode == "test" ? m212_test(scores, opts["--budget"]) :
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
