module TrainingTests

using Test
include("../scripts/train.jl")

module Decoding
include("../scripts/decoding.jl")
end

const RECIPE = joinpath(ROOT, "data", "synth", "recipe.toml")

@testset "Training arguments and alphabet" begin
    args = ["--corpus", "x", "--out", "y"]
    @test options(args).batch_size == 32
    @test_throws ErrorException options([args; "--epochs"; "0"])
    @test_throws ErrorException options([args; "--seed"; "2"; "--seed"; "3"])
    if isfile(INKREC)
        chars = repertoire(options(args).texts)
        @test issorted(chars) && allunique(chars)
        @test all(in(chars), "œŒéÉçÇaZ 9’'-€&")
        for (lang, count) in (("fr", 108), ("en", 73))
            seen = Set{Char}()
            for pool in ("words", "lines")
                for prompt in eachline(joinpath(ROOT, "data", "texts", "$lang-$pool.txt"))
                    union!(seen, prompt)
                end
            end
            @test length(seen) == count
            @test issubset(seen, chars)
        end
    end
end

# Six tiny profiles with no dependency on generated data or downloaded ink.
function fixture(dir)
    counts = Dict{String,Int}()
    hands = Dict("a" => "train", "b" => "valid", "c" => "test")
    id = 0
    for hand in ("a", "b", "c"), lang in LANGUAGES
        group = "$(hands[hand])/$lang"
        counts[group] = 1
        id += 1
        path = "$group/00000/$id.inkml"
        mkpath(dirname(joinpath(dir, path)))
        row = (; id, path, hand, writer = "$hand-0", unit = "word", reference_version = 1)
        write(joinpath(dir, group, "index.jsonl"), JSON.json(row) * "\n")
        truth = lang == "fr" ? "é" : "aa"
        x = lang == "fr" ? 1 : 3
        xml = """
        <ink xmlns="http://www.w3.org/2003/InkML">
          <annotation type="truth">$truth</annotation>
          <annotation type="hand">$hand</annotation>
          <annotation type="language">$lang</annotation>
          <annotation type="inkcommons-profile" encoding="application/json">{"version":1,"traceIds":[],"truthSpans":[],"recognition":null}</annotation>
          <trace>0 0, $x 1</trace><trace>0 1</trace>
        </ink>"""
        write(joinpath(dir, path), xml)
    end
    manifest = joinpath(dir, "manifest.json")
    write(manifest, JSON.json((; version = 1, counts, hands, samples = id, texts_sha256 = digest(RECIPE))))
    return JSON.parsefile(manifest)
end

function smoke(dir)
    manifest = fixture(dir)
    groups, hashes = indexes(dir, manifest)
    @test length(hashes) == 6
    manifest["hands"]["a"] = "test"
    @test_throws ErrorException indexes(dir, manifest)

    xml = read(groups["train"][1].path, String)
    doc = read_inkml(xml)
    @test doc.truth == "é" && doc.hand == "a" && doc.language == "fr"
    @test doc.xy == Float32[0 1 0; 0 1 1]
    @test doc.offsets == [0, 2, 3]
    @test_throws ArgumentError read_inkml("<ink/>")
    @test_throws ArgumentError read_inkml(replace(xml, "truth\"" => "other\""))

    chars = ['é', 'a']
    config = FeatureConfig(step = 0.5)
    classes = Dict('é' => 1, 'a' => 2)
    samples = load_samples(groups["train"], config, classes)
    model = CtcModel(3; layers = 1, hidden = 8, seed = 41)
    model.head.bias[1] = 1f0
    batch = pack(samples)
    @test frames(samples[1]) < frames(samples[2])
    expected = sum(ctc_loss(model, s.features, s.labels) / length(s.labels) for s in samples) / 2
    @test batch_loss(model, batch...) ≈ expected
    opt = Flux.setup(Flux.OptimiserChain(Flux.ClipNorm(1f0), Flux.Adam(0.01f0)), model)
    rng = Xoshiro(7)
    for _ in 1:2
        @test isfinite(train_epoch!(model, opt, samples, 2, rng))
    end
    @test batch_loss(model, batch...) < expected

    metadata = (id = "test/trained", version = "1", languages = LANGUAGES,
                training_commit = "test")
    weights = joinpath(dir, "model.safetensors")
    save_model(weights, model, ["é", "a", "<blank>"]; metadata, config)
    valid = load_samples(groups["valid"], config, classes)
    path = joinpath(dir, "valid.tsv")
    predictions(model, valid, chars, path)
    @test occursin("é", read(path, String))
    if isfile(INKREC) || get(ENV, "INKCOMMONS_REQUIRE_PREPROCESS", "0") == "1"
        out = joinpath(dir, "rust")
        run(`$INKREC batch $weights $dir valid $out`)
        hyps, refs = joinpath(out, "hyps.tsv"), joinpath(out, "refs.tsv")
        @test read(hyps) == read(path)
        @test read(joinpath(out, "en", "word", "refs.tsv"), String) == "4\taa\n"
        @test validation_cer(INKREC, refs, hyps) == 2/3
        @test JSON.parsefile(joinpath(out, "run.json"))["model_sha256"] == digest(weights)

        @testset "Validation selection and frozen decoding" begin
            lm = joinpath(dir, "lm")
            run(`$INKREC build-lm $RECIPE $lm`)
            experiment = joinpath(dir, "comparison")
            args = (weights, dir, lm, experiment)
            Decoding.main("valid", args...)
            @test !isdir(joinpath(experiment, "test"))
            selection = JSON.parsefile(joinpath(experiment, "selection.json"))
            @test length(selection["edits"]) == 29
            @test length(selection["selected"]) == 4
            Decoding.main("test", args...)
            @test sort(selection["selected"]) == readdir(joinpath(experiment, "test"))
            for name in selection["selected"]
                result(split) = JSON.parsefile(joinpath(experiment, split, name, "run.json"))
                @test result("valid")["flags"] == result("test")["flags"]
                @test result("valid")["resource_sha256"] == result("test")["resource_sha256"]
            end
        end
    end
end

if isfile(InkCommonsML.preprocess_library())
    @testset "Two minibatches and Rust decoding" begin
        mktempdir(smoke)
    end
end

end
