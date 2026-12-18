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

# Generated only in the joint checks: a symbol-mlp-v1 file with non-zero
# biases, inputs and Flux logits, read by crates/recognizer/tests/parity.rs.
module SymbolMlpParity
using Test
include("../scripts/symbols.jl")

function symbol_mlp_fixture(dir)
    rng = Xoshiro(11)
    model = symbol_model(10, 16, 5, rng)
    for p in Flux.trainables(model)
        ndims(p) == 1 && (p .= 0.25f0 .* (rand(rng, Float32, length(p)) .- 0.5f0))
    end
    x = randn(rng, Float32, 10, 6)
    mkpath(dir)
    path = joinpath(dir, "symbol-mlp.safetensors")
    save_symbols(path, model, ["a", "b", "\\alpha", "-Right", "x"];
                 metadata = (features = "parity", features_version = "1"))
    write(joinpath(dir, "symbol-mlp.json"),
          JSON.json((; model_sha256 = digest(path), inputs = collect(eachcol(x)),
                     logits = collect(eachcol(scores(model, x))))))
    @test filesize(path) < 10_000
end

if haskey(ENV, "INKCOMMONS_PARITY_DIR")
    @testset "symbol-mlp-v1 reference" begin
        symbol_mlp_fixture(ENV["INKCOMMONS_PARITY_DIR"])
    end
end
end
