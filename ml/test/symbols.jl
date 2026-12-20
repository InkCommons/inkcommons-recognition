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
        # Fine-tuning (M8.11d): start from the saved model, mix minibatches of
        # a second set, keep the last epoch; reproducible with the same seed.
        mix = make(60)
        f = (; o..., epochs = 2, keep = "last", mix_share = 0.3f0)
        c = train_symbols(train, valid, ["a", "b", "c"], f; log = _ -> nothing, init = path, mix)
        d = train_symbols(train, valid, ["a", "b", "c"], f; log = _ -> nothing, init = path, mix)
        @test Flux.trainables(c.model) == Flux.trainables(d.model)
        @test c.best_epoch == 2 && length(c.history) == 2
        @test c.history[1].mixed_steps == round(Int, 0.3 / 0.7 * cld(300, 32))
        @test evaluate(scores(c.model, valid[1]), valid[2], ["a", "b", "c"]).top1 > 0.9
        zero = train_symbols(train, valid, ["a", "b", "c"], (; o..., epochs = 1, keep = "last");
                             log = _ -> nothing, init = path)
        @test zero.history[1].mixed_steps == 0
        # M8.12: replay of the init's data in place of synthetic steps, the
        # step count unchanged; without replay, training is draw for draw as
        # before.
        r = (; f..., replay_share = 0.2f0)
        replay = make(40)
        h = train_symbols(train, valid, ["a", "b", "c"], r; log = _ -> nothing, init = path, mix, replay)
        steps = cld(300, 32)
        extra = round(Int, 0.3 / 0.7 * steps)
        @test h.history[1].mixed_steps == extra
        @test h.history[1].replayed_steps == round(Int, 0.2 * (steps + extra))
        @test c.history[1].replayed_steps == 0
        n = train_symbols(train, valid, ["a", "b", "c"], f; log = _ -> nothing, init = path, mix,
                          replay = nothing)
        @test Flux.trainables(n.model) == Flux.trainables(c.model)
        @test_throws ErrorException initialised(path, 4, 16, ["a", "b", "x"], Xoshiro(1))
        # M8.12: appended classes, on request only; the saved rows are kept.
        @test_throws ErrorException initialised(path, 4, 16, ["a", "b", "c", "d"], Xoshiro(1))
        @test_throws ErrorException initialised(path, 4, 16, ["a", "x", "c", "d"], Xoshiro(1); extend = true)
        grown = initialised(path, 4, 16, ["a", "b", "c", "d"], Xoshiro(1); extend = true)
        saved, _ = load_symbols(path)
        @test grown.layers[end].weight[1:3, :] == saved.layers[end].weight
        @test grown.layers[end].bias[1:3] == saved.layers[end].bias
        @test grown.layers[1].weight == saved.layers[1].weight
        @test size(grown.layers[end].weight, 1) == 4
        e = (; o..., epochs = 1, keep = "last", extend_classes = true)
        g = train_symbols(train, valid, ["a", "b", "c", "d"], e; log = _ -> nothing, init = path)
        @test size(g.model.layers[end].weight, 1) == 4
    end
    @test_throws ErrorException symbol_options(["--features", "f", "--out", "o", "--mix", "m"])
    @test_throws ErrorException symbol_options(["--features", "f", "--out", "o", "--keep", "first"])
    @test symbol_options(["--features", "f", "--out", "o", "--mix", "m", "--mix-share", "0.15"]).mix_share == 0.15f0
    @test symbol_options(["--features", "f", "--out", "o", "--init", "i", "--extend-classes", "yes"]).extend_classes
    @test_throws ErrorException symbol_options(["--features", "f", "--out", "o", "--extend-classes", "yes"])
    @test symbol_options(["--features", "f", "--out", "o", "--replay", "r", "--replay-share", "0.25"]).replay_share == 0.25f0
    @test_throws ErrorException symbol_options(["--features", "f", "--out", "o", "--replay", "r"])
    @test_throws ErrorException symbol_options(["--features", "f", "--out", "o", "--mix", "m", "--mix-share", "0.5",
                                                "--replay", "r", "--replay-share", "0.5"])
end
end
