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

# A temporary register, so the tests do not depend on data/datasets.toml.
const TEST_REGISTER = """
[[dataset]]
id = "open-math"
status = "approved"
uses = { training = "conditional", evaluation = "allowed", commercial = "allowed" }

[[dataset]]
id = "closed-math"
status = "approved"
uses = { training = "prohibited", evaluation = "allowed", commercial = "allowed" }
training_decision = { decided = "2026-12-30", reason = "test only" }
"""

@testset "Second feature directories pass the dataset register" begin
    mktempdir() do dir
        register = joinpath(dir, "datasets.toml")
        write(register, TEST_REGISTER)
        features(name, m) = (d = mkpath(joinpath(dir, name));
                             write(joinpath(d, "manifest.json"), JSON.json(m)); d)
        with(train) = Dict("features" => "inkcommons-stroke-graph", "features_version" => 1,
                           "dataset_sources" => Dict("train" => train, "valid" => []))
        source(id, split) = Dict("id" => id, "split" => split)
        check(d) = require_feature_sources(d, "--mix"; register)
        # Synthetic ink (inksynth), a bundled fixture and real ink outside the
        # held-out splits are accepted.
        @test isnothing(check(features("synthetic", with([]))))
        fixture = Dict("id" => "fixture-math-capture", "split" => "valid", "synthetic" => true)
        @test isnothing(check(features("fixture", with([fixture]))))
        @test isnothing(check(features("real", with([source("open-math", "eval-extra")]))))
        @test isnothing(check(features("chain", with([source("open-math", "train")]))))
        # Refused: a training ban, an unregistered id, held-out splits.
        @test_throws "training is prohibited" check(features("closed", with([source("closed-math", "eval-extra")])))
        @test_throws "not in the dataset register" check(features("unknown", with([source("no-such-math", "train")])))
        for split in ("valid", "test")
            @test_throws "held out" check(features("held-$split", with([source("open-math", split)])))
        end
        @test_throws "held out" check(features("mixed", with([[]; source("open-math", "eval-extra");
                                                               source("open-math", "test")])))
        # A fixture id is synthetic only when marked so.
        @test_throws "not in the dataset register" check(features("fake", with([source("fixture-x", "train")])))
        # Fail closed: no field, an unknown provenance, an incomplete entry.
        legacy = features("legacy", Dict("features" => "inkcommons-stroke-graph", "features_version" => 1))
        @test_throws "records no dataset_sources" check(legacy)
        @test_throws "math-pairs" check(legacy)
        @test_throws "unknown" check(features("null", with(nothing)))
        @test_throws "unknown" check(features("no-train", Dict("dataset_sources" => Dict("valid" => []))))
        @test_throws "no id or split" check(features("no-split", with([Dict("id" => "open-math")])))
        # The trainer refuses before it writes anything.
        main = features("main", Dict("features" => "inkcommons-stroke-graph", "features_version" => 1,
                                     "classes" => ["x"], "context_values" => 1,
                                     "pair_labels" => ["none"], "pair_values" => 1))
        out = joinpath(dir, "out")
        for flag in ("--mix", "--replay", "--extra-train")
            share = flag == "--extra-train" ? [] : [flag * "-share", "0.1"]
            @test_throws "$flag $legacy: the features manifest records no dataset_sources" stroke_main(
                ["context", "--features", main, "--out", out, flag, legacy, share...])
        end
        @test !ispath(out)
    end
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
