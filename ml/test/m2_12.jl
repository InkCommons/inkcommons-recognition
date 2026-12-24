# M2.12: the training driver's extra synthetic draws and the decision rule,
# on synthetic fixtures only.
module M212Tests
using Test
include("../scripts/m2_12.jl")

@testset "M2.12 extra synthetic draws" begin
    ids = collect(1:3000)
    # The same 2,310 distinct ids for every arm of a seed and epoch, fresh
    # for another epoch or seed.
    e = extra_ids(ids, 7, 1)
    @test length(e) == M212_EXTRA && allunique(e) && e == extra_ids(ids, 7, 1)
    @test e != extra_ids(ids, 7, 2) && e != extra_ids(ids, 17, 1)
    @test all(extra_source("C-SA", 7, 1, i) == extra_source("I-SA", 7, 1, i) == "control" for i in e)
    @test all(extra_source("P-SA", 7, 1, i) == "population" for i in e)
    @test all(extra_source("R-SA", 7, 1, i) == "random" for i in e)
    # PR: one of P or R per id by a seeded coin.
    pr = [extra_source("PR-SA", 7, 1, i) for i in e]
    @test 0.45 < count(==("population"), pr) / length(pr) < 0.55
    @test family("PR-SA") == "PR" && all(real_recipe(a) == "SA" for a in M212_ARMS)
    @test M212_ARMS == ["C-SA", "P-SA", "R-SA", "PR-SA", "I-SA"]
    # Amendment 1 starts: M2.9 delayed, and the M2.11 SA checkpoint for I-SA.
    @test rule_start("C-SA", 27) == rule_start("PR-SA", 27) == "a9fca0f86f48871a"
    @test rule_start("I-SA", 7) == "4d2b783e9577bc1d" && rule_start("P-SA", 17) == "a5fa4e068bb22aa5"
    # 6,693 M2.11 samples and 2,310 extra: 9,003 per epoch.
    @test M211_REAL + 4383 + M212_EXTRA == 9003
    # Coherence records of inksynth samples.
    @test attempts("""{"coherence":{"attempts":3,"fallback":false}}""") == 3
    @test_throws ErrorException attempts("{}")
    # The rule's coherence section, which every pool manifest must match.
    r = coherence_rule()
    @test r.letter_forms == "none" && r.max_fallback_share == 0.01
    @test r.thresholds["max_attempts"] == 8 && r.thresholds["ascender"] == [0.6, 1.6]
    @test r.model == "a9fca0f86f48871a7b47e6655a3ba1accc2a3a75f8ec8b1015244eaf57613106"
end
end

module M212SelectTests
using Test
using Random: Xoshiro
include("../scripts/m2_12_select.jl")

const IDS = string.(1:40)
# Per-word errors out of 5 characters: `k` words wrong by one character
# (each is half a point of CER).
reading(k) = (; ce = [i <= k ? 1 : 0 for i in 1:40], cn = fill(5, 40), we = [i <= k ? 1 : 0 for i in 1:40],
              wn = fill(1, 40))
dev(errs) = Dict((l, s) => reading(get(errs, "$l/$s", errs[l])) for l in keys(errs) if !occursin('/', l)
                 for s in M212_SEEDS)
function rows(labels; worse = Dict{String,Int}(), tablet = Dict{String,Int}())
    r = Dict{Tuple,Tuple{Int,Int}}()
    for l in labels, s in M212_SEEDS
        m = "$l/$s"
        bump = get(worse, l, 0)
        for lang in ("fr", "en")
            for (set, order) in NEW_VIEWS
                r[(m, "m29", set, order, lang)] = (100 + bump, 1000)
            end
            for v in M28_VARIANTS
                r[(m, "robust", v, MODE, lang)] = (150, 1000)
            end
            r[(m, "tablet", "native", MODE, lang)] = (20 + (lang == "fr" ? get(tablet, l, 0) : 0), 1000)
            r[(m, "special", "native", MODE, lang)] = (50, 1000)
        end
        r[(m, "numeric", "all", "all")] = (30, 1000)
        r[(m, "plucoll", "native", MODE, "en")] = (170, 1000)
    end
    return r
