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
    @test all(extra_source("C", 7, 1, i) == extra_source("C-SA", 7, 1, i) == "control" for i in e)
    @test all(extra_source("P", 7, 1, i) == "population" for i in e)
    @test all(extra_source("R-SA", 7, 1, i) == "random" for i in e)
    # PR: one of P or R per id by a seeded coin, the same in PR and PR-SA.
    pr = [extra_source("PR", 7, 1, i) for i in e]
    @test pr == [extra_source("PR-SA", 7, 1, i) for i in e]
    @test 0.45 < count(==("population"), pr) / length(pr) < 0.55
    @test family("PR-SA") == "PR" && real_recipe("PR-SA") == "SA" && real_recipe("P") == "C"
    @test M212_ARMS == ["C", "P", "R", "PR", "C-SA", "P-SA", "R-SA", "PR-SA"]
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
function rows(labels; worse = Dict{String,Int}())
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
            r[(m, "tablet", "native", MODE, lang)] = (20, 1000)
            r[(m, "special", "native", MODE, lang)] = (50, 1000)
        end
        r[(m, "numeric", "all", "all")] = (30, 1000)
        r[(m, "plucoll", "native", MODE, "en")] = (170, 1000)
    end
    return r
end
school(; worse = Dict{String,Int}()) = Dict(l => (20 + get(worse, l, 0)) // 1000 for l in M212_LABELS)

@testset "M2.12 selection rule" begin
    flat = Dict(l => 12 for l in M212_LABELS)
    none = select_arms(dev(flat), rows(M212_LABELS), IDS, school())
    @test none.winner == "none" && none.candidate_seed == "none" && !any(r.qualifies for r in none.arms)
    # P 3 points better than C: qualifies if the interval excludes 0.
    p = select_arms(dev(merge(flat, Dict("P" => 6))), rows(M212_LABELS), IDS, school())
    rp = only(filter(r -> r.arm == "P", p.arms))
    @test rp.gain == 3 && rp.checks["1_gain"] && rp.checks["2_every_seed"] && rp.level ≈ 1 - 0.05 / 6
    @test rp.checks["3_interval"] == (rp.interval[1] > 0) && p.winner == (rp.qualifies ? "P" : "none")
    @test rp.qualifies && p.candidate_seed == "7"
    # Lowest mean CER wins; ties within 0.5 point go to fewer changes.
    big = merge(flat, Dict("P" => 6, "R" => 4, "PR" => 3))
    @test select_arms(dev(big), rows(M212_LABELS), IDS, school()).winner == "PR"        # 0.5 point better than R
    @test select_arms(dev(merge(big, Dict("PR" => 4))), rows(M212_LABELS), IDS, school()).winner == "R"
    @test select_arms(dev(merge(big, Dict("R" => 5, "PR" => 5))), rows(M212_LABELS), IDS, school()).winner == "R"
    # Lever arms are compared with C-SA and must also beat C.
    lever = merge(flat, Dict("C-SA" => 8, "P-SA" => 2))
    l = select_arms(dev(lever), rows(M212_LABELS), IDS, school())
    rl = only(filter(r -> r.arm == "P-SA", l.arms))
    @test rl.control == "C-SA" && rl.gain == 3 && rl.against_C.gain == 5 && rl.checks["5_beats_C"]
    @test l.winner == "P-SA"
    # Beating C-SA but not C by a point: no.
    weak = select_arms(dev(merge(flat, Dict("C-SA" => 14, "P-SA" => 11))), rows(M212_LABELS), IDS, school())
    @test !only(filter(r -> r.arm == "P-SA", weak.arms)).checks["5_beats_C"] && weak.winner == "none"
    # One seed no better than its control disqualifies.
    @test select_arms(dev(merge(big, Dict("PR/17" => 12))), rows(M212_LABELS), IDS, school()).winner == "R"
    # Guards: synthetic views 0.6 point worse than base disqualify, 0.5 passes;
    # the school-hand guard likewise.
    @test select_arms(dev(big), rows(M212_LABELS; worse = Dict("PR" => 5)), IDS, school()).winner == "PR"
    g = select_arms(dev(big), rows(M212_LABELS; worse = Dict("PR" => 6)), IDS, school())
    @test g.winner == "R" && !only(filter(r -> r.arm == "PR", g.arms)).guards["six_views"]
    @test select_arms(dev(big), rows(M212_LABELS), IDS, school(worse = Dict("PR" => 5))).winner == "PR"
    s = select_arms(dev(big), rows(M212_LABELS), IDS, school(worse = Dict("PR" => 6)))
    @test s.winner == "R" && !only(filter(r -> r.arm == "PR", s.arms)).guards["school"]
end

@testset "M2.12 rejection rate per arm and the wider interval" begin
    mktempdir() do runs
        for s in M212_SEEDS, a in [PLAIN; LEVER]
            mkpath(joinpath(runs, s, a))
            history = [(; extra_sources = Dict("control" => a in ("C", "C-SA") ? 2310 : 0,
                                               "population" => startswith(a, "P") ? (startswith(a, "PR") ? 1155 : 2310) : 0,
                                               "random" => startswith(a, "R") ? 2310 : startswith(a, "PR") ? 1155 : 0,
                                               "regenerated" => 10)) for _ in 1:6]
            write(joinpath(runs, s, a, "run.json"), JSON.json((; history)))
        end
        r = rejection(runs, [PLAIN; LEVER])
        @test r["PR"].rate ≈ 10 / 2310 && r["PR"].sources["population"] == 3 * 6 * 1155
    end
    # The Bonferroni interval is wider than noise.jl's 95 %.
    ea, eb, n = rand(Xoshiro(1), 0:2, 200), rand(Xoshiro(2), 0:2, 200), fill(5, 200)
    wide = paired_boot_level(ea, eb, n; cluster = collect(1:200))
    narrow = paired_boot(ea, eb, n; rng = Xoshiro(M212_SEED))
    @test wide.lo < narrow.lo && wide.hi > narrow.hi
end
end
