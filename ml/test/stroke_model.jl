module StrokeModelTests
using Test
include("../scripts/stroke_model.jl")

@testset "Stroke model metrics" begin
    classes = ["none", "merge", "Right"]
    # Columns predict none, merge, merge, Right.
    logits = Float32[3 0 0 0; 0 2 2 0; 0 1 1 5]
    y = [1, 2, 1, 3]
    p = precision_counts(logits, y, classes)
    @test p == Dict("none" => [1, 1], "merge" => [2, 1], "Right" => [1, 1])
    m = merge_scores(logits, y, classes)
    @test (m.precision, m.recall, m.pairs, m.merges) == (0.5, 1.0, 4, 1)
    @test isnothing(merge_scores(logits, y, ["a", "b", "c"]))
    @test_throws ErrorException stroke_main(["edges", "--features", "f", "--out", "o"])
end
end
