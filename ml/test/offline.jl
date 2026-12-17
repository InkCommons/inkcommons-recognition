module OfflineTests
using Test
import Flux
include("../scripts/offline.jl")

@testset "Image CTC and gradient agree with Flux" begin
    rng = Xoshiro(42)
    for y in ([1], [1,1], [1,2,2,1])
        z = randn(rng,Float32,4,10)
        value,grad = Flux.withgradient(x -> Flux.Losses.ctc_loss(x,y),z)
        @test ctc!(z,y) ≈ value atol=1e-5
        @test z ≈ only(grad) atol=1e-5
    end
    x = randn(rng,Float32,64,7)
    a = windows(x,[1:1,2:7])
    @test a == hcat(windows(x[:,1:1],[1:1]),windows(x[:,2:7],[1:6]))
    g = randn(rng,Float32,size(a))
    @test dot(g,a) ≈ dot(scatter(g,[1:1,2:7]),x) atol=1e-5
end

@testset "Folded image encoder" begin
    seed = 7
    rng = Xoshiro(seed)
    alphabet = ["a","é"," ","<blank>"]
    net = network(rng,length(alphabet))
    x = rand(rng,Float32,64,13)
    loss,(dw,db) = gradients(net,[(x,[1,1,2])])
    @test isfinite(loss)
    @test all(w -> all(isfinite,w),(dw...,db...))
    # Exercise nontrivial batch statistics and biases after a small update.
    for (p,g) in zip((net.weights...,net.biases...),(dw...,db...))
        p .-= 0.01f0 .* g
    end
    model = folded(net)
    z = x
    for (w,b,(μ,v)) in zip(net.weights,net.biases,net.stats)
        z = max.(0f0,(w*windows(z,[1:13]) .- μ) ./ sqrt.(v .+ 1f-5) .+ b)
    end
    scores = net.weights[end]*z .+ net.biases[end]
    @test predict(model,x) ≈ scores atol=1e-5
    if haskey(ENV,"INKCOMMONS_PARITY_DIR")
        dir = ENV["INKCOMMONS_PARITY_DIR"]
        path = joinpath(dir,"offline.safetensors")
        export_line(path,model,alphabet,"test",1)
        manifest = (; seed,julia=string(VERSION),model_sha256=digest(path),
                     features=collect(eachcol(x)),logits=vec(scores))
        write(joinpath(dir,"offline.json"),JSON.json(manifest))
    end
end
end
