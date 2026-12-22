using InkCommonsML: LatexLM
using Random: Xoshiro

@testset "LaTeX language model (M8.11f)" begin
    @testset "pre-tokenizer" begin
        @test LatexLM.pretokenize("x ^ { 12 } + ab") ==
              ["x", " ^", " {", " ", "1", "2", " }", " +", " ab"]
        @test LatexLM.pretokenize("\\frac  { a }") == ["\\", "frac", " ", " {", " a", " }"]
        @test LatexLM.pretokenize("it's") == ["it", "'s"]
        @test_throws ArgumentError LatexLM.pretokenize("é")
    end

    # Every byte is a token; two merges.
    table = LatexLM.byte_table()
    vocab = Dict(string(c) => i - 1 for (i, c) in enumerate(table))
    vocab["Ġ{"] = 256
    vocab["fr"] = 257
    tok = LatexLM.Tokenizer(vocab, [("Ġ", "{"), ("f", "r")])

    @testset "byte-level BPE" begin
        ids = LatexLM.encode(tok, "\\frac { 1 }")
        @test 256 in ids && 257 in ids
        @test LatexLM.decode(tok, ids) == "\\frac { 1 }"
    end

    c = LatexLM.Config(vocab = 258, dim = 16, hidden = 24, layers = 2, heads = 4, kv_heads = 2)
    ps = LatexLM.random_params(c; seed = 3)

    @testset "causal forward" begin
        a = [1 2; 5 6; 7 8; 9 10]
        b = copy(a)
        b[4, :] .= 11
        la = LatexLM.forward(c, ps, a)
        lb = LatexLM.forward(c, ps, b)
        @test size(la) == (258, 4, 2)
        @test la[:, 1:3, :] ≈ lb[:, 1:3, :]
        @test !(la[:, 4, :] ≈ lb[:, 4, :])
    end

    @testset "training lowers the loss" begin
        p = deepcopy(ps)
        opt = LatexLM.AdamW(p)
        block = repeat([0, 5, 6, 7, 0, 5, 6, 7, 0], 1, 2)
        first = LatexLM.loss(c, p, block)
        for _ in 1:30
            gs = only(LatexLM.Flux.gradient(q -> LatexLM.loss(c, q, block), p))
            @test all(g -> g === nothing || all(isfinite, g), gs)
            LatexLM.update!(opt, p, gs; rate = 3f-3)
        end
        @test LatexLM.loss(c, p, block) < first / 2
        # Greedy sampling with the cache follows the full forward pass.
        seq = only(LatexLM.sample(c, p, 1; eos = 0, max_len = 12, temperature = 1f-6,
                                  rng = Xoshiro(1), unfinished = true))
        greedy = Int[]
        context = [0]
        for _ in 1:12
            next = argmax(LatexLM.forward(c, p, reshape(copy(context), :, 1))[:, end, 1]) - 1
            next == 0 && break
            push!(greedy, next)
            push!(context, next)
        end
        @test seq == greedy
        # Unfinished sequences are dropped by default, so sampling always ends.
        @test length(LatexLM.sample(c, ps, 3; eos = 0, max_len = 2, rng = Xoshiro(2), batch = 2)) <= 3
    end

    @testset "safetensors round trip" begin
        dir = mktempdir()
        path = joinpath(dir, "m.safetensors")
        LatexLM.save_params(path, c, ps)
        @test LatexLM.load_params(path, c) == ps
        LatexLM.save_params(path, c, ps; bf16 = true)
        back = LatexLM.load_params(path, c)
        @test all(isapprox.(back, ps; rtol = 1e-2))
    end
end
