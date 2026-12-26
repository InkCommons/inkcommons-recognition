# M2.13 decision rule (eval/thresholds/m2.13-lines.toml), frozen before any
# training. Reads the readings written by scripts/m213/run.sh and prints
# aggregates only (no truth or reading text).
#
#   julia --project=ml ml/scripts/m2_13_select.jl select SCORES OUT.json --runs RUNS
#   julia --project=ml ml/scripts/m2_13_select.jl test SCORES OUT.json [--budget BUDGET.json]
#
# Without --budget (the idle latency, measured last), a test reading that
# meets conditions 1-5 is graded "latency pending": no grade or shipping
# decision is stated until the budget is read.
#
# SCORES layout, every PluColl reading with the rule's [decoder]:
#   dev/writers.tsv, dev/<label>/<seed>/en/{refs,hyps}.tsv    valid-new (plucoll-m213 valid/en)
#   cross/..., rep/..., nluk-valid/...                        valid-cross, valid-rep and NLUK v1
#                                                             valid session 1, reported only
#   guards/      scripts/m213/guards.sh valid output ([decoder]), models "<label>/<seed>"
#   school/<label>/<seed>/{fr,en}/{refs,hyps}.tsv             school pool valid split, [decoder]
#   docs-valid/<label>/<seed>/{fr,en}/                            the 447 synthetic documents valid
#                                                             lines (amendment 1), reported only
# and, written at the single test reading:
#   test-cross/{writers,sessions,strata}.tsv, test-cross/<label>/en/   the decision view
#   nluk/writers-{en,nl}.tsv, nluk/<label>/{en,nl}/                    NLUK v1 test: nl is the
#                                                                      Dutch condition, en continuity
#   test-late/writers.tsv, test-late/<label>/en/                       continuity
#   test-guards/ (models "<label>/test") and test-school/<label>/{fr,en}/
#   docs-test/<label>/{fr,en}/   the synthetic documents test lines (amendment 1), reported only
# Labels: "base" is the M2.9 delayed checkpoint of each seed, the reference
# of every comparison and guard; the arms are those of [arms]; at the test,
# "candidate", "m2.9" (base seed 27, the reference, [decoder]),
# "m2.9-shipped" (the same model with the shipped plain decoder, reported
# only) and "m2.12" (the M2.12 candidate, continuity only).
# RUNS is the training output (RUNS/<seed>/<arm>/run.json).
include("m2_12_select.jl")

