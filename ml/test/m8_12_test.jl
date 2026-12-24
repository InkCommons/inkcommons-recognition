module M812TestTests
using Test
include("../scripts/m8_12_test.jl")

# A fake WORK for amendment 3: T of 10 v1 formulas (list 4 and one list 5
# category) and 2 v2 formulas, base and c1 merged test readings per seed.
function fake_test(dir; within = Dict("base" => 4, "c1" => 7))
    ids = ["l$(i <= 5 ? 4 : 5)-$(lpad(i, 8, '0'))-0" for i in 1:12]
    open(joinpath(dir, "t-groups.tsv"), "w") do io
        println(io, "sample\tgroup\tvocabulary")
        for (i, id) in enumerate(ids)
            println(io, id, '\t', i <= 5 ? "list4" : "functions", '\t', i <= 10 ? "v1" : "v2")
        end
    end
    for arm in ("base", "c1"), seed in SEEDS
        d = mkpath(joinpath(dir, "eval", arm, seed, "t"))
        open(joinpath(d, "per-file.tsv"), "w") do io
            println(io, "id\tmissing\tstrokes\tdelta_c\tdelta_s\tdelta_r\tdelta_b\tdelta_bn\tdelta_e\tstructure\tlabel_errors")
            for (i, id) in enumerate(ids)
                e = i <= within[arm] ? (i == 1 ? 0 : 1) : 4
                println(io, id, "\t0\t5\t0\t0\t0\t0\t0\t0\t1\t", e)
            end
        end
        write(joinpath(d, "latex.tsv"), "id\treference\thypothesis\n")
    end
    return dir
end

const RULES = joinpath(@__DIR__, "..", "..", "eval", "thresholds", "m8.12.toml")

@testset "M8.12 amendment 3 test reading" begin
    mktempdir() do dir
        out = m812_test(RULES, fake_test(dir))
        w = out["t_v1"]["within2"]
        @test w.reference.formulas == 10
        @test w.difference.diff ≈ 30
        @test (w.sign.fixed, w.sign.broken) == (3, 0)
        @test out["non_inferior"] && out["point_estimate_above"] && out["accepted"]
        @test out["t_v1"]["exact"].difference.diff ≈ 0
        @test out["t_v1"]["within2_groups"]["list4"] == (; formulas = 5, reference = 4, candidate = 5)
        @test out["t_v2"]["c1"].formulas == 2
        @test out["release_seed"] == "9"
    end
    mktempdir() do dir
        # c1 as the base: non-inferior but not above it, so not accepted.
        out = m812_test(RULES, fake_test(dir; within = Dict("base" => 5, "c1" => 5)))
        @test out["non_inferior"] && !out["accepted"]
    end
    mktempdir() do dir
        # c1 loses 5 of 10 formulas: not non-inferior.
        out = m812_test(RULES, fake_test(dir; within = Dict("base" => 9, "c1" => 4)))
        @test !out["non_inferior"] && !out["accepted"]
    end
end
end
