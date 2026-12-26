# M2.14: the training driver's arms and draws and the decision rule, on
# synthetic fixtures only.
module M214Tests
using Test
include("../scripts/m2_14.jl")

@testset "M2.14 rule, arms and draws" begin
    rule = TOML.parsefile(M214_RULE)
    @test rule["status"]["state"] == "accepted"
    t = rule["training"]
    @test t["seeds"] == [7, 17, 27] && t["s2_epochs"] == M214_EPOCHS && t["samples_per_epoch"] == 9003
    @test t["plucoll_per_epoch"] == M211_REAL && t["extra_per_epoch"] == M213_EXTRA
    @test t["extra_control"] == M214_EXTRA_CONTROL && t["extra_special"] == M214_EXTRA_SPECIAL
    @test M214_EXTRA_CONTROL + M214_EXTRA_SPECIAL == M213_EXTRA
    @test t["real_epoch_offset"] == M214_REAL_EPOCH_OFFSET
    @test rule["special"]["seed"] == M214_SPECIAL_SEED && rule["special"]["samples"] == M214_SPECIAL_SAMPLES
    @test sort(collect(keys(rule["arms"]))) == sort(["S0", "S2c", "S2", "I"])
    # The pool config is the rule's.
    sp = TOML.parsefile(joinpath(ROOT, "data", "synth", "m214", "special.toml"))
    @test sp["seed"] == M214_SPECIAL_SEED && sp["samples"] == M214_SPECIAL_SAMPLES
    m212 = TOML.parsefile(joinpath(ROOT, "data", "synth", "m212", "control.toml"))
    @test sp["coherence"] == m212["coherence"]
    @test all(Float64.(vcat(sp["coherence"][k])) == Float64.(vcat(v)) for (k, v) in coherence_rule().thresholds)
    # Starts: S0 and the start of S2 and S2c is I-SA; I is the M2.13 arm I.
    @test m214_rule_start("isa", 7) == "4230559d76b9bf59" && m214_rule_start("i", 27) == "4d17750f0621299f"
    @test m214_rule_start("isa", 17) == TOML.parsefile(M213_RULE)["start"]["isa_sha256_prefix"]["17"]
    @test_throws ErrorException m214_rule_start("m29", 7)
    # S2 and S2c share the first 1,540 control ids of each epoch; S2 adds 770 special ids.
    ids = collect(1:18000)
    special = collect(1:6400)
    c2c, c2 = m214_control_ids(ids, 7, 1, "S2c"), m214_control_ids(ids, 7, 1, "S2")
    @test length(c2c) == M213_EXTRA && allunique(c2c) && c2 == c2c[1:M214_EXTRA_CONTROL]
    @test m214_special_ids(special, 7, 1, "S2c") == Int[]
    s2 = m214_special_ids(special, 7, 1, "S2")
    @test length(s2) == M214_EXTRA_SPECIAL && allunique(s2) && s2 == m214_special_ids(special, 7, 1, "S2")
    @test s2 != m214_special_ids(special, 7, 2, "S2") && s2 != m214_special_ids(special, 17, 1, "S2")
    # Fresh per epoch and seed, and not the M2.13 draws.
    @test c2c != m214_control_ids(ids, 7, 2, "S2c") && c2c != m214_control_ids(ids, 27, 1, "S2c")
    @test c2c != m213_extra_ids(ids, 7, 1, "control")
    @test_throws ErrorException m214_control_ids(ids, 7, 1, "I")
    # Pool ids stay apart from every other offset.
    @test SPECIAL214_OFFSET > DOC_OFFSET > POOL_OFFSET && SPECIAL214_OFFSET - POOL_OFFSET > 18000
end

@testset "M2.14 readings counter before the test" begin
    # [test] readings_before, from eval/readings/plucoll.tsv without any M2.14 row.
    rows = [split(l, '\t') for l in eachline(joinpath(ROOT, "eval", "readings", "plucoll.tsv"))
            if !startswith(l, "#") && !startswith(l, "date\t")]
    before = [r for r in rows if r[2] != "M2.14"]
    rule = TOML.parsefile(M214_RULE)["test"]["readings_before"]
    @test count(r -> r[3] == "test-cross", before) == rule["test-cross"] == 1
    @test count(r -> r[3] == "test-late", before) == rule["test-late"] == 2
    @test length(unique(r[2] for r in before if r[3] == "nluk-v1")) >= 9
    @test any(r -> r[2] == "M2.13" && r[3] == "test-cross", before)
end
end

module M214SelectTests
using Test
include("../scripts/m2_14_select.jl")

const IDS = string.(1:40)
reading(k) = (; ce = [i <= k ? 1 : 0 for i in 1:40], cn = fill(5, 40), we = [i <= k ? 1 : 0 for i in 1:40],
              wn = fill(1, 40))
dev(errs) = Dict((l, s) => reading(errs[l]) for l in keys(errs) for s in M214_SEEDS)
function rows(labels; worse = Dict{String,Int}())
    r = Dict{Tuple,Tuple{Int,Int}}()
    for l in labels, s in M214_SEEDS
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
    end
    return r
