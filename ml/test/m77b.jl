module M77bTests
using Test
include("../scripts/m77b.jl")

@testset "Dilated windows" begin
    rng = Xoshiro(3)
    x = randn(rng, Float32, 5, 11)
    ranges = [1:2, 3:11]
    # Dilation one is the M7.4 window.
    @test dwindows(x, ranges, 1) == windows(x, ranges)
    @test dscatter(randn(rng, Float32, 15, 11), ranges, 1) isa Matrix{Float32}
    for d in (1, 2, 4, 9)
        a = dwindows(x, ranges, d)
        # Lines do not mix: each line equals its own window.
        @test a[:, 3:11] == dwindows(x[:, 3:11], [1:9], d)
        for r in ranges, t in r
            column(s) = s in r ? x[:, s] : zeros(Float32, 5)
            @test a[:, t] == [column(t - d); x[:, t]; column(t + d)]
        end
        g = randn(rng, Float32, size(a))
        @test dot(g, a) ≈ dot(dscatter(g, ranges, d), x) atol = 1e-4
    end
end

@testset "strip-ctc-v2 gradients, folding and clipping" begin
    rng = Xoshiro(7)
    alphabet = ["a", "é", " ", "<blank>"]
    net = network_v2(rng, length(alphabet); channels = 6, dilations = [1, 2, 4])
    @test net.biases[end][end] == 4f0
    batch = [(rand(rng, Float32, 64, 13), [1, 1, 2]), (rand(rng, Float32, 64, 9), [3])]
    # Central differences of the loss with frozen running statistics.
    loss(n) = first(gradients_v2(deepcopy(n), batch))
    _, (dw, db) = gradients_v2(deepcopy(net), batch)
    for (i, j) in ((1, 5), (2, 17), (4, 3))
        h = 1f-2
        plus, minus = deepcopy(net), deepcopy(net)
        plus.weights[i][j] += h
        minus.weights[i][j] -= h
        @test (loss(plus) - loss(minus)) / 2h ≈ dw[i][j] rtol = 0.05 atol = 2e-3
    end
    plus, minus = deepcopy(net), deepcopy(net)
    plus.biases[end][2] += 1f-2
    minus.biases[end][2] -= 1f-2
    @test (loss(plus) - loss(minus)) / 2f-2 ≈ db[end][2] rtol = 0.05 atol = 2e-3

    # Folded inference equals the normalised network with running stats.
    for (p, g) in zip((net.weights..., net.biases...), (dw..., db...))
        p .-= 0.01f0 .* g
    end
    gradients_v2(net, batch)  # move the running statistics
    model = folded_v2(net)
    x = batch[1][1]
    z = x
    for (w, b, (μ, v), d) in zip(net.weights, net.biases, net.stats, net.dilations)
        z = max.(0f0, (w * dwindows(z, [1:13], d) .- μ) ./ sqrt.(v .+ 1f-5) .+ b)
    end
    scores = net.weights[end] * z .+ net.biases[end]
    @test predict_v2(model, x) ≈ scores atol = 1e-5

    grads = ([ones(Float32, 3)], [fill(2f0, 2)])
    @test clip!(grads, 1.0) ≈ sqrt(3 + 8)
    @test sqrt(sum(abs2, grads[1][1]) + sum(abs2, grads[2][1])) ≈ 1 atol = 1e-6
    @test rate_at([Dict("until" => 2, "value" => 0.3), Dict("until" => 4, "value" => 0.1)], 3) == 0.1f0
    @test_throws ErrorException rate_at([Dict("until" => 2, "value" => 0.3)], 3)
    per_view = ["plucoll-en" => 1.8, "tablet-fr" => 0.3, "tablet-en" => 0.4]
    @test selection_score(per_view, nothing) ≈ 2.5 / 3
    @test selection_score(per_view, "plucoll-en") == 1.8
    @test_throws KeyError selection_score(per_view, "missing")
end

@testset "strip-ctc-v2 export" begin
    rng = Xoshiro(77)
    alphabet = ["a", "é", " ", "<blank>"]
    net = network_v2(rng, length(alphabet))
    batch = [(rand(rng, Float32, 64, 40), [1, 2, 3, 1])]
    _, (dw, db) = gradients_v2(net, batch)
    for (p, g) in zip((net.weights..., net.biases...), (dw..., db...))
        p .-= 0.01f0 .* g
    end
    model = folded_v2(net)
    x = rand(rng, Float32, 64, 40)
    scores = predict_v2(model, x)
    @test sum(length, model[1]) + sum(length, model[2]) == 96 * 192 + 5 * 96 * 288 + 6 * 96 + 4 * 96 + 4
    mktempdir() do tmp
        dir = get(ENV, "INKCOMMONS_PARITY_DIR", tmp)
        mkpath(dir)
        path = joinpath(dir, "offline-v2.safetensors")
        export_v2(path, model, alphabet, "test", 1)
        @test isfile(joinpath(dir, "offline-v2.alphabet.txt"))
        manifest = (; julia = string(VERSION), model_sha256 = digest(path),
                     features = collect(eachcol(x)), logits = vec(scores))
        write(joinpath(dir, "offline-v2.json"), JSON.json(manifest))
    end
    @test_throws ErrorException export_v2("unused", (model[1], model[2], [1, 1, 1, 1, 1, 1]),
                                          alphabet, "test", 1)
end
end

module M77bSelectTests
using Test
include("../scripts/m77b_select.jl")

