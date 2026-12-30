module WriterFinetuneTests
using Test
include("../scripts/writer_finetune.jl")

@testset "Writer fine-tune options" begin
    args = ["--base", "b", "--writer", "w", "--out", "o", "--writer-ink", "own"]
    opts = finetune_options(args)
    @test (opts.copies, opts.epochs, opts.freeze, opts.synth_fr, opts.extra_fr) == (8, 8, 0, 0, 0)
    @test finetune_options([args; "--rate"; "0.001"; "--freeze"; "2"]).freeze == 2
    @test_throws ErrorException finetune_options(args[1:4])
    # Volunteer words never train: the dataset register refuses them.
    @test_throws ErrorException finetune_options(args[1:6])
    @test occursin("inkcommons-volunteer-words-v1", something(training_refusal(WORDS_DATASET), ""))
    @test_throws ErrorException finetune_options([args[1:6]; "--writer-ink"; "volunteer"])
    @test_throws ErrorException finetune_options([args[1:6]; "--writer-ink"; "other"])
    @test isnothing(finetune_options(["--base", "b", "--out", "o"]).writer)
    @test_throws ErrorException finetune_options(["--base", "b", "--out", "o", "--train", "t"])
    @test_throws ErrorException finetune_options([args; "--epochs"; "0"])
    @test_throws ErrorException finetune_options([args; "--copies"; "-1"])
    @test_throws ErrorException finetune_options([args; "--synth-fr"; "5"])
    @test_throws ErrorException finetune_options([args; "--extra-fr"; "5"])
    @test_throws ErrorException finetune_options([args; "--synth"; "c"; "--extra"; "c"])
    @test_throws ErrorException finetune_options([args; "--seed"; "1"; "--seed"; "2"])
    @test_throws ErrorException finetune_options([args; "--unknown"; "1"])
    @test finetune_options([args; "--keep-epochs"; "1"; "--numeric"; "n"; "--numeric-fr"; "3"]).numeric_fr == 3
    @test_throws ErrorException finetune_options([args; "--keep-epochs"; "2"])
    @test_throws ErrorException finetune_options([args; "--numeric-en"; "5"])
    @test_throws ErrorException finetune_options([args; "--synth"; "c"; "--numeric"; "c"])
end

@testset "The dataset register gates training corpora" begin
    @test isnothing(training_refusal("plucoll"))
    @test isnothing(training_refusal("inkcommons-synthetic"))
    @test !isnothing(training_refusal("no-such-dataset"))
    @test occursin("2026-12-24", training_refusal(WORDS_DATASET))
    @test_throws ErrorException require_training(WORDS_DATASET)
    words = Dict("version" => 1, "converter" => "inkcorpus", "sources" => [Dict("id" => WORDS_DATASET)])
    @test_throws ErrorException require_training_sources(words)
    @test_throws ErrorException indexes(mktempdir(), words)
    corpus(ids...) = Dict("converter" => "inkcorpus", "sources" => [Dict("id" => id) for id in ids])
    @test isnothing(require_training_sources(corpus("plucoll")))
    # One refused source (rejected, or prohibited by decision) refuses the corpus.
    @test_throws ErrorException require_training_sources(corpus("plucoll", "iam-ondb"))
    @test_throws ErrorException require_training_sources(corpus("plucoll", WORDS_DATASET))
    # Volunteer maths trains under a per-session condition (eval-extra sessions
    # with training ticked, decided 2026-12-30): the id passes the register, but
    # a whole corpus never does.
    @test isnothing(training_refusal(MATH_DATASET))
    math = only(filter(e -> e["id"] == MATH_DATASET, TOML.parsefile(REGISTER)["dataset"]))
    @test math["uses"]["training"] == "conditional"
    @test occursin("eval-extra", math["notes"]) && occursin("2026-12-30", math["notes"])
    @test_throws ErrorException require_training_sources(corpus(MATH_DATASET))
    @test_throws ErrorException require_training_sources(corpus("plucoll", MATH_DATASET))
    @test_throws ErrorException indexes(mktempdir(), Dict("version" => 1, "converter" => "inkcorpus",
                                                         "sources" => [Dict("id" => MATH_DATASET)]))
    # Rejected entries stay refused.
    @test occursin("rejected", something(training_refusal("ibm-ub-1"), ""))
    @test occursin("rejected", something(training_refusal("ibm-ub-2"), ""))
    # inksynth manifests list prompt sources, not datasets.
    synth = Dict("version" => 1, "sources" => [Dict("id" => "inkcommons-fr")])
    @test isnothing(require_training_sources(synth))
    fixture = Dict("id" => "fixture-unipen", "synthetic" => true)
    @test isnothing(require_training_sources(Dict("converter" => "inkcorpus", "sources" => [fixture])))
end