end
school(; worse = Dict{String,Int}()) = Dict(l => (20 + get(worse, l, 0)) // 1000 for l in M212_LABELS)
pick(errs; worse = Dict{String,Int}(), tablet = Dict{String,Int}(), sch = Dict{String,Int}()) =
    select_arms(dev(errs), rows(M212_LABELS; worse, tablet), IDS, school(worse = sch))
arms(base, csa; kw...) = merge(Dict("base" => base, "C-SA" => csa, "P-SA" => csa, "R-SA" => csa,
                                    "PR-SA" => csa, "I-SA" => csa), Dict(string(k) => v for (k, v) in kw))

@testset "M2.12 selection rule (amendment 1)" begin
    @test M212_LABELS == ["base", "C-SA", "P-SA", "R-SA", "PR-SA", "I-SA"] && LEVEL ≈ 0.99
    # Nothing beats base: no candidate.
    none = pick(arms(14, 14))
    @test none.winner == "none" && none.candidate_seed == "none" && !none.fallback.qualifies
    # No arm beats C-SA, but C-SA beats base by 3 points: the fallback.
    fb = pick(arms(20, 14))
    @test fb.winner == "C-SA" && fb.fallback.against_base.gain == 3 && occursin("fallback", fb.note)
    # P-SA: 3 points over C-SA and 6 over base.
    p = pick(arms(20, 14; var"P-SA" = 8))
    r = only(x for x in p.arms if x.arm == "P-SA")
    @test p.winner == "P-SA" && r.gain == 3 && r.against_base.gain == 6 && r.qualifies
    # Ties within 0.5 point go to the first of P-SA, R-SA, PR-SA, I-SA.
    @test pick(arms(30, 20; var"P-SA" = 12, var"R-SA" = 11, var"PR-SA" = 10)).winner == "PR-SA"
    @test pick(arms(30, 20; var"P-SA" = 12, var"R-SA" = 10, var"PR-SA" = 10)).winner == "R-SA"
    @test pick(arms(30, 20; var"P-SA" = 12, var"I-SA" = 6)).winner == "I-SA"
    # Beats C-SA but gains only 0.5 point over base: not a candidate, nor C-SA.
    weak = pick(arms(15, 22; var"P-SA" = 14))
    w = only(x for x in weak.arms if x.arm == "P-SA")
    @test weak.winner == "none" && w.checks["1_gain"] && !w.checks["4_beats_base"]
    # One seed not better than C-SA disqualifies; C-SA is then the fallback.
    @test pick(merge(arms(20, 14; var"P-SA" = 8), Dict("P-SA/17" => 14))).winner == "C-SA"
    # Guards against base: 0.6 point worse disqualifies, 0.5 passes; tablet
    # fr 0.4 point worse disqualifies (margin 0.3), 0.3 passes.
    @test pick(arms(20, 14; var"P-SA" = 8); worse = Dict("P-SA" => 5)).winner == "P-SA"
    @test pick(arms(20, 14; var"P-SA" = 8); worse = Dict("P-SA" => 6)).winner == "C-SA"
    @test pick(arms(20, 14; var"P-SA" = 8); tablet = Dict("P-SA" => 3)).winner == "P-SA"
    t = pick(arms(20, 14; var"P-SA" = 8); tablet = Dict("P-SA" => 4, "C-SA" => 4))
    @test t.winner == "none" && !only(x for x in t.arms if x.arm == "P-SA").guards["tablet_fr"]
    # The school-hand guard.
    @test pick(arms(20, 14; var"P-SA" = 8); sch = Dict("P-SA" => 5)).winner == "P-SA"
    @test pick(arms(20, 14; var"P-SA" = 8); sch = Dict("P-SA" => 6)).winner == "C-SA"
end

# A test-late reading: 3 writers x 3 sessions x 4 spellings. `wrong(w, s, k)`
# says whether word k of writer w in session s is misread (one character).
function late(dir, wrong_ref, wrong_cand)
    ids, hand, session, truth = String[], String[], String[], String[]
    for w in 1:3, s in 3:5, k in 1:4
        push!(ids, "$(length(ids))"); push!(hand, "h$w"); push!(session, "$s"); push!(truth, "word$k")
    end
    write(joinpath(dir, "writers.tsv"), join(("$i\t$h\n" for (i, h) in zip(ids, hand))))
    write(joinpath(dir, "sessions.tsv"), join(("$i\t$s\n" for (i, s) in zip(ids, session))))
    for (label, wrong) in (("m2.9", wrong_ref), ("candidate", wrong_cand))
        d = mkpath(joinpath(dir, label, "en"))
        write(joinpath(d, "refs.tsv"), join(("$i\t$t\n" for (i, t) in zip(ids, truth))))
        hyp(j) = wrong(parse(Int, hand[j][2:end]), parse(Int, session[j]), parse(Int, truth[j][5:end])) ?
                 "x" * truth[j][2:end] : truth[j]
        write(joinpath(d, "hyps.tsv"), join(("$(ids[j])\t$(hyp(j))\n" for j in eachindex(ids))))
    end
end

@testset "M2.12 test-late against M2.9" begin
    mktempdir() do dir
        # M2.9 misreads words 1-3 everywhere, the candidate none.
        late(dir, (w, s, k) -> k <= 3, (w, s, k) -> false)
        t = test_late(dir)
        # 36 words of 5 characters, 27 fewer edits: 15 points.
        @test t.words == 36 && t.cer_gain == 15
        @test all(==(15), values(t.session_gain)) && sort(collect(keys(t.session_gain))) == ["3", "4", "5"]
        @test all(==(-15), values(t.writer_delta)) && t.cer_interval[1] > 0
    end
    mktempdir() do dir
        # The gain comes from sessions 3 and 4 only: session 5 has none.
        late(dir, (w, s, k) -> k <= 2, (w, s, k) -> k == 1 || (s == 5 && k == 2))
        t = test_late(dir)
        @test t.session_gain["5"] == 0 && t.session_gain["3"] > 0
        @test !all(>(IMPROVEMENT.session), values(t.session_gain))
    end
    @test IMPROVEMENT.cer == 3 // 2 && M212_TEST_GUARDS.six_views == 3 // 1000
end

@testset "M2.12 rejection rate per arm and the wider interval" begin
    mktempdir() do runs
        for s in M212_SEEDS, a in M212_ARMS
            mkpath(joinpath(runs, s, a))
            history = [(; extra_sources = Dict("control" => a in ("C-SA", "I-SA") ? 2310 : 0,
                                               "population" => a == "P-SA" ? 2310 : a == "PR-SA" ? 1155 : 0,
                                               "random" => a == "R-SA" ? 2310 : a == "PR-SA" ? 1155 : 0,
                                               "regenerated" => 10)) for _ in 1:6]
            write(joinpath(runs, s, a, "run.json"), JSON.json((; history)))
        end
        r = rejection(runs, M212_ARMS)
        @test r["PR-SA"].rate ≈ 10 / 2310 && r["PR-SA"].sources["population"] == 3 * 6 * 1155
        @test r["I-SA"].sources["control"] == 3 * 6 * 2310
    end
    # The Bonferroni interval is wider than noise.jl's 95 %.
    ea, eb, n = rand(Xoshiro(1), 0:2, 200), rand(Xoshiro(2), 0:2, 200), fill(5, 200)
    wide = paired_boot_level(ea, eb, n; cluster = collect(1:200))
    narrow = paired_boot(ea, eb, n; rng = Xoshiro(M212_SEED))
    @test wide.lo < narrow.lo && wide.hi > narrow.hi
end
end
