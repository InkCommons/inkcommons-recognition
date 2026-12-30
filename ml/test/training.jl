module TrainingTests

using Test
include("../scripts/plucoll.jl")
include("../scripts/plucoll_scores.jl")

@testset "NLUK character errors" begin
    @test edits("abc", "  a  c ") == [1, 0, 0]
    @test edits("abc", "ac") == [0, 1, 0]
    @test edits("abc", "ab c") == [0, 0, 1]
    @test edits("abc", "") == [0, 3, 0]
end

module Decoding
include("../scripts/retention_scores.jl")
end

@testset "Retention validation limits, pooling and ties" begin
    row(real, fr, en, w=2) = [[10, c, 100, w, 10] for c in (real, fr, en)]
    repeat_row(r) = Dict(s => r for s in Decoding.SEEDS)
    results = Dict("mixed" => repeat_row(row(20,5,4)),
                   "real loss" => repeat_row(row(22,0,0)),
                   "fr loss" => repeat_row(row(10,6,0)),
                   "en loss" => repeat_row(row(10,0,5)),
                   "boundary" => repeat_row(row(21,3,3)),
                   "better wer" => repeat_row(row(21,3,3,1)))
    names = ["mixed","real loss","fr loss","en loss","boundary","better wer"]
    chosen = Decoding.choose_retention(results, names)
    @test chosen.eligible == ["mixed","boundary","better wer"]
    @test (chosen.arm, chosen.seed) == ("better wer","7")
    results["boundary"]["17"] = row(21,3,3,1)
    results["boundary"]["27"] = row(19,3,3)
    @test Decoding.choose_retention(results, names).seed == "27"
    results["boundary"]["7"] = row(25,3,3)
    @test Decoding.choose_retention(results, names).arm == "better wer"
    @test Decoding.choose_retention(results, names[1:4]).arm == "mixed"
end

@testset "Full model validation selection" begin
    counts(c, w) = [10, c, 100, w, 10]
    reference = counts(3, 3)
    rows = Dict("beam" => fill(reference, 3),
                "regression" => [counts(0, 0), reference, counts(2, 4)],
                "ok" => [counts(2, 3), reference, reference],
                "tie" => [counts(2, 2), reference, reference])
    @test Decoding.choose(rows, ["beam", "regression"]) == "beam"
    @test Decoding.choose(rows, ["regression", "ok", "tie"]) == "tie"
    @test Decoding.choose(rows, ["beam", "ok"]) == "ok"
    @test length(Decoding.full_grid("lm")) == 8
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
    @test isnothing(doc.direction)
    @test doc.xy == Float32[0 1 0; 0 1 1]
    @test doc.offsets == [0, 2, 3]
    @test_throws ArgumentError read_inkml("<ink/>")
    @test_throws ArgumentError read_inkml(replace(xml, "truth\"" => "other\""))
    # ADR 0040: each token reads back, the ink does not change, and a repeated
    # or unknown document-level direction is refused.
    language = "<annotation type=\"language\">"
    directed(tokens...) = replace(xml, language => join(("<annotation type=\"direction\">$t</annotation>" for t in tokens)) * language)
    for token in InkCommonsML.INKML_DIRECTIONS
        other = read_inkml(directed(token))
        @test other.direction == token
        @test other.xy == doc.xy && other.offsets == doc.offsets && other.truth == doc.truth
    end
    @test_throws ArgumentError read_inkml(directed("rtl", "rtl"))
    @test_throws ArgumentError read_inkml(directed("ltr", "rtl"))
    @test_throws ArgumentError read_inkml(directed("vertical"))
    @test_throws ArgumentError read_inkml(directed("RTL"))
    @test doc.version == 1 && isempty(doc.groups)
    # Profile v2 (ADR 0040): group values for their strokes, same ordinals.
    examples = joinpath(@__DIR__, "../../schema/examples/inkml-profile.v2")
    v2 = read(joinpath(examples, "valid/groups.inkml"), String)
    grouped = read_inkml(v2)
    @test grouped.version == 2
    @test grouped.truth == "hi سلام ようこそ" && grouped.direction == "ltr"
    @test [(g.id, g.strokes.start, g.strokes.stop) for g in grouped.groups] ==
          [("salam", 2, 4), ("welcome", 4, 6), ("ko", 4, 5)]
    stroke_value(key, s) = InkCommonsML.inkml_group_value(grouped.groups, key, s, getfield(grouped, key))
    @test [stroke_value(:direction, s) for s in 0:5] ==
          ["ltr", "ltr", "rtl", "rtl", "vertical-rl", "vertical-rl"]
    @test [stroke_value(:truth, s) for s in (0, 2, 4, 5)] == [grouped.truth, "سلام", "こ", "ようこそ"]
    @test isnothing(grouped.groups[3].language) && grouped.groups[2].source == "synthetic example, second hand"
    @test length(grouped.offsets) == 7
    flat = read_inkml(replace(v2, "\"version\": 2" => "\"version\": 1"))
    @test flat.version == 1 && isempty(flat.groups)
    @test flat.xy == grouped.xy && flat.offsets == grouped.offsets
    for name in readdir(joinpath(examples, "invalid"))
        @test_throws ArgumentError read_inkml(read(joinpath(examples, "invalid", name), String))
    end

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
    restored = CtcModel(3; layers = 1, hidden = 8, seed = 42)
    restore!(restored, weights)
    @test Flux.trainables(restored) == Flux.trainables(model)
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
        @testset "NLUK uses English decoding and flips Y only in memory" begin
            manifest = fixture(dir)
            manifest["converter"] = "inkcorpus"
            manifest["sources"] = [Dict("id" => "plucoll", "protocol" => Dict("id" => "nluk-v1"))]
            manifest["config"] = Dict("y_axis" => "up")
            for split in ("train", "valid", "test")
                delete!(manifest["counts"], "$split/fr")
            end
            manifest["counts"]["test/nl"] = 1
            manifest["samples"] = 4
            write(joinpath(dir, "manifest.json"), JSON.json(manifest))
            nl = joinpath(dir, "test", "nl")
            mkpath(joinpath(nl, "00000"))
            write(joinpath(nl, "index.jsonl"), replace(read(joinpath(dir, "test", "fr",
                  "index.jsonl"), String), "test/fr" => "test/nl"))
            path = joinpath(nl, "00000", "5.inkml")
            original = replace(read(groups["test"][1].path, String), ">fr<" => ">nl<")
            write(path, original)
            real_groups, _ = indexes(dir, manifest; nluk = true)
            test = load_samples(real_groups["test"], config, classes; y_up = true)
            flipped = preprocess([0 1 0; 0 -1 -1], [0, 2, 3]; config)
            @test test[2].features == flipped.features
            predictions(restored, test, chars, path * ".tsv")
            batch = joinpath(dir, "nluk")
            run(`$INKREC batch $weights $dir test $batch`)
            @test read(joinpath(batch, "hyps.tsv")) == read(path * ".tsv")
            @test read(path, String) == original
            @test JSON.parsefile(joinpath(batch, "run.json"))["decoder_languages"]["nl"] == "en"
        end
    end
end

if isfile(InkCommonsML.preprocess_library())
    @testset "Two minibatches and Rust decoding" begin
        mktempdir(smoke)
    end
end

end