# One fuse-score table per view: cer per system as (errors, chars) and
# oracle counts, at 100 samples per group.
function fake(dir, view, groups; online, offline, fused, oracles)
    mkpath(joinpath(dir, "4", view))
    rows = ["group\tsystem\tsamples\tchar_errors\tchars\tcer\tword_errors\twords\twer\texact\ttop4\toracle"]
    for g in groups, (system, errors, oracle) in zip(("online", "offline", "fused"),
                                                     (online, offline, fused), oracles)
        push!(rows, "$g\t$system\t100\t$errors\t1000\t0\t0\t0\t0\t0\t0\t$oracle")
    end
    write(joinpath(dir, "4", view, "score.tsv"), join(rows, "\n") * "\n\ngroup\tcategory\n")
end

function scenario(dir; plucoll_offline, union, fused, tablet_offline = 50, synth_fused = 20)
    fake(dir, "plucoll", ["valid/en"]; online = 170, offline = plucoll_offline, fused,
         oracles = (50, 10, union))
    fake(dir, "tablet", ["valid/fr", "valid/en"]; online = 20, offline = tablet_offline,
         fused = synth_fused, oracles = (80, 60, 80))
    for view in ("letter", "special")
        fake(dir, view, ["valid/fr", "valid/en"]; online = 20, offline = 300, fused = synth_fused,
             oracles = (80, 10, 80))
    end
    write(joinpath(dir, "grid-4.tsv"), "lambda\tlm_weight\tweighted_cer\n" *
          "selected\tlambda=0.1\tlm_weight=0.35\tweighted_cer=0.170000\n")
end

@testset "M7.7b frozen gates" begin
    mktempdir() do d
        scenario(d; plucoll_offline = 360, union = 60, fused = 170)
        r = gates(d)
        @test r.selection.lambda == 0.1 && !r.g1.plucoll && r.decision == "stop-g1"
    end
    mktempdir() do d
        # Competent, but union oracle +1 point and fused CER only 0.4 point better.
        scenario(d; plucoll_offline = 300, union = 51, fused = 166)
        r = gates(d)
        @test r.G1 && !r.g2a && !r.g2b && r.decision == "stop-g2"
    end
    mktempdir() do d
        scenario(d; plucoll_offline = 350, union = 52, fused = 170)
        r = gates(d)
        @test r.G1 && r.g2a && r.decision == "test"
    end
    mktempdir() do d
        # Fused 0.5 point better on PluColl, but a synthetic view 0.2 worse.
        scenario(d; plucoll_offline = 300, union = 50, fused = 165, synth_fused = 22)
        r = gates(d)
        @test !r.g2b && r.decision == "stop-g2"
        out = joinpath(d, "gates.json")
        write(out, JSON.json(r, 2))
        @test JSON.parsefile(out)["decision"] == "stop-g2"
    end
    mktempdir() do d
        scenario(d; plucoll_offline = 300, union = 50, fused = 165, synth_fused = 21)
        @test gates(d).g2b
        scenario(d; plucoll_offline = 300, union = 50, fused = 165, tablet_offline = 101)
        @test !gates(d).G1
    end
end
end

module M77dSelectTests
using Test
include("../scripts/m77d_select.jl")

function fake(dir, view, groups; online, offline, fused, oracles)
    mkpath(joinpath(dir, "4", view))
    rows = ["group\tsystem\tsamples\tchar_errors\tchars\tcer\tword_errors\twords\twer\texact\ttop4\toracle"]
    for g in groups, (system, errors, oracle) in zip(("online", "offline", "fused"),
                                                     (online, offline, fused), oracles)
        push!(rows, "$g\t$system\t100\t$errors\t1000\t0\t0\t0\t0\t0\t0\t$oracle")
    end
    write(joinpath(dir, "4", view, "score.tsv"), join(rows, "\n") * "\n\ngroup\tcategory\n")
end

function seed(dir; union, fused, synth_fused = 20, plucoll_offline = 384)
    fake(dir, "plucoll", ["valid/en"]; online = 182, offline = plucoll_offline, fused,
         oracles = (49, 12, union))
    for view in ("tablet", "letter", "special")
        fake(dir, view, ["valid/fr", "valid/en"]; online = 20, offline = 120, fused = synth_fused,
             oracles = (80, 60, 82))
    end
    write(joinpath(dir, "grid-4.tsv"), "lambda\tlm_weight\tweighted_cer\n" *
          "selected\tlambda=0.5\tlm_weight=0.2\tweighted_cer=0.084\n")
end

@testset "M7.7d three-seed acceptance" begin
    mktempdir() do root
        # G1 fails on every seed (reported only), G2a and G2b hold on each.
        for s in SEEDS
            seed(joinpath(root, s); union = 52, fused = 156)
        end
        r = decide(root)
        @test r.accept && r.decision == "test"
        @test all(!r.per_seed[s].G1_reported for s in SEEDS)
        @test r.mean_plucoll.fused_cer ≈ 15.6
        # One seed misses G2b on PluColl (only -0.4 point): stop, even though
        # the mean over seeds would still pass.
        rm(joinpath(root, "27"); recursive = true)
        seed(joinpath(root, "27"); union = 52, fused = 178)
        r = decide(root)
        @test !r.per_seed["27"].g2b && r.per_seed["27"].g2a
        @test r.mean_plucoll.fused_cer <= r.mean_plucoll.online_cer - 0.5
        @test !r.accept && r.decision == "stop"
        # G2a alone is no longer enough (it was in M7.7b).
        rm(joinpath(root, "27"); recursive = true)
        seed(joinpath(root, "27"); union = 52, fused = 182)
        @test decide(root).decision == "stop"
        # A synthetic view worse by more than 0.1 point fails G2b.
        rm(joinpath(root, "17"); recursive = true)
        seed(joinpath(root, "17"); union = 52, fused = 156, synth_fused = 22)
        @test !decide(root).per_seed["17"].g2b
    end
end
end