const M213_SEEDS = ["7", "17", "27"]
const M213_DRAWS = 10_000
const M213_SEED = 213
const M213_BASE_ARMS = ["C", "SA", "I"]
# Amendment 1 (2026-12-25): arm U dropped.
const M213_DOC_ARMS = ["D", "D-SA", "I-D"]
# [comparisons]: arm => its control, in the rule's order. Each qualifying
# comparison changes one factor.
const M213_COMPARISONS = ["SA" => "C", "I" => "SA", "D" => "C", "D-SA" => "SA", "I-D" => "I"]
const M213_TIE_ORDER = ["C", "SA", "D", "I", "D-SA", "I-D"]
const M213_MIN_OVER_CONTROL = 1 // 2
const M213_MIN_OVER_BASE = 1 // 1
const M213_TIE = 3 // 10
# [dev] guard_max_points (fractions), against base with [decoder], three seeds pooled.
const M213_GUARDS = (six_views = 1 // 200, robust_mean = 1 // 200, tablet = 3 // 1000, numeric = 3 // 1000,
                     special = 1 // 200)
const M213_SCHOOL_MAX = 1 // 200
# [acceptance] item 5: test views against M2.9, no tablet view.
const M213_TEST_GUARDS = (six_views = 3 // 1000, robust_mean = 3 // 1000, tablet = nothing,
                          numeric = 3 // 1000, special = 1 // 200)
const M213_IMPROVEMENT = (cer = 3 // 2, writer = 1 // 2, dutch = 3 // 2, session = 0 // 1)
const M213_RELEASE = (cer = 3 // 1, cer_lo = 1.0, wer = 8 // 1, wer_lo = 2.0)

"Arms that ran: the three base arms, and the three document arms only with documents."
function m213_arms(runs; seeds = M213_SEEDS)
    ran(a) = all(isfile(joinpath(runs, s, a, "run.json")) for s in seeds)
    all(ran, M213_BASE_ARMS) || error("$runs: the arms C, SA and I did not all run")
    docs = ran.(M213_DOC_ARMS)
    any(docs) && !all(docs) && error("$runs: some document arms ran and not others")
    return all(docs) ? [M213_BASE_ARMS; M213_DOC_ARMS] : M213_BASE_ARMS
end

"[comparisons] that run with `arms`, and their Bonferroni level."
function m213_comparisons(arms)
    run = [c for c in M213_COMPARISONS if c.first in arms && c.second in arms]
    return run, 1 - 0.05 / length(run)
end

# ------------------------------------------------------------------- dev --

m213_cer(words, l, s) = points(words[(l, s)].ce, words[(l, s)].cn)

"`x` against `k` on the dev: mean gain over seeds, per seed, pooled interval at `level`."
function m213_against(words, cluster, x, k, level; seeds = M213_SEEDS)
    per_seed = Dict(s => m213_cer(words, k, s) - m213_cer(words, x, s) for s in seeds)
    gain = sum(values(per_seed)) // length(seeds)
    ea = reduce(vcat, (words[(k, s)].ce for s in seeds))
    eb = reduce(vcat, (words[(x, s)].ce for s in seeds))
    n = reduce(vcat, (words[(k, s)].cn for s in seeds))
    boot = paired_boot_level(ea, eb, n; cluster = repeat(cluster, length(seeds)), level, draws = M213_DRAWS,
                             rng = Xoshiro(M213_SEED))
    return (; gain, per_seed, interval = (boot.lo, boot.hi), level)
end

m213_clear(vs, min) = vs.gain >= min && all(>(0), values(vs.per_seed)) && vs.interval[1] > 0

function m213_guards(rows, school, x; seeds = M213_SEEDS)
    g = guards(rows, x, "base", seeds, M213_GUARDS)
    g["school"] = school[x] <= school["base"] + M213_SCHOOL_MAX
    return g
end

"[selection] conditions 1 to 5 for arm `x` against its control `k`."
function m213_qualify(words, rows, cluster, school, x, k, level)
    vs = m213_against(words, cluster, x, k, level)
    vb = m213_against(words, cluster, x, "base", level)
    g = m213_guards(rows, school, x)
    checks = Dict("1_gain" => vs.gain >= M213_MIN_OVER_CONTROL, "2_every_seed" => all(>(0), values(vs.per_seed)),
                  "3_interval" => vs.interval[1] > 0, "4_beats_base" => m213_clear(vb, M213_MIN_OVER_BASE),
                  "5_guards" => all(values(g)))
    return (; arm = x, control = k, vs..., against_base = vb, guards = g, checks, qualifies = all(values(checks)))
end

"C qualifies on conditions 4 and 5 alone, as the fallback."
function m213_fallback(words, rows, cluster, school, level)
    vb = m213_against(words, cluster, "C", "base", level)
    g = m213_guards(rows, school, "C")
    checks = Dict("4_beats_base" => m213_clear(vb, M213_MIN_OVER_BASE), "5_guards" => all(values(g)))
    return (; arm = "C", against_base = vb, guards = g, checks, qualifies = all(values(checks)))
end

"Lowest mean dev CER among qualifying arms; arms at most M213_TIE above it go to the first of the tie order."
function m213_winner(words, qualifying)
    isempty(qualifying) && return nothing
    cer = Dict(a => mean_cer_points(words, a; seeds = M213_SEEDS) for a in qualifying)
    best = minimum(values(cer))
    return first(a for a in M213_TIE_ORDER if a in qualifying && cer[a] - best <= M213_TIE)
end

"The [selection] decision on dev readings, guard rows and school-hand CERs (fractions)."
function m213_select(words, rows, cluster, school, arms)
    comparisons, level = m213_comparisons(arms)
    results = [m213_qualify(words, rows, cluster, school, x, k, level) for (x, k) in comparisons]
    fb = m213_fallback(words, rows, cluster, school, level)
    ok = [[r.arm for r in results if r.qualifies]; fb.qualifies ? ["C"] : String[]]
    w = m213_winner(words, ok)
    labels = ["base"; arms]
    return (; phase = "select", winner = something(w, "none"),
            candidate_seed = isnothing(w) ? "none" : best_seed(words, w; seeds = M213_SEEDS),
            arms = results, fallback = fb, level, comparisons = [c.first * " vs " * c.second for c in comparisons],
            dev_cer = cers(words, labels; seeds = M213_SEEDS),
            school_cer = Dict(l => Float64(100 * school[l]) for l in labels),
            note = isnothing(w) ? "no arm qualifies and C does not beat base: no candidate, the test is not read" :
                   w == "C" && !any(r -> r.qualifies, results) ? "no arm beats its control: the fallback C is the candidate" : "")
end

"CER (points) per label of a reported view, pooled over seeds, or nothing when not read."
function reported(scores, sub, labels)
    isdir(joinpath(scores, sub)) || return nothing
    return cers(readings(scores, sub, labels, M213_SEEDS)[2], labels; seeds = M213_SEEDS)
end

"Line CER (points) per label of a documents view, French and English pooled over `seeds`, or nothing when not read."
function documents_cer(dir, labels, seeds)
    isdir(dir) || return nothing
    return Dict(l => Float64(100 * school_cer(dir, l, seeds)) for l in labels if isdir(joinpath(dir, l)))
end

function m213_select(scores, runs)
    arms = m213_arms(runs)
    labels = ["base"; arms]
    ids, words = readings(scores, "dev", labels, M213_SEEDS)
    cluster = word_clusters(joinpath(scores, "dev", "writers.tsv"),
                            joinpath(scores, "dev", "base", first(M213_SEEDS), "en", "refs.tsv"), ids)
    rows = read_scores(joinpath(scores, "guards"))
    school = Dict(l => school_cer(joinpath(scores, "school"), l, M213_SEEDS) for l in labels)
    result = m213_select(words, rows, cluster, school, arms)
    return (; result..., valid_cross_cer = reported(scores, "cross", labels),
            valid_rep_cer = reported(scores, "rep", labels), nluk_valid_cer = reported(scores, "nluk-valid", labels),
            # Amendment 1: a secondary signal only, in no condition.
            documents_valid_cer = documents_cer(joinpath(scores, "docs-valid"), labels, M213_SEEDS))
end

# ------------------------------------------------------------------ test --

"""
Test-cross: the candidate against `ref`, with the gain per session, per
writer and per stratum (training spellings, known words; validation
spellings, unknown words). `strata.tsv` maps each spelling to its stratum.
"""
function test_cross(dir; ref = "m2.9", cand = "candidate")
    ids, hand = writers(joinpath(dir, "writers.tsv"))
    _, session = writers(joinpath(dir, "sessions.tsv"))
    _, stratum = writers(joinpath(dir, "strata.tsv"))
    refs = read_tsv(joinpath(dir, ref, "en", "refs.tsv"))
    r = word_errors(joinpath(dir, ref, "en"), ids)
    c = word_errors(joinpath(dir, cand, "en"), ids)
    cluster = [hand[i] * "\t" * refs[i] for i in ids]
    boot(a, b, n) = paired_boot(a, b, n; cluster, draws = M213_DRAWS, rng = Xoshiro(M213_SEED))
    gain(k) = points(r.ce[k], r.cn[k]) - points(c.ce[k], c.cn[k])
    of(d, v) = [d[i] == v for i in ids]
    cb, wb = boot(r.ce, c.ce, r.cn), boot(r.we, c.we, r.wn)
    words_stratum = [stratum[refs[i]] for i in ids]
    return (; words = length(ids), reference = ref, cer_gain = gain(trues(length(ids))), cer_interval = (cb.lo, cb.hi),
            wer_gain = points(r.we, r.wn) - points(c.we, c.wn), wer_interval = (wb.lo, wb.hi),
            writer_delta = Dict(h => Float64(-gain(of(hand, h))) for h in sort(unique(values(hand)))),
            session_gain = Dict(s => Float64(gain(of(session, s))) for s in sort(unique(values(session)))),
            stratum_gain = Dict(s => Float64(gain(words_stratum .== s)) for s in sort(unique(words_stratum))))
end

"The Dutch condition (a consistency check: NLUK v1 nl shares spellings with valid-new)."
function dutch(dir; ref = "m2.9", cand = "candidate")
    ids, _ = writers(joinpath(dir, "writers-nl.tsv"))
    r, c = word_errors(joinpath(dir, ref, "nl"), ids), word_errors(joinpath(dir, cand, "nl"), ids)
    return (; words = length(ids), cer_gain = points(r.ce, r.cn) - points(c.ce, c.cn))
end

"""
The grade of [acceptance]. Conditions 1-5 come from the test reading; the
latency budget (condition 6, `budget_ok`) is measured on an idle machine as
the last step and may come later: while it is `nothing`, a reading that meets
1-5 is graded "latency pending" and states no grade or shipping decision.
"""
function m213_grade(conditions, release, budget_ok)
    all(values(conditions)) || return "none"
    isnothing(budget_ok) && return "latency pending"
    budget_ok || return "none"
    return all(values(release)) ? "release" : "improvement"
end

function m213_test(scores, budget)
    bud = isnothing(budget) ? nothing : read_budget(budget)
    t = test_cross(joinpath(scores, "test-cross"))
    shipped = test_cross(joinpath(scores, "test-cross"); ref = "m2.9-shipped")
    nl = dutch(joinpath(scores, "nluk"))
    rows = read_scores(joinpath(scores, "test-guards"))
    g = guards(rows, "candidate", "m2.9", ["test"], M213_TEST_GUARDS)
    sr = joinpath(scores, "test-school")
    g["school"] = school_cer(sr, "candidate", [""]) <= school_cer(sr, "m2.9", [""]) + M213_SCHOOL_MAX
    improvement = Dict{String,Any}("1_cer" => t.cer_gain >= M213_IMPROVEMENT.cer && t.cer_interval[1] > 0,
                       "2_writers" => all(<=(M213_IMPROVEMENT.writer), values(t.writer_delta)),
                       "3_dutch" => nl.cer_gain >= M213_IMPROVEMENT.dutch,
                       "4_sessions" => all(>(M213_IMPROVEMENT.session), values(t.session_gain)),
                       "5_guards" => all(values(g)))
    release = Dict("cer" => t.cer_gain >= M213_RELEASE.cer && t.cer_interval[1] >= M213_RELEASE.cer_lo,
                   "wer" => t.wer_gain >= M213_RELEASE.wer && t.wer_interval[1] >= M213_RELEASE.wer_lo)
    budget_ok = isnothing(bud) ? nothing : bud["ok"]
    grade = m213_grade(improvement, release, budget_ok)
    # What 1-5 and the release margins give if the budget holds.
    provisional = m213_grade(improvement, release, true)
    improvement["6_budget"] = something(budget_ok, "pending")
    return (; phase = "test", grade, provisional_grade = provisional, latency = isnothing(bud) ? "pending" : "measured",
            reference = "m2.9 with [decoder]", improvement, release, against_m29 = t,
            against_m29_shipped = shipped, dutch_condition = nl, guards = g,
            test_late_cer = continuity(joinpath(scores, "test-late"), ("en",)),
            nluk_v1_cer = continuity(joinpath(scores, "nluk"), ("en", "nl")),
            # Amendment 1: reported only, read once.
            documents_test_cer = documents_cer(joinpath(scores, "docs-test"), ["candidate", "m2.9", "m2.12"], [""]))
end

# ------------------------------------------------------------------ main --

function m2_13_select(args)
    length(args) >= 3 || error("usage: see the header of ml/scripts/m2_13_select.jl")
    mode, scores, out = args[1:3]
    isodd(length(args) - 3) && error("options take one value each")
    opts = Dict(args[i] => args[i+1] for i in 4:2:length(args)-1)
    issubset(keys(opts), ("--budget", "--runs")) || error("unknown option")
    result = mode == "select" ? m213_select(scores, opts["--runs"]) :
             mode == "test" ? m213_test(scores, get(opts, "--budget", nothing)) :
             error("unknown mode $mode")
    files = [joinpath(r, f) for (r, _, fs) in walkdir(scores) for f in fs]
    inputs = Dict(relpath(f, scores) => bytes2hex(open(sha256, f)) for f in sort(files))
    for (k, v) in opts
        k == "--budget" && (inputs["budget"] = bytes2hex(open(sha256, v)))
    end
    rule = joinpath(@__DIR__, "..", "..", "eval", "thresholds", "m2.13-lines.toml")
    manifest = (; script = "ml/scripts/m2_13_select.jl", script_sha256 = bytes2hex(open(sha256, @__FILE__)),
                rule = "eval/thresholds/m2.13-lines.toml", rule_sha256 = bytes2hex(open(sha256, rule)),
                mode, draws = M213_DRAWS, seed = M213_SEED, julia = string(VERSION), inputs)
    write(out, JSON.json(to_json((; result..., manifest))))
    println("M2.13 $mode: ", hasproperty(result, :grade) ? result.grade : result.winner)
    return result
end

if abspath(PROGRAM_FILE) == @__FILE__
    m2_13_select(ARGS)
end
