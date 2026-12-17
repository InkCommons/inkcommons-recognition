# A small temporal CNN trained on the exact RGB strips used by Rust.
using LinearAlgebra, Random, Serialization
import JSON, SHA
include("../src/safetensors.jl")

digest(path) = bytes2hex(open(SHA.sha256, path))

function samples(path, classes)
    data = Tuple{Matrix{Float32},Vector{Int}}[]
    open(path) do io
        while !eof(io)
            width, text = split(readline(io), '\t'; limit=2)
            n = parse(Int, width)
            y = [classes[c] for c in text]
            1 <= n <= 1024 && !isempty(y) &&
                length(y) + count(i -> y[i] == y[i-1], 2:length(y)) <= n ||
                error("infeasible line")
            x = read!(io, Matrix{Float32}(undef, 64, n))
            push!(data, (ltoh.(x), y))
        end
    end
    return data
end

# Scaled forward sums and posterior traceback for a single CTC line.
# Overwrite the logits with d(-log P(text))/d(logits). Blank is last.
function ctc!(z, y)
    blank, frames = size(z)
    labels = fill(blank, 2length(y)+1)
    labels[2:2:end] .= y
    states = length(labels)
    skip = [s > 2 && iseven(s) && labels[s] != labels[s-2] for s in 1:states]
    alpha = zeros(Float64, states, frames+1)
    alpha[1,1] = 1
    loss = 0.0
    z .= exp.(z .- maximum(z; dims=1))
    z ./= sum(z; dims=1)
    for t in 1:frames
        total = 0.0
        for s in 1:states
            p = alpha[s,t]
            s > 1 && (p += alpha[s-1,t])
            skip[s] && (p += alpha[s-2,t])
            total += (alpha[s,t+1] = p * z[labels[s],t])
        end
        loss -= log(total)
        @views alpha[:,t+1] ./= total
    end
    posterior = zeros(states)
    posterior[end-1:end] .= alpha[end-1:end,end]
    tail = sum(posterior)
    isfinite(loss) && tail > 0 || error("zero CTC probability")
    posterior ./= tail
    # Conditional on state s at t, the previous states have probabilities
    # proportional to their forward sums. Traverse low to high in place.
    for t in frames:-1:1, s in 1:states
        p = posterior[s]
        p == 0 && continue
        z[labels[s],t] -= p
        lo = skip[s] ? s-2 : max(1,s-1)
        scale = p / sum(@view alpha[lo:s,t])
        posterior[s] = 0
        for i in lo:s
            posterior[i] += scale * alpha[i,t]
        end
    end
    return loss - log(tail)
end

function network(rng, classes)
    dims = [64,80,80,80,80]
    weights = [randn(rng,Float32,out,3in_dim) .* sqrt(2f0/(3in_dim))
               for (in_dim,out) in zip(dims,dims[2:end])]
    push!(weights, randn(rng,Float32,classes,last(dims)) .* 0.05f0)
    biases = [zeros(Float32,size(w,1)) for w in weights]
    biases[end][end] = 4
    stats = [(zeros(Float32,d),ones(Float32,d)) for d in dims[2:end]]
    return (; weights, biases, stats)
end

# Concatenate variable-length lines. The boundary columns of each neighbour
# block stay zero, so neither activations nor gradients cross between lines.
function windows(x, ranges)
    d, n = size(x)
    a = zeros(Float32,3d,n)
    for r in ranges
        @views a[1:d,r[2:end]] .= x[:,r[1:end-1]]
        @views a[d+1:2d,r] .= x[:,r]
        @views a[2d+1:3d,r[1:end-1]] .= x[:,r[2:end]]
    end
    return a
end

function scatter(g, ranges)
    d = size(g,1) ÷ 3
    x = g[d+1:2d,:]
    for r in ranges
        @views x[:,r[1:end-1]] .+= g[1:d,r[2:end]]
        @views x[:,r[2:end]] .+= g[2d+1:3d,r[1:end-1]]
    end
    return x
end

