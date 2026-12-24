import JSON, SHA
using Random: Xoshiro, shuffle

const metadata = (id = "test/synthetic", version = "1", languages = ["fr", "en"],
                  training_commit = "untrained")
const alphabet = ["é", "<blank>", " ", "a", "𝓐"]

@testset "Model export" begin
    mktempdir() do dir
        path = joinpath(dir, "test.safetensors")
        model = CtcModel(5; layers = 2, hidden = 4)
        save_model(path, model, alphabet; metadata)
        @test read(joinpath(dir, "test.alphabet.txt"), String) == "é\n<blank>\n \na\n𝓐\n"
        open(path) do io
            n = ltoh(read(io, UInt64))
            @test n % 8 == 0
            header = JSON.parse(String(read(io, n)))
            @test header["__metadata__"]["hidden"] == "4"
            @test header["1.backward.Wh"]["shape"] == [16, 4]
            @test header["head.weight"]["shape"] == [5, 8]
            @test !haskey(header["__metadata__"], "mark_order")
        end
        save_model(path, model, alphabet; metadata = merge(metadata, (mark_order = :strokes,)))
        open(path) do io
            header = JSON.parse(String(read(io, ltoh(read(io, UInt64)))))
            @test header["__metadata__"]["mark_order"] == "strokes"
        end
        @test_throws ArgumentError save_model(path, model, alphabet;
                                              metadata = merge(metadata, (mark_order = "late",)))
        for bad in (alphabet[2:end], ["a", "a", "é", " ", "<blank>"],
                    ["a", "b", "c", "d", "e"], ["a", "b", "\n", "d", "<blank>"])
            @test_throws ArgumentError save_model(path, model, bad; metadata)
        end
        @test_throws ArgumentError save_model(path, model, alphabet; metadata, config = FeatureConfig(step = 0))
        model.head.weight[1] = NaN32
        @test_throws ArgumentError save_model(path, model, alphabet; metadata)
    end
end

# Like writer.jl's fast_head arm, with a non-final blank and no real ink.
function writer_reference(model, xy, offsets, config, seed)
    rng = Xoshiro(seed)
    head = deepcopy(model.head)
    rate = 0.003f0
    opt = Flux.setup(Flux.Adam(rate), head)
    # Flux expects the blank in the last row.
    order = [1, 3, 4, 5, 2]
    steps = map(shuffle(rng, ["é a", "aa", "𝓐 éé", "a𝓐", "a a", "éé a"])) do text
        points = xy .+ 0.25f0 .* rand(rng, Float32, size(xy))
        x = model.encoder(preprocess(points, offsets; config).features)
        y = [findfirst(==(string(c)), alphabet[order])::Int for c in text]
        loss, grad = Flux.withgradient(head) do h
            Flux.Losses.ctc_loss(h(x)[order, :], y) / length(y)
        end
        Flux.update!(opt, head, only(grad))
        (; text, xy = collect(eachcol(points)), loss, logits = vec(head(x)))
    end
    return (; seed, rate, steps)
end

# Generated only in the joint checks. The manifest contains the entire synthetic
# input and reference arrays, so Rust can also check preprocessing and alignment.
function parity_fixture(dir)
    seed = 7
    model = CtcModel(length(alphabet); seed)
    rng = Xoshiro(seed + 1)
    # Exercise all bias blocks, which Flux otherwise initialises to zero.
    for p in Flux.trainables(model)
        ndims(p) == 1 && (p .= 0.0625f0 .* (rand(rng, Float32, length(p)) .- 0.5f0))
    end
    config = FeatureConfig(step = 0.08, baseline = 0.125, slant = -0.25)
    xy = Float32[0 1 2 3 4 5 7; 0 2 1 3 2 0 2]
    offsets = [0, 3, 3, 7]
    line = preprocess(xy, offsets; config)
    mkpath(dir)
    path = joinpath(dir, "model.safetensors")
    save_model(path, model, alphabet; metadata, config)
    manifest = (seed = seed, bias_seed = seed + 1, julia = string(VERSION),
                flux = string(pkgversion(Flux)), model_sha256 = bytes2hex(SHA.sha256(read(path))),
                xy = collect(eachcol(xy)), offsets = offsets, features = collect(eachcol(line.features)),
                logits = vec(logits(model, line.features)), log_probs = vec(model(line.features)),
                writers = [writer_reference(model, xy, offsets, config, s) for s in (1729, 27)])
    # M2.11: a small model widened by `widen_model` must read the same in Rust.
    small = CtcModel(length(alphabet); layers = 2, hidden = 6, seed)
    for p in Flux.trainables(small)
        ndims(p) == 1 && (p .= 0.0625f0 .* (rand(rng, Float32, length(p)) .- 0.5f0))
    end
    wide = widen_model(small, 11; seed = 211)
    save_model(joinpath(dir, "small.safetensors"), small, alphabet; metadata, config)
    save_model(joinpath(dir, "widened.safetensors"), wide, alphabet; metadata, config)
    manifest = merge(manifest, (widened = (
        small_sha256 = bytes2hex(SHA.sha256(read(joinpath(dir, "small.safetensors")))),
        model_sha256 = bytes2hex(SHA.sha256(read(joinpath(dir, "widened.safetensors")))),
        hidden = 11, small_logits = vec(logits(small, line.features)),
        logits = vec(logits(wide, line.features))),))
    write(joinpath(dir, "parity.json"), JSON.json(manifest))
    @test sum(filesize(joinpath(dir, f)) for f in ("parity.json", "model.safetensors",
                                                  "model.alphabet.txt")) < 1_000_000
end

if haskey(ENV, "INKCOMMONS_PARITY_DIR")
    @testset "Flux reference" begin
        parity_fixture(ENV["INKCOMMONS_PARITY_DIR"])
    end
end
