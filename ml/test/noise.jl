module NoiseTests
using Test
using Random
include("../scripts/noise.jl")

@testset "Noise: line errors" begin
    rows = [Dict("model" => "m", "decoding" => "plain", "sample" => "s1", "category" => "words",
                 "truth" => "été  bien ", "top" => "ete bien"),
            Dict("model" => "m", "sample" => "s2", "category" => "numbers", "truth" => "12", "top" => "12")]
    out = line_errors(rows)
    @test out[1]["errors"] == "2" && out[1]["chars"] == "8" && out[1]["exact"] == "0"
    @test out[2]["decoding"] == "plain" && out[2]["errors"] == "0" && out[2]["exact"] == "1"
    @test !any(haskey(r, "truth") || haskey(r, "top") for r in out)
end

@testset "Noise: single-model interval" begin
    e = fill(1, 50); n = fill(10, 50)
    s = boot_cer(e, n; draws = 500)
    # No variation between samples: a zero-width interval at 10 %.
    @test s.cer ≈ 10 && s.lo ≈ 10 && s.hi ≈ 10
    rng = Xoshiro(1)
    e = rand(rng, 0:4, 200); n = fill(20, 200)
    s1 = boot_cer(e, n; draws = 2000, rng = Xoshiro(5))
    s2 = boot_cer(e, n; draws = 2000, rng = Xoshiro(5))
    @test s1 == s2                      # seeded
    @test s1.lo < s1.cer < s1.hi
    # Clusters: one cluster per 10 samples gives fewer units and a wider interval
    # when errors are concentrated by cluster.
    e = vcat(fill(4, 100), fill(0, 100)); n = fill(20, 200)
    w = repeat(1:20; inner = 10)
    flat = boot_cer(e, n; draws = 2000)
    clus = boot_cer(e, n; cluster = w, draws = 2000)
    @test clus.clusters == 20
    @test clus.hi - clus.lo > flat.hi - flat.lo
end

@testset "Noise: paired difference" begin
    rng = Xoshiro(2)
    n = fill(25, 300)
    eb = rand(rng, 0:5, 300)
    ea = eb .+ 1                         # a makes exactly one more error per line
    s = paired_boot(ea, eb, n; draws = 2000)
    @test s.diff ≈ 4 && s.lo ≈ 4 && s.hi ≈ 4 && s.excludes_zero
    ea = eb .+ rand(rng, -1:1, 300)      # no true difference
    s = paired_boot(ea, eb, n; draws = 2000)
    @test s.lo < 0 < s.hi && !s.excludes_zero
    @test s.se > 0 && mdd(s.se) ≈ (Z95 + Z80) * s.se
    @test_throws DimensionMismatch paired_boot([1], [1, 2], [3])
end

@testset "Noise: sign test" begin
    # Six fixed and none broken is the smallest one-way significant count.
    @test sign_test(5, 0) ≈ 0.0625
    @test sign_test(6, 0) ≈ 0.03125
    @test min_all_one_way() == 6
    @test sign_test(0, 0) == 1.0
    @test sign_test(3, 3) == 1.0
    @test sign_test(10, 2) ≈ 2 * sum(binomial(12, i) for i in 0:2) / 2^12
    c = compare_within([0, 3, nothing, 1, 5], [0, 1, 2, 4, 5], 2)
    @test (c.a, c.b, c.fixed, c.broken) == (2, 3, 2, 1)
    lo, hi = wilson(10, 20)
    @test lo < 50 < hi && isapprox(hi - 50, 50 - lo)
end

@testset "Noise: seeds" begin
    v = Dict("r30-7" => 9.0, "r30-17" => 10.0, "r30-27" => 11.0, "base" => 18.0, "f00-7-e2" => 1.0, "f00-17-e2" => 3.0)
    s = seed_spread(v)
    @test !haskey(s, "base")
    @test s["r30"].mean ≈ 10 && s["r30"].sd ≈ 1 && s["r30"].range ≈ 2
    @test s["f00-e2"].seeds == 2
end

@testset "Noise: power" begin
    rng = Xoshiro(3)
    n = Float64.(rand(rng, 10:40, 80))
    d = Float64.(rand(rng, -2:2, 80))
    small = power_lines(d, n, 2.0, 40; sims = 400)
    large = power_lines(d, n, 2.0, 640; sims = 400)
    @test small < large && large > 0.9
    @test power_lines(d, n, 0.0, 640; sims = 400) < 0.1       # about the 2.5 % one-sided size
    @test power_formulas(0.2, 10, 20; sims = 400) < power_formulas(0.2, 10, 400; sims = 400)
    @test power_formulas(0.05, 10, 400) == 0.0                 # delta above the discordant share
    @test power_formulas(0.2, 0, 400; sims = 400) < 0.06
    @test first_size(s -> s / 100, [10, 50, 90]) == 90
    @test isnothing(first_size(s -> 0.0, [10, 50]))
end

@testset "Noise: CLI on a synthetic table" begin
    dir = mktempdir()
    path = joinpath(dir, "lines.tsv")
    rows = Dict{String,String}[]
    rng = Xoshiro(4)
    for m in ("base", "x-7", "x-17", "x-27"), i in 1:30
        e = rand(rng, 0:3) + (m == "base")
        push!(rows, Dict("model" => m, "decoding" => "plain", "sample" => "s$i",
                         "category" => isodd(i) ? "a" : "b", "errors" => string(e), "chars" => "20", "exact" => "0"))
    end
    write_table(path, rows, ["model", "decoding", "sample", "category", "errors", "chars", "exact"])
    out = joinpath(dir, "out.json")
    redirect_stdout(devnull) do
        main([ "paired", path, "--a", "model=base", "--b", "model=x-7", "--by", "category", "--draws", "500", "--out", out])
        main(["cer", path, "--draws", "200"])
        main(["seeds", path])
        main(["power-lines", path, "--a", "model=base", "--b", "model=x-7", "--sizes", "30,60", "--sims", "100"])
        main(["power-formulas", "--discordant", "0.2", "--sizes", "40", "--sims", "100"])
    end
    j = JSON.parsefile(out)
    @test length(j["paired"]) == 3
    @test haskey(j["manifest"]["inputs"], path)
    @test_throws ErrorException main(["paired", path, "--a", "model=base", "--b", "model=none"])
    fpath = joinpath(dir, "formulas.tsv")
    per_file = joinpath(dir, "per-file.tsv")
    write(per_file, "id\tmissing\tstrokes\tstructure\tlabel_errors\nf1\tfalse\t4\ttrue\t0\nf2\tfalse\t3\tfalse\t\nmetric\tvalue\n")
    redirect_stdout(devnull) do
        main(["formula-errors", "a", per_file, fpath])
        main(["formula-errors", "b", per_file, fpath])
        main(["sign", fpath, "--a", "model=a", "--b", "model=b", "--out", out])
    end
    t = read_table(fpath)
    @test length(t) == 4 && t[2]["errors"] == ""
    @test JSON.parsefile(out)["sign"][1]["discordant"] == 0
end
end