@testset "Writer ink augmentation" begin
    xy = Float32[0 1 2 3 4 5 5 5; 0 1 0 1 0 1 2 3]
    offsets = [0, 6, 8]
    a = augment_ink(Xoshiro(3), xy, offsets)
    @test a == augment_ink(Xoshiro(3), xy, offsets)
    @test a != augment_ink(Xoshiro(4), xy, offsets)
    new, off = a
    @test length(off) == length(offsets) && first(off) == 0 && last(off) == size(new, 2)
    @test all(diff(off) .>= 2) && all(isfinite, new)
    @test xy == Float32[0 1 2 3 4 5 5 5; 0 1 0 1 0 1 2 3]
    @test augment_ink(Xoshiro(3), xy, offsets; strength = 0) == (xy, offsets)
    @test size(first(augment_ink(Xoshiro(3), zeros(Float32, 2, 0), [0])), 2) == 0
    # Scale stays within ±15 % × ±10 % aspect and the shear, before jitter.
    spans = [maximum(first(augment_ink(Xoshiro(s), xy, offsets; strength = 0.5f0))[1, :]) -
             minimum(first(augment_ink(Xoshiro(s), xy, offsets; strength = 0.5f0))[1, :]) for s in 1:50]
    @test all(3.5 .< spans .< 6.5)
end

@testset "Replay draws a fixed count per language" begin
    entries = [Entry(i, "p$i", isodd(i) ? "fr" : "en", "h") for i in 1:20]
    picked = replay_draw(entries, Dict("fr" => 3, "en" => 2), Xoshiro(1))
    @test picked == replay_draw(entries, Dict("fr" => 3, "en" => 2), Xoshiro(1))
    @test count(e -> e.language == "fr", picked) == 3 && length(picked) == 5 && allunique(picked)
    @test isempty(replay_draw(entries, Dict{String,Int}(), Xoshiro(1)))
    @test_throws ErrorException replay_draw(entries, Dict("fr" => 11), Xoshiro(1))
end

@testset "Writer fine-tune on synthetic fixtures" begin
    if !isfile(InkCommonsML.preprocess_library())
        @info "Skipping fine-tune run. Build inkcommons-preprocess-ffi in release mode."
        @test_skip false
    else
        mktempdir() do dir
            fixtures = joinpath(ROOT, "eval", "fixtures")
            writer = mkdir(joinpath(dir, "writer"))
            names = ["connected-ete", "ecole-bonjour", "everyday-hello-world"]
            truths = String[]
            open(joinpath(writer, "refs.tsv"), "w") do io
                for (i, name) in enumerate(names)
                    xml = read(joinpath(fixtures, "$name.inkml"), String)
                    push!(truths, read_inkml(xml).truth)
                    write(joinpath(writer, "w$i.inkml"), xml)
                    println(io, "w$i\t", truths[end])
                end
            end
            chars = sort!(unique(join(truths)))
            alphabet = [string.(chars); "<blank>"]
            base = mkdir(joinpath(dir, "base"))
            model = CtcModel(length(alphabet); layers = 1, hidden = 4, seed = 1)
            metadata = (; id = "test/base", version = "1", languages = ["fr", "en"],
                        training_commit = "test")
            config = FeatureConfig(step = 0.15f0)
            save_model(joinpath(base, "model.safetensors"), model, alphabet; metadata, config)
            before = read(joinpath(base, "model.safetensors"))
            write(joinpath(dir, "train.txt"), "w1\nw3\n")
            out = joinpath(dir, "out")
            opts = finetune_options(["--base", base, "--writer", writer, "--writer-ink", "own", "--out", out,
                                     "--train", joinpath(dir, "train.txt"), "--epochs", "2",
                                     "--copies", "1", "--rate", "0.01", "--batch-size", "2"])
            tuned = redirect_stdout(devnull) do
                finetune(opts)
            end
            @test read(joinpath(base, "model.safetensors")) == before
            @test read(joinpath(out, "model.alphabet.txt")) == read(joinpath(base, "model.alphabet.txt"))
            restored = CtcModel(length(alphabet); layers = 1, hidden = 4, seed = 2)
            restore!(restored, joinpath(out, "model.safetensors"))
            @test Flux.trainables(restored) == Flux.trainables(tuned)
            @test Flux.trainables(restored) != Flux.trainables(model)
            run = JSON.parsefile(joinpath(out, "run.json"))
            @test length(run["history"]) == 2 && run["settings"]["writer_words"] == 2
            @test all(h -> h["writer_samples"] == 4, run["history"])
            @test_throws Exception finetune(opts) # never overwrite an output
            frozen = finetune_options(["--base", base, "--writer", writer, "--writer-ink", "own", "--out", joinpath(dir, "f"),
                                       "--epochs", "1", "--copies", "0", "--freeze", "1"])
            head_only = redirect_stdout(devnull) do
                finetune(frozen)
            end
            @test Flux.trainables(head_only.encoder) == Flux.trainables(model.encoder)
            @test head_only.head.weight != model.head.weight
            write(joinpath(writer, "refs.tsv"), "w1\tŒ\n")
            bad = finetune_options(["--base", base, "--writer", writer, "--writer-ink", "own", "--out", joinpath(dir, "x")])
            @test_throws ErrorException finetune(bad)
            replay_only = finetune_options(["--base", base, "--out", joinpath(dir, "y")])
            @test_throws ErrorException finetune(replay_only) # no writer and no replay
        end
    end
end
end
