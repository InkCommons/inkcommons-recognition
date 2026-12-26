# M2.14 decision rule (eval/thresholds/m2.14-lines.toml), frozen before any
# training. Reads the readings written by scripts/m214/run.sh and prints
# aggregates only (no truth or reading text).
#
#   julia --project=ml ml/scripts/m2_14_select.jl select SCORES OUT.json --runs RUNS
#   julia --project=ml ml/scripts/m2_14_select.jl test SCORES OUT.json [--budget BUDGET.json]
#
# Without --budget (the idle latency, measured last), a test reading that
# meets conditions 1-5 is graded "latency pending".
#
# SCORES has the M2.13 layout (ml/scripts/m2_13_select.jl) with the labels
# "base" (the M2.9 delayed checkpoint of each seed), S0, S2c, S2 and I, and
# no documents views. At the test: "candidate", "m2.9" (base seed 27 with
# [decoder], the reference), "m2.9-shipped" (reported), "m2.12" and "m2.13"
# (continuity only). RUNS is the training output (RUNS/<seed>/<arm>/run.json
# of S2c and S2; S0 and I are read, not trained).
#
# The capitals guard ([dev]) reads the special words valid split of the
# guards (guards/prose/<label>/<seed>/special-native/strokes/<lang>/): the
# samples with a word that starts with a capital letter (all capitals
# included), per language, pooled over the seeds.
#
# Test guards ([acceptance] 5): the increase is the M2.13 one (the guard rows,
# exact rationals; the school pool from its readings). The 95 % paired
# interval resamples the samples of each view (per-sample strict character
# edits from refs.tsv and hyps.tsv), the candidate and M2.9 on the same draw;
# for a mean of views each view is resampled and the mean taken per draw.
# A guard fails when the increase reaches its limit and the lower bound is
# above 0.
include("m2_13_select.jl")

