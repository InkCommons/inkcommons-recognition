import Flux
using Random: Xoshiro

@testset "BiLSTM and CTC training" begin
    model = CtcModel(3; hidden = 8, layers = 1, seed = 42)
    # Opposite directions and both orders of two consecutive movements.
    examples = [
        ([1, 1, 1, 1], [1], "a"),
        ([-1, -1, -1, -1], [2], "b"),
        ([1, 1, -1, -1], [1, 2], "ab"),
        ([-1, -1, 1, 1], [2, 1], "ba"),
    ]
    line(dx) = Float32[0 dx[1] dx[2] dx[3] dx[4]; 0 0 0 0 0; 1 0 0 0 0]
    x = line(first(examples)[1])
    @test size(model(x)) == (3, 5)
    @test all(isapprox.(sum(exp.(model(x)); dims = 1), 1f0))
    @test ctc_loss(model, x, Int[]) ≈ -sum(model(x)[3, :])
    @test ctc_loss(model, x[:, 1:1], [3]; blank = 2) ≈ -model(x[:, 1:1])[3, 1]
    @test_throws ArgumentError ctc_loss(model, x, [3])
    @test_throws ArgumentError ctc_loss(model, x[:, 1:2], [1, 1])
    @test_throws DimensionMismatch model(zeros(Float32, 2, 5))

    opt = Flux.setup(Flux.Adam(0.03f0), model)
    initial = copy(model.encoder[1].backward.cell.Wh)
    for _ in 1:30, (dx, target, _) in examples
        features = line(dx)
        grad = Flux.gradient(m -> ctc_loss(m, features, target), model)
        Flux.update!(opt, model, grad[1])
    end
    @test model.encoder[1].backward.cell.Wh != initial
    for (dx, target, word) in examples
        @test ctc_loss(model, line(dx), target) < 0.1
        @test ctc_greedy_decode(model(line(dx)), ['a', 'b', '_']; blank = 3) == word
    end
end

@testset "Function-preserving widening" begin
    model = CtcModel(5; layers = 3, hidden = 4, seed = 3)
    rng = Xoshiro(5)
    # Non-zero biases exercise every gate block.
    for p in Flux.trainables(model)
        ndims(p) == 1 && (p .= 0.25f0 .* (rand(rng, Float32, length(p)) .- 0.5f0))
    end
    wide = widen_model(model, 9; seed = 1)
    @test size(wide.encoder[1].forward.cell.Wh) == (36, 9)
    @test size(wide.encoder[2].backward.cell.Wi) == (36, 18)
    @test size(wide.head.weight) == (5, 18)
    for frames in (1, 7, 40)
        x = randn(rng, Float32, 3, frames)
        @test maximum(abs.(wide(x) .- model(x))) <= 1f-5
    end
    # New units feed nothing yet, but they are not dead: their inputs are set.
    @test all(iszero, wide.head.weight[:, [5:9; 14:18]])
    @test !all(iszero, wide.encoder[2].forward.cell.Wi[5:9, :])
    @test widen_model(model, 9; seed = 1).encoder[3].forward.cell.Wh == wide.encoder[3].forward.cell.Wh
    @test widen_model(model, 9; seed = 2).encoder[3].forward.cell.Wh != wide.encoder[3].forward.cell.Wh
    @test_throws ArgumentError widen_model(model, 4)

    # M2.11 W128: the M2.9 shape widened to 128 units fits the 4 MiB budget.
    base = CtcModel(133; layers = 3, hidden = 64)
    big = widen_model(base, 128)
    @test sum(length, Flux.trainables(base)) == 249_605
    @test sum(length, Flux.trainables(big)) == 957_829
    alphabet = ["<blank>"; [string(Char(0x100 + k)) for k in 1:132]]
    mktempdir() do dir
        path = joinpath(dir, "wide.safetensors")
        save_model(path, big, alphabet; metadata = (id = "test/wide", version = "1",
            languages = ["en"], training_commit = "untrained"))
        @test filesize(path) <= 4 * 2^20
    end
end
