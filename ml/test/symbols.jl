module SymbolTests
using Test
include("../scripts/symbols.jl")

@testset "Symbol classifier helpers" begin
    @test class_weights([1, 1, 1, 2], 3) ≈ Float32[sqrt(2 / 3), sqrt(2), 0]
    logits = Float32[3 0 1; 1 2 1; 0 1 1]
    @test ranks(logits, [1, 1, 2]) == [0, 2, 2]
    r = evaluate(logits, [1, 1, 3], ["a", "b", "c"])
    @test r.top1 ≈ 1 / 3 && r.top3 == 1
    @test r.per_class == Dict("a" => [2, 1], "c" => [1, 0])
    @test r.macro_top1 ≈ 0.25
    @test r.confusions[1] == (; truth = "a", predicted = "b", count = 1)
    @test_throws ErrorException symbol_options(["--features", "f"])
    @test symbol_options(["--features", "f", "--out", "o", "--seed", "3"]).seed == 3
end

@testset "Symbol classifier learns separable classes reproducibly" begin
    rng = Xoshiro(1)
    make(n) = (c = rand(rng, 1:3, n); (Float32.(randn(rng, 4, n) .* 0.1 .+ [c'; -c'; c' .% 2; ones(1, n)]), c))
    train, valid = make(300), make(90)
    o = (; epochs = 8, batch = 32, hidden = 16, seed = UInt64(5), patience = 3, rate = 0.01f0)
    a = train_symbols(train, valid, ["a", "b", "c"], o; log = _ -> nothing)
    b = train_symbols(train, valid, ["a", "b", "c"], o; log = _ -> nothing)
    @test Flux.trainables(a.model) == Flux.trainables(b.model)
    @test evaluate(scores(a.model, valid[1]), valid[2], ["a", "b", "c"]).top1 > 0.95
    mktempdir() do dir
        path = joinpath(dir, "symbols.safetensors")
        save_symbols(path, a.model, ["a", "b", "c"]; metadata = (features = "test",))
        @test read(joinpath(dir, "symbols.alphabet.txt"), String) == "a\nb\nc\n"
        header = JSON.parse(String(read(path)[9:8 + ltoh(reinterpret(UInt64, read(path)[1:8])[1])]))
        @test header["2.weight"]["shape"] == [3, 16]
        @test header["__metadata__"]["architecture"] == "symbol-mlp-v1"
        loaded, classes = load_symbols(path)
        @test classes == ["a", "b", "c"]
        @test loaded(valid[1]) ≈ scores(a.model, valid[1])
    end
end
end
