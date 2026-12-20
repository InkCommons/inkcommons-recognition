module M812SelectTests
using Test
include("../scripts/m8_12_select.jl")

# A fake WORK: R of 10 v1 and 2 v2 formulas in two groups, readings for
# every arm and seed; aggregates only, as the driver would write them.
function fake_work(dir; within = Dict("base" => 5, "c1" => 5, "v_new" => 0, "v_mix" => 5))
    ids = ["s$(i)" for i in 1:12]
    open(joinpath(dir, "r-groups.tsv"), "w") do io
        println(io, "sample\tgroup\tvocabulary")
        for (i, id) in enumerate(ids)
            println(io, id, '\t', i <= 6 ? "list2" : "functions", '\t', i <= 10 ? "v1" : "v2")
        end
    end
    for arm in ARMS, seed in SEEDS
        for set in ("v1", "v1n", "v2")
            d = mkpath(joinpath(dir, "eval", arm, seed, set))
            rate = Dict("v1" => arm == "base" ? 0.95 : 0.9, "v1n" => 0.9, "v2" => 0.8)[set]
            write(joinpath(d, "scores.tsv"), "expressions\t100\nexpression_rate\t$rate\n")
            write(joinpath(d, "latex.tsv"), "id\treference\thypothesis\nx\t\\vec { u } = \\iint\t\\vec { u } = \\iint\n")
        end
        d = mkpath(joinpath(dir, "eval", arm, seed, "r"))
        open(joinpath(d, "per-file.tsv"), "w") do io
            println(io, "id\tmissing\tstrokes\tdelta_c\tdelta_s\tdelta_r\tdelta_b\tdelta_bn\tdelta_e\tstructure\tlabel_errors")
            for (i, id) in enumerate(ids)
                e = i <= within[arm] ? 1 : 4
                println(io, id, "\t0\t5\t0\t0\t0\t0\t0\t0\t1\t", e)
            end
        end
        write(joinpath(d, "latex.tsv"), "id\treference\thypothesis\n")
    end
    return dir
end

const RULES = joinpath(@__DIR__, "..", "..", "eval", "thresholds", "m8.12.toml")

@testset "M8.12 selection" begin
    mktempdir() do dir
        out = m812_select(RULES, fake_work(dir))
        # v_new loses 5 of 10 v1 formulas: not non-inferior.
        @test !out["decisions"]["v_new"].non_inferior
        @test out["decisions"]["v_new"].difference.diff ≈ -50
        # v_mix reads as the base: non-inferior, guards met, no gain claimed.
        d = out["decisions"]["v_mix"]
        @test d.non_inferior && d.passes && !d.gain_claimed
        @test d.guards["v1_old_layout"] && d.guards["v1n"] && d.guards["v2_new_class_recall"]
        @test out["winner"] == "v_mix"
        @test out["release_seed"] == "7"
        @test "v_mix 7 r-syntax" in out["pending"]
        @test out["v2_new_class_recall"]["v_mix"] ≈ 1.0
        @test out["r_v1"]["base"].formulas == 10
    end
    mktempdir() do dir
        # Every v2 arm below the base by half of R: the base stays.
        out = m812_select(RULES, fake_work(dir; within = Dict("base" => 10, "c1" => 10, "v_new" => 5, "v_mix" => 5)))
        @test out["winner"] == "base"
    end
end
end