function gradients(net, batch)
    x = reduce(hcat,first.(batch))
    n = size(x,2)
    ends = cumsum([size(a,2) for (a,_) in batch])
    ranges = [e-size(a,2)+1:e for ((a,_),e) in zip(batch,ends)]
    cache = Tuple{Matrix{Float32},Matrix{Float32},Vector{Float32}}[]
    for (w,b,(mean,var)) in zip(net.weights,net.biases,net.stats)
        a = windows(x,ranges)
        z = w*a
        μ = vec(sum(z;dims=2)) ./ n
        z .-= μ
        v = vec(sum(abs2,z;dims=2)) ./ n
        mean .= 0.9f0 .* mean .+ 0.1f0 .* μ
        var .= 0.9f0 .* var .+ 0.1f0 .* v
        invstd = 1f0 ./ sqrt.(v .+ 1f-5)
        z .*= invstd
        push!(cache,(a,z,invstd))
        x = max.(0f0,z .+ b)
    end
    g = net.weights[end]*x .+ net.biases[end]
    loss = 0.0
    for ((_,y),r) in zip(batch,ranges)
        line = view(g,:,r)
        loss += ctc!(line,y)/length(y)
        line ./= length(y)*length(batch)
    end
    dw, db = similar(net.weights), similar(net.biases)
    dw[end] = g*x'
    db[end] = vec(sum(g;dims=2))
    g = net.weights[end]'*g
    for i in reverse(eachindex(cache))
        a,z,invstd = cache[i]
        g .*= (z .+ net.biases[i]) .> 0
        db[i] = vec(sum(g;dims=2))
        # Batch normalization without a learned gain.
        dot = sum(g .* z;dims=2)
        g .= invstd .* (g .- (db[i] .+ z .* dot) ./ n)
        dw[i] = g*a'
        i > 1 && (g = scatter(net.weights[i]'*g,ranges))
    end
    return loss/length(batch), (dw,db)
end

function folded(net)
    w, b = deepcopy(net.weights), deepcopy(net.biases)
    for (i,(mean,var)) in enumerate(net.stats)
        scale = 1f0 ./ sqrt.(var .+ 1f-5)
        w[i] .*= scale
        b[i] .-= mean .* scale
    end
    return w,b
end

function predict((weights,biases),x)
    for i in 1:length(weights)-1
        x = max.(0f0,weights[i]*windows(x,[axes(x,2)]) .+ biases[i])
    end
    return weights[end]*x .+ biases[end]
end

function export_line(path, model, alphabet, training_commit, epoch)
    w,b = model
    text = alphabet_text(alphabet,length(b[end]))
    info = (architecture="strip-ctc-v1", features="rgb-strip-v1", classes=string(length(alphabet)),
            alphabet_sha256=bytes2hex(SHA.sha256(text)), id="inkcommons/offline",
            version=digest_weights(w,b)*"-$epoch", languages="fr,en", training_commit=training_commit)
    tensors = Pair{String,Array{Float32}}[]
    for i in eachindex(w)
        name = i == length(w) ? "head" : "conv$(i-1)"
        push!(tensors,"$name.weight"=>w[i],"$name.bias"=>b[i])
    end
    write_tensors(path,text,info,tensors)
end

digest_weights(w,b) = bytes2hex(SHA.sha256(reinterpret(UInt8,reduce(vcat,vec.((w...,b...))))))[1:12]

function step!(state, batch, rate)
    loss, grad = gradients(state.net,batch)
    isfinite(loss) || error("non-finite loss")
    state.step[] += 1
    t = state.step[]
    # Adam with bias correction.
    for (params,gs,ms,vs) in zip((state.net.weights,state.net.biases),grad,state.m,state.v)
        for (p,g,m,v) in zip(params,gs,ms,vs)
            @. m = 0.9f0*m + 0.1f0*g
            @. v = 0.999f0*v + 0.001f0*g*g
            @. p -= rate * (m / (1-0.9f0^t)) / (sqrt(v / (1-0.999f0^t)) + 1f-8)
        end
    end
    return loss
end

# Optional Linux shared-host guard, checked between minibatches.
function memory_gate()
    threshold = parse(Int,get(ENV,"INKCOMMONS_MIN_AVAILABLE_KIB","0"))
    while threshold > 0
        row = only(filter(s -> startswith(s,"MemAvailable:"),readlines("/proc/meminfo")))
        parse(Int,split(row)[2]) >= threshold && return
        sleep(5)
    end
end

function train(root, out, training_commit, epochs, seed; resume=false)
    BLAS.set_num_threads(1)
    memory_gate()
    file = joinpath(root,"manifest.json")
    data = JSON.parsefile(file)
    data["features"] == "rgb-strip-v1" || error("unsupported input")
    alphabet = readlines(joinpath(root,"alphabet.txt"))
    last(alphabet) == "<blank>" || error("expected final blank")
    text = alphabet_text(alphabet,length(alphabet))
    classes = Dict(only(c)=>i for (i,c) in enumerate(alphabet[1:end-1]))
    training, valid = map(("train","valid")) do split
        path = joinpath(root,"$split.bin")
        digest(path) == data["sha256"][split] || error("corrupt features")
        rows = samples(path,classes)
        length(rows) == sum(data["counts"]["$split/$lang"] for lang in ("fr","en")) ||
            error("incomplete split")
        rows
    end
    batch_size = 16
    settings = (; root, training_commit, seed, epochs, batch_size, optimizer="Adam",
        rate=0.003f0, decay_epoch=17, decay_rate=0.001f0, architecture="strip-ctc-v1",
        selection="validation CTC per scalar, macro over lines", julia=string(VERSION),
        json=string(pkgversion(JSON)), cpu=Sys.CPU_NAME, threads=Threads.nthreads(),
        blas_threads=BLAS.get_num_threads(), script_sha256=digest(@__FILE__),
        writer_sha256=digest(joinpath(@__DIR__,"../src/safetensors.jl")),
        input_sha256=digest(file), alphabet_sha256=bytes2hex(SHA.sha256(text)))
    checkpoint = joinpath(out,"checkpoint.bin")
    state = if resume
        # Only resume our own trusted, same-version Julia serialization.
        saved = deserialize(checkpoint)
        saved.settings == settings || error("checkpoint settings changed")
        saved
    else
        mkdir(out)
        rng = Xoshiro(seed)
        net = network(rng,length(alphabet))
        moments() = (zero.(net.weights),zero.(net.biases))
        (; settings, rng, net, step=Ref(0), m=moments(), v=moments(),
            history=NamedTuple[], best=Ref(Inf), epoch=Ref(0), model=folded(net))
    end
    path = joinpath(out,"model.safetensors")
    for epoch in length(state.history)+1:epochs
        start = time()
        rate = epoch < settings.decay_epoch ? settings.rate : settings.decay_rate
        loss = 0.0
        for batch in Iterators.partition(shuffle(state.rng,training),batch_size)
            memory_gate()
            loss += step!(state,batch,rate)*length(batch)
        end
        loss /= length(training)
        model = folded(state.net)
        dev = sum(ctc!(predict(model,x),y)/length(y) for (x,y) in valid)/length(valid)
        if dev < state.best[]
            state.best[] = dev
            state.epoch[] = epoch
            for (dest,src) in zip(state.model,model)
                copyto!(dest,src)
            end
        end
        push!(state.history,(; epoch,loss,dev,seconds=time()-start))
        serialize(checkpoint*".tmp",state)
        mv(checkpoint*".tmp",checkpoint;force=true)
        export_line(path,state.model,alphabet,training_commit,state.epoch[])
        run = (; settings, history=state.history, best=state.epoch[], model_sha256=digest(path))
        write(joinpath(out,"run.json"),JSON.json(run))
        println(last(state.history), " best=",state.epoch[], " peak_rss=",Sys.maxrss())
        flush(stdout)
    end
end

if abspath(PROGRAM_FILE) == @__FILE__
    (length(ARGS)==5 || (length(ARGS)==6 && ARGS[6]=="--resume")) ||
        error("usage: offline.jl FEATURES OUT COMMIT EPOCHS SEED [--resume]")
    train(ARGS[1:3]...,parse(Int,ARGS[4]),parse(Int,ARGS[5]);resume=length(ARGS)==6)
end
