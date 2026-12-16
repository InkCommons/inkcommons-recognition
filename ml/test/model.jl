import Flux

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