end
const LABELS = ["base"; M214_ARMS]
ok_capitals() = Dict(x => Dict("capitals_base_fr" => true) for x in M214_ARMS)
function pick(errs; worse = Dict{String,Int}(), sch = Dict{String,Int}(), capitals = ok_capitals())
    school = Dict(l => (20 + get(sch, l, 0)) // 1000 for l in LABELS)
    return m214_select(dev(errs), rows(LABELS; worse), IDS, school, capitals)
end
errs(base, s0; kw...) = merge(Dict("base" => base, (a => s0 for a in M214_ARMS)...),
                              Dict(string(k) => v for (k, v) in kw))

@testset "M2.14 selection rule" begin
    @test M214_LEVEL ≈ 1 - 0.05 / 3 && M214_COMPARISONS == ["S2c" => "S0", "S2" => "S2c", "I" => "S2c"]
    # Nothing beats base: no candidate.
    @test pick(errs(14, 14)).winner == "none"
    # S0 beats base by 3 points and no run beats it: the fallback S0.
    fb = pick(errs(20, 14))
    @test fb.winner == "S0" && occursin("fallback", fb.note)
    # S2c 3 points over S0: S2c; S2 and I equal to S2c do not qualify.
    r = pick(errs(20, 14; S2c = 8, S2 = 8, I = 8))
    @test r.winner == "S2c" && [a.qualifies for a in r.arms] == [true, false, false]
    # S2 is compared with S2c, not with S0.
    r = pick(errs(30, 24; S2c = 16, S2 = 4, I = 16))
    @test r.winner == "S2" && only(a for a in r.arms if a.arm == "S2").control == "S2c"
    # S2 and I both beat S2c and tie: the cheaper, S2.
    @test pick(errs(30, 24; S2c = 16, S2 = 4, I = 4)).winner == "S2"
    # The capitals guard disqualifies.
    bad = merge(ok_capitals(), Dict("S2" => Dict("capitals_control_en" => false)))
    @test pick(errs(30, 24; S2c = 16, S2 = 4, I = 16); capitals = bad).winner == "S2c"
    # Guards against base.
    @test pick(errs(20, 14; S2c = 8); worse = Dict("S2c" => 6)).winner == "S0"
    @test pick(errs(20, 14; S2c = 8); sch = Dict("S2c" => 6)).winner == "S0"
end

function special_fixture(dir, label, refs, hyps; seed = "7")
    for lang in ("fr", "en")
        d = mkpath(special_dir(dir, label, seed, lang))
        write(joinpath(d, "refs.tsv"), join(("$i\t$r\n" for (i, r) in enumerate(refs))))
        write(joinpath(d, "hyps.tsv"), join(("$i\t$h\n" for (i, h) in enumerate(hyps))))
    end
end

@testset "M2.14 capitals guard" begin
    @test has_capital("Victims") && has_capital("GUDE") && has_capital("le Élan") && !has_capital("œuvre")
    @test all_capitals("GUDE") && all_capitals("WATTIER'S") && !all_capitals("Victims") && !all_capitals("A b")
    mktempdir() do dir
        refs = ["Abcd", "EFGH", "œuvre", "ça"]
        special_fixture(dir, "base", refs, refs)
        special_fixture(dir, "S0", refs, ["Abcd", "EFGH", "x", "x"])  # only small-letter words wrong
        special_fixture(dir, "S2", refs, ["Abcx", "EFGH", "œuvre", "ça"])
        @test capitals_cer(dir, "base", ["7"], "fr") == 0
        @test capitals_cer(dir, "S0", ["7"], "en") == 0
        @test capitals_cer(dir, "S2", ["7"], "fr") == 1 // 8
        @test capitals_cer(dir, "S2", ["7"], "fr"; keep = all_capitals) == 0
        g = capitals_guard(dir, "S2", "S0"; seeds = ["7"])
        @test sort(collect(keys(g))) == ["capitals_base_en", "capitals_base_fr", "capitals_control_en", "capitals_control_fr"]
        @test !any(values(g))
        @test all(values(capitals_guard(dir, "S0", nothing; seeds = ["7"])))
    end
end

@testset "M2.14 paired test guards" begin
    # The rule: fail only when the increase reaches the limit and the lower bound is above 0.
    @test test_guard_fails(3 // 1000, 3 // 1000, 0.01)
    @test !test_guard_fails(3 // 1000, 3 // 1000, 0.0) && !test_guard_fails(2 // 1000, 3 // 1000, 1.0)
    # The same errors: increase 0.
    v = (; ec = [1, 0, 2, 0], er = [1, 0, 2, 0], n = [5, 5, 5, 5])
    p = paired_increase([v]; draws = 200)
    @test p.estimate == 0 && p.lo == 0 && p.hi == 0
    # The candidate wrong on every sample: the bound is clearly above 0.
    w = (; ec = fill(1, 50), er = fill(0, 50), n = fill(10, 50))
    q = paired_increase([w]; draws = 500)
    @test q.estimate ≈ 10 && q.lo ≈ 10
    # One rare error: the increase may be large but the bound reaches 0.
    r = (; ec = [1; zeros(Int, 49)], er = zeros(Int, 50), n = fill(2, 50))
    @test paired_increase([r]; draws = 2000).lo == 0
    # A mean of views: each view resampled, the mean per draw.
    m = paired_increase([v, w]; draws = 500)
    @test m.estimate ≈ 5 && m.lo > 0
    mktempdir() do dir
        for (label, hyp) in (("c", "abcx"), ("r", "abcd"))
            d = mkpath(joinpath(dir, label))
            write(joinpath(d, "refs.tsv"), "1\tabcd\n2\tefgh\n")
            write(joinpath(d, "hyps.tsv"), "1\t$hyp\n2\tefgh\n")
        end
        pv = paired_view([joinpath(dir, "c")], [joinpath(dir, "r")])
        @test pv.ec == [1, 0] && pv.er == [0, 0] && pv.n == [4, 4]
    end
end
end