const M214_SEEDS = ["7", "17", "27"]
const M214_DRAWS = 10_000
const M214_SEED = 214
const M214_ARMS = ["S0", "S2c", "S2", "I"]
const M214_TRAINED = ["S2c", "S2"]
# [comparisons]: arm => its control, in the rule's order, one factor each.
const M214_COMPARISONS = ["S2c" => "S0", "S2" => "S2c", "I" => "S2c"]
const M214_LEVEL = 1 - 0.05 / 3
const M214_FALLBACK = "S0"
const M214_TIE_ORDER = ["S0", "S2c", "S2", "I"]
const M214_MIN_OVER_CONTROL = 1 // 2
const M214_MIN_OVER_BASE = 1 // 1
const M214_TIE = 3 // 10
# [dev] guard_max_points (fractions), unchanged from M2.13.
const M214_GUARDS = M213_GUARDS
const M214_SCHOOL_MAX = 1 // 200
const M214_CAPITALS_MAX = (against_base = 3 // 1000, against_control = 3 // 1000)
# [acceptance] 5: test_guard_max_points (fractions).
const M214_TEST_GUARDS = (six_views = 3 // 1000, robust_mean = 3 // 1000, numeric = 3 // 1000,
                          special = 1 // 200, school = 1 // 200)
const M214_IMPROVEMENT = (cer = 3 // 2, writer = 1 // 2, dutch = 3 // 2, session = 0 // 1)
const M214_RELEASE = (cer = 3 // 1, cer_lo = 1.0, wer = 8 // 1, wer_lo = 2.0)

"S2c and S2 trained for every seed."
function m214_check_runs(runs; seeds = M214_SEEDS)
    for a in M214_TRAINED, s in seeds
        isfile(joinpath(runs, s, a, "run.json")) || error("$runs: $a seed $s did not run")
    end
    return M214_ARMS
end

# --------------------------------------------------------------- capitals --

"A sample holds a capital when one of its words starts with an uppercase letter."
has_capital(text) = any(w -> !isempty(w) && isuppercase(first(w)), split(text))
"All capitals: a word of two letters or more, all uppercase."
all_capitals(text) = any(w -> count(isletter, w) >= 2 && all(c -> !isletter(c) || isuppercase(c), w), split(text))

"Character edits and length of the samples of `dir` whose reference passes `keep`."
function class_errors(dir, keep)
    refs = read_tsv(joinpath(dir, "refs.tsv"))
    ids = sort(collect(keys(refs)))
    w = word_errors(dir, ids)
    kept = [keep(refs[i]) for i in ids]
    return (sum(w.ce[kept]; init = 0), sum(w.cn[kept]; init = 0))
end

special_dir(guards, label, seed, lang) =
    joinpath(guards, "prose", isempty(seed) ? label : "$label/$seed", "special-native", "strokes", lang)

"CER (fraction) of the special words of `label` that pass `keep`, in `lang`, pooled over `seeds`."
function capitals_cer(guards, label, seeds, lang; keep = has_capital)
    e = [class_errors(special_dir(guards, label, s, lang), keep) for s in seeds]
    n = sum(last.(e))
    n > 0 || error("no special word with a capital for $label in $lang")
    return sum(first.(e)) // n
end

"The capitals guard of `x`: per language, against base and, unless `k` is nothing, against its control."
function capitals_guard(guards, x, k; seeds = M214_SEEDS)
    g = Dict{String,Bool}()
    for lang in ("fr", "en")
        mine = capitals_cer(guards, x, seeds, lang)
        g["capitals_base_$lang"] = mine <= capitals_cer(guards, "base", seeds, lang) + M214_CAPITALS_MAX.against_base
        isnothing(k) ||
            (g["capitals_control_$lang"] = mine <= capitals_cer(guards, k, seeds, lang) + M214_CAPITALS_MAX.against_control)
    end
    return g
end

"Capitals and all-capitals CER (points) per label and language, reported."
function capitals_report(guards, labels, seeds)
    Dict(l => Dict(lang => (; capitals = Float64(100 * capitals_cer(guards, l, seeds, lang)),
                             all_capitals = Float64(100 * capitals_cer(guards, l, seeds, lang; keep = all_capitals)))
                   for lang in ("fr", "en"))
         for l in labels)
end

# ------------------------------------------------------------------- dev --

function m214_against(words, cluster, x, k; seeds = M214_SEEDS)
    per_seed = Dict(s => m213_cer(words, k, s) - m213_cer(words, x, s) for s in seeds)
    gain = sum(values(per_seed)) // length(seeds)
    ea = reduce(vcat, (words[(k, s)].ce for s in seeds))
    eb = reduce(vcat, (words[(x, s)].ce for s in seeds))
    n = reduce(vcat, (words[(k, s)].cn for s in seeds))
    boot = paired_boot_level(ea, eb, n; cluster = repeat(cluster, length(seeds)), level = M214_LEVEL,
                             draws = M214_DRAWS, rng = Xoshiro(M214_SEED))
    return (; gain, per_seed, interval = (boot.lo, boot.hi), level = M214_LEVEL)
end

m214_clear(vs, min) = vs.gain >= min && all(>(0), values(vs.per_seed)) && vs.interval[1] > 0

"Every [dev] guard of `x` against base, the school pool and the capitals guard included."
function m214_guards(rows, school, capitals, x)
    g = guards(rows, x, "base", M214_SEEDS, M214_GUARDS)
    g["school"] = school[x] <= school["base"] + M214_SCHOOL_MAX
    return merge(g, capitals)
end

"[selection] conditions 1 to 5 for arm `x` against its control `k`."
function m214_qualify(words, rows, cluster, school, capitals, x, k)
    vs = m214_against(words, cluster, x, k)
    vb = m214_against(words, cluster, x, "base")
    g = m214_guards(rows, school, capitals, x)
    checks = Dict("1_gain" => vs.gain >= M214_MIN_OVER_CONTROL, "2_every_seed" => all(>(0), values(vs.per_seed)),
                  "3_interval" => vs.interval[1] > 0, "4_beats_base" => m214_clear(vb, M214_MIN_OVER_BASE),
                  "5_guards" => all(values(g)))
    return (; arm = x, control = k, vs..., against_base = vb, guards = g, checks, qualifies = all(values(checks)))
end

"S0 qualifies on conditions 4 and 5 alone, as the fallback (the capitals guard against base only)."
function m214_fallback(words, rows, cluster, school, capitals)
    vb = m214_against(words, cluster, M214_FALLBACK, "base")
    g = m214_guards(rows, school, capitals, M214_FALLBACK)
    checks = Dict("4_beats_base" => m214_clear(vb, M214_MIN_OVER_BASE), "5_guards" => all(values(g)))
    return (; arm = M214_FALLBACK, against_base = vb, guards = g, checks, qualifies = all(values(checks)))
end

"Lowest mean dev CER among qualifying arms; arms at most M214_TIE above it go to the first of the tie order."
function m214_winner(words, qualifying)
    isempty(qualifying) && return nothing
    cer = Dict(a => mean_cer_points(words, a; seeds = M214_SEEDS) for a in qualifying)
    best = minimum(values(cer))
    return first(a for a in M214_TIE_ORDER if a in qualifying && cer[a] - best <= M214_TIE)
end

"""
The [selection] decision. `capitals` maps each arm to its capitals guard
(Dict of Bool, against base and its control; S0 against base only).
"""
function m214_select(words, rows, cluster, school, capitals)
    results = [m214_qualify(words, rows, cluster, school, capitals[x], x, k) for (x, k) in M214_COMPARISONS]
    fb = m214_fallback(words, rows, cluster, school, capitals[M214_FALLBACK])
    ok = [[r.arm for r in results if r.qualifies]; fb.qualifies ? [M214_FALLBACK] : String[]]
    w = m214_winner(words, ok)
    labels = ["base"; M214_ARMS]
    return (; phase = "select", winner = something(w, "none"),
            candidate_seed = isnothing(w) ? "none" : best_seed(words, w; seeds = M214_SEEDS),
            arms = results, fallback = fb, level = M214_LEVEL,
            comparisons = [c.first * " vs " * c.second for c in M214_COMPARISONS],
            dev_cer = cers(words, labels; seeds = M214_SEEDS),
            school_cer = Dict(l => Float64(100 * school[l]) for l in labels),
            note = isnothing(w) ? "no arm qualifies and S0 does not beat base: no candidate, the test is not read" :
                   w == M214_FALLBACK && !any(r -> r.qualifies, results) ?
                   "no arm beats its control: the fallback S0 is the candidate" : "")
end

function m214_reported(scores, sub, labels)
    isdir(joinpath(scores, sub)) || return nothing
    return cers(readings(scores, sub, labels, M214_SEEDS)[2], labels; seeds = M214_SEEDS)
end

function m214_select(scores, runs)
    m214_check_runs(runs)
    labels = ["base"; M214_ARMS]
    ids, words = readings(scores, "dev", labels, M214_SEEDS)
    cluster = word_clusters(joinpath(scores, "dev", "writers.tsv"),
                            joinpath(scores, "dev", "base", first(M214_SEEDS), "en", "refs.tsv"), ids)
    g = joinpath(scores, "guards")
    rows = read_scores(g)
    school = Dict(l => school_cer(joinpath(scores, "school"), l, M214_SEEDS) for l in labels)
    control = Dict(M214_COMPARISONS)
    capitals = Dict(x => capitals_guard(g, x, get(control, x, nothing)) for x in M214_ARMS)
    result = m214_select(words, rows, cluster, school, capitals)
    return (; result..., capitals_valid = capitals_report(g, labels, M214_SEEDS),
            valid_cross_cer = m214_reported(scores, "cross", labels),
            valid_rep_cer = m214_reported(scores, "rep", labels),
            nluk_valid_cer = m214_reported(scores, "nluk-valid", labels))
end

# ------------------------------------------------------------------ test --

"Test-cross: the candidate against `ref`, as M2.13, resampled with the M2.14 seed."
function m214_test_cross(dir; ref = "m2.9", cand = "candidate")
    ids, hand = writers(joinpath(dir, "writers.tsv"))
    _, session = writers(joinpath(dir, "sessions.tsv"))
    _, stratum = writers(joinpath(dir, "strata.tsv"))
    refs = read_tsv(joinpath(dir, ref, "en", "refs.tsv"))
    r = word_errors(joinpath(dir, ref, "en"), ids)
    c = word_errors(joinpath(dir, cand, "en"), ids)
    cluster = [hand[i] * "\t" * refs[i] for i in ids]
    boot(a, b, n) = paired_boot(a, b, n; cluster, draws = M214_DRAWS, rng = Xoshiro(M214_SEED))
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

"Per-sample edits of the candidate and the reference on the same samples: one or more reading directories pooled."
function paired_view(cand_dirs, ref_dirs)
    ec, er, n = Int[], Int[], Int[]
    for (dc, dr) in zip(cand_dirs, ref_dirs)
        ids = sort(collect(keys(read_tsv(joinpath(dr, "refs.tsv")))))
        c, r = word_errors(dc, ids), word_errors(dr, ids)
        c.cn == r.cn || error("$dc and $dr do not read the same references")
        append!(ec, c.ce); append!(er, r.ce); append!(n, r.cn)
    end
    return (; ec, er, n)
end

"""
The 95 % paired interval (points) of the CER increase, candidate minus
reference, of the mean of `views`: each draw resamples the samples of every
view and takes the mean of the per-view increases.
"""
function paired_increase(views; draws = M214_DRAWS, rng = Xoshiro(M214_SEED), level = 0.95)
    stats = Vector{Float64}(undef, draws)
    for d in 1:draws
        t = 0.0
        for v in views
            k = length(v.n)
            sc = sr = sn = 0
            for _ in 1:k
                i = rand(rng, 1:k)
                sc += v.ec[i]; sr += v.er[i]; sn += v.n[i]
            end
            t += rate(sc, sn) - rate(sr, sn)
        end
        stats[d] = t / length(views)
    end
    s = sort(stats)
    tail = (1 - level) / 2
    estimate = sum(rate(sum(v.ec), sum(v.n)) - rate(sum(v.er), sum(v.n)) for v in views) / length(views)
    return (; estimate, lo = quantile_sorted(s, tail), hi = quantile_sorted(s, 1 - tail), level)
end

"[acceptance] 5: a guard fails if the increase reaches its limit and the paired lower bound is above 0."
test_guard_fails(increase, limit, lo) = increase >= limit && lo > 0

"""
Every synthetic test guard of `cand` against `ref`: the M2.13 increase (exact
rationals), its limit, the paired interval and the verdict (true: holds).
"""
function m214_test_guards(scores; cand = "candidate", ref = "m2.9")
    gdir = joinpath(scores, "test-guards")
    rows = read_scores(gdir)
    c, r = "$cand/test", "$ref/test"
    out = Dict{String,Any}()
    function guard(name, increase, limit, views)
        p = paired_increase(views)
        out[name] = (; increase_points = Float64(100 * increase), limit_points = Float64(100 * limit),
                     paired_estimate_points = p.estimate, interval = (p.lo, p.hi),
                     holds = !test_guard_fails(increase, limit, p.lo))
    end
    m29v(l, set, order) = [joinpath(gdir, "m29", l, set, order, lang) for lang in ("fr", "en")]
    guard("six_views", mean_cer(rows, cand, ["test"], NEW_VIEWS) - mean_cer(rows, ref, ["test"], NEW_VIEWS),
          M214_TEST_GUARDS.six_views, [paired_view(m29v(c, s, o), m29v(r, s, o)) for (s, o) in NEW_VIEWS])
    rob(l, v) = [joinpath(gdir, "robust", l, v, "strokes", lang) for lang in ("fr", "en")]
    guard("robust_mean", m28_mean(rows, cand, ["test"]) - m28_mean(rows, ref, ["test"]),
          M214_TEST_GUARDS.robust_mean, [paired_view(rob(c, v), rob(r, v)) for v in M28_VARIANTS])
    num(v) = rate(pooled(rows, v, ["test"], ("numeric",)))
    guard("numeric", num(cand) - num(ref), M214_TEST_GUARDS.numeric,
          [paired_view([joinpath(gdir, "numeric", c)], [joinpath(gdir, "numeric", r)])])
    for lang in ("fr", "en")
        sp(v) = rate(pooled(rows, v, ["test"], ("special", "native", lang)))
        guard("special_$lang", sp(cand) - sp(ref), M214_TEST_GUARDS.special,
              [paired_view([special_dir(gdir, c, "", lang)], [special_dir(gdir, r, "", lang)])])
    end
    sr = joinpath(scores, "test-school")
    sch(l) = [joinpath(sr, l, lang) for lang in ("fr", "en")]
    guard("school", school_cer(sr, cand, [""]) - school_cer(sr, ref, [""]), M214_TEST_GUARDS.school,
          [paired_view(sch(cand), sch(ref))])
    return out
end

function m214_test(scores, budget)
    bud = isnothing(budget) ? nothing : read_budget(budget)
    t = m214_test_cross(joinpath(scores, "test-cross"))
    shipped = m214_test_cross(joinpath(scores, "test-cross"); ref = "m2.9-shipped")
    nl = dutch(joinpath(scores, "nluk"))
    g = m214_test_guards(scores)
    improvement = Dict{String,Any}("1_cer" => t.cer_gain >= M214_IMPROVEMENT.cer && t.cer_interval[1] > 0,
                       "2_writers" => all(<=(M214_IMPROVEMENT.writer), values(t.writer_delta)),
                       "3_dutch" => nl.cer_gain >= M214_IMPROVEMENT.dutch,
                       "4_sessions" => all(>(M214_IMPROVEMENT.session), values(t.session_gain)),
                       "5_guards" => all(v.holds for v in values(g)))
    release = Dict("cer" => t.cer_gain >= M214_RELEASE.cer && t.cer_interval[1] >= M214_RELEASE.cer_lo,
                   "wer" => t.wer_gain >= M214_RELEASE.wer && t.wer_interval[1] >= M214_RELEASE.wer_lo)
    budget_ok = isnothing(bud) ? nothing : bud["ok"]
    grade = m213_grade(improvement, release, budget_ok)
    provisional = m213_grade(improvement, release, true)
    improvement["6_budget"] = something(budget_ok, "pending")
    gdir = joinpath(scores, "test-guards")
    read_labels = [l for l in ("candidate", "m2.9", "m2.12", "m2.13") if isdir(joinpath(gdir, "prose", l))]
    return (; phase = "test", grade, provisional_grade = provisional, latency = isnothing(bud) ? "pending" : "measured",
            reference = "m2.9 with [decoder]", improvement, release, against_m29 = t,
            against_m29_shipped = shipped, dutch_condition = nl, guards = g,
            capitals_test = Dict(l => Dict(lang => (; capitals = Float64(100 * capitals_cer(gdir, l, ["test"], lang)),
                                                     all_capitals = Float64(100 * capitals_cer(gdir, l, ["test"], lang;
                                                                                                keep = all_capitals)))
                                           for lang in ("fr", "en")) for l in read_labels),
            test_late_cer = continuity(joinpath(scores, "test-late"), ("en",)),
            nluk_v1_cer = continuity(joinpath(scores, "nluk"), ("en", "nl")))
end

# ------------------------------------------------------------------ main --

function m2_14_select(args)
    length(args) >= 3 || error("usage: see the header of ml/scripts/m2_14_select.jl")
    mode, scores, out = args[1:3]
    isodd(length(args) - 3) && error("options take one value each")
    opts = Dict(args[i] => args[i+1] for i in 4:2:length(args)-1)
    issubset(keys(opts), ("--budget", "--runs")) || error("unknown option")
    result = mode == "select" ? m214_select(scores, opts["--runs"]) :
             mode == "test" ? m214_test(scores, get(opts, "--budget", nothing)) :
             error("unknown mode $mode")
    files = [joinpath(r, f) for (r, _, fs) in walkdir(scores) for f in fs]
    inputs = Dict(relpath(f, scores) => bytes2hex(open(sha256, f)) for f in sort(files))
    for (k, v) in opts
        k == "--budget" && (inputs["budget"] = bytes2hex(open(sha256, v)))
    end
    rule = joinpath(@__DIR__, "..", "..", "eval", "thresholds", "m2.14-lines.toml")
    manifest = (; script = "ml/scripts/m2_14_select.jl", script_sha256 = bytes2hex(open(sha256, @__FILE__)),
                rule = "eval/thresholds/m2.14-lines.toml", rule_sha256 = bytes2hex(open(sha256, rule)),
                mode, draws = M214_DRAWS, seed = M214_SEED, julia = string(VERSION), inputs)
    write(out, JSON.json(to_json((; result..., manifest))))
    println("M2.14 $mode: ", hasproperty(result, :grade) ? result.grade : result.winner)
    return result
end

if abspath(PROGRAM_FILE) == @__FILE__
    m2_14_select(ARGS)
end
