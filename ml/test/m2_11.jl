# M2.11: the training driver's per-epoch draws and the decision rule, on
# synthetic fixtures only.
module M211Tests
using Test
using Random: Xoshiro
include("../scripts/m2_11.jl")

@testset "M2.11 per-epoch PluColl words" begin
    config = FeatureConfig(step = 0.15f0)
    word(id) = RawWord(id, "ab", Float32[0 1 2 3 4 5 6 7 8 9; 0 1 0 1 0 1 0 1 0 1], [0, 5, 10], [1, 2])
    real = [word(i) for i in 1:M211_REAL]
    pool = [real; [word(SESSIONS_OFFSET + i) for i in 1:3000]]
    ids(arm, seed, epoch) = [s.id for s in epoch_words(arm, real, pool, seed, epoch, config, Ref(0))]
    # C and A keep the session-1 words in order; S and SA draw 2,310 distinct
    # words from the pool, the same for a seed and epoch, fresh otherwise.
    @test ids("C", 7, 1) == ids("A", 7, 1) == 1:M211_REAL
    s = ids("S", 7, 1)
    @test length(s) == M211_REAL && allunique(s) && s == ids("SA", 7, 1) == ids("S", 7, 1)
    @test s != ids("S", 7, 2) && s != ids("S", 17, 1)
    @test any(>(SESSIONS_OFFSET), s) && any(<=(M211_REAL), s)
    # Unaugmented words are the plain features; augmentation is seeded per
    # seed and epoch and differs from the plain ink.
    plain = epoch_words("C", real[1:2], real[1:2], 7, 1, config, Ref(0))
    @test plain[1].features == preprocess(real[1].xy, real[1].offsets; config).features
    aug(seed, epoch) = epoch_words("A", real, pool, seed, epoch, config, Ref(0))[1].features
    @test aug(7, 1) == aug(7, 1) && aug(7, 1) != aug(7, 2) && aug(7, 1) != plain[1].features
    @test M211_ARMS == ["C", "S", "A", "SA"] && M211_REAL == 2310
    @test feasible([1, 1], zeros(Float32, 3, 3)) && !feasible([1, 1], zeros(Float32, 3, 2))
end
end

module M211SelectTests
using Test
using Random: Xoshiro
include("../scripts/m2_11_select.jl")

const IDS = string.(1:40)
# Per-word errors out of 5 characters: `k` words wrong by one character.
reading(k) = (; ce = [i <= k ? 1 : 0 for i in 1:40], cn = fill(5, 40), we = [i <= k ? 1 : 0 for i in 1:40], wn = fill(1, 40))
# Dev readings: errors per label, with per-seed overrides "label/seed".
function dev(errs)
    Dict((l, s) => reading(get(errs, "$l/$s", errs[l])) for l in keys(errs) if !occursin('/', l) for s in M211_SEEDS)
end
# Synthetic guard rows (m29-score.sh), char edits out of 1000 per view.
function rows(labels; worse = Dict{String,Int}(), seeds = M211_SEEDS)
    r = Dict{Tuple,Tuple{Int,Int}}()
    for l in labels, s in seeds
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

@testset "M2.11 phase 1 rule" begin
    labels = ["base"; PHASE1]
    # 40 words of 5 characters: each wrong word is half a point. C at 4 points, S at 3.
    base = Dict("base" => 8, "C" => 8, "S" => 8, "A" => 8, "SA" => 8)
    none = phase1(dev(base), rows(labels), IDS)
    @test none.winner == "C" && !any(r.qualifies for r in none.arms)
    # A gain of exactly one point qualifies; the interval must exclude zero.
    one = phase1(dev(merge(base, Dict("S" => 6))), rows(labels), IDS)
    s = only(filter(r -> r.arm == "S", one.arms))
    @test s.gain == 1 && s.checks["gain"] && s.checks["every_seed"]
    @test s.checks["interval"] == (s.interval[1] > 0) && one.winner == (s.qualifies ? "S" : "C")
    big = Dict("base" => 12, "C" => 12, "S" => 6, "A" => 5, "SA" => 2)
    # SA wins only by 0.5 point or more; A over S on ties within 0.5.
    r = phase1(dev(big), rows(labels), IDS)
    @test all(x.qualifies for x in r.arms) && r.winner == "SA" && r.best_seed == "7"
    @test phase1(dev(merge(big, Dict("SA" => 4))), rows(labels), IDS).winner == "SA"   # exactly 0.5 better
    @test phase1(dev(merge(big, Dict("SA" => 5))), rows(labels), IDS).winner == "A"
    @test phase1(dev(merge(big, Dict("A" => 8, "SA" => 6))), rows(labels), IDS).winner == "S"
    # One seed no better than its control disqualifies the arm.
    worse_seed = phase1(dev(merge(big, Dict("SA/17" => 12))), rows(labels), IDS)
    sa = only(filter(x -> x.arm == "SA", worse_seed.arms))
    @test !sa.checks["every_seed"] && worse_seed.winner == "A"
    # A synthetic guard 0.6 point worse than M2.9 disqualifies; 0.5 passes.
    @test phase1(dev(big), rows(labels; worse = Dict("SA" => 5)), IDS).winner == "SA"
    g = phase1(dev(big), rows(labels; worse = Dict("SA" => 6)), IDS)
    @test g.winner == "A" && !only(filter(x -> x.arm == "SA", g.arms)).guards["six_views"]
end

@testset "M2.11 phase 2, decoding and readings" begin
    labels = ["base", "W64", "W128"]
    d = dev(Dict("base" => 8, "W64" => 8, "W128" => 3))
    @test phase2(d, rows(labels), IDS, Dict("ok" => true, "valid" => true)).winner == "W128"
    @test phase2(d, rows(labels), IDS, Dict("ok" => false, "valid" => true)).winner == "W64"
    mktempdir() do dir
        write(joinpath(dir, "budget.json"), JSON.json((; ok = true, valid = false)))
        @test_throws ErrorException read_budget(joinpath(dir, "budget.json"))
        # Readings: strict normalisation, character and word edits per word.
        mkpath(joinpath(dir, "dev"))
        write(joinpath(dir, "dev", "writers.tsv"), "1\tw1\n2\tw2\n")
        for (arm, hyp) in (("plain", "abd"), ("lm06", "abc"), ("tta", "abc"))
            mkpath(joinpath(dir, "decoding", arm, "en"))
            write(joinpath(dir, "decoding", arm, "en", "refs.tsv"), "1\tabc\n2\tde f\n")
            write(joinpath(dir, "decoding", arm, "en", "hyps.tsv"), "1\t$hyp\n2\t de  f\n")
        end
        w = word_errors(joinpath(dir, "decoding", "plain", "en"), ["1", "2"])
        @test w.ce == [1, 0] && w.cn == [3, 4] && w.we == [1, 0] && w.wn == [1, 2]
        # 1 of 7 characters (14.3 points) against 0: lm06 is cheaper than tta.
        @test decoding(dir, ["plain", "lm06", "tta"]).winner == "lm06"
        @test decoding(dir, ["plain"]).winner == "plain"
        @test_throws ErrorException decoding(dir, ["lm06"])
        write(joinpath(dir, "decoding", "lm06", "en", "hyps.tsv"), "1\tabc\n")
        @test_throws ErrorException word_errors(joinpath(dir, "decoding", "lm06", "en"), ["1", "2"])
    end
    @test GUARDS.six_views == 1 // 200 && TEST_GUARDS.numeric == 3 // 1000 && RELEASE.cer == 3
end
end
