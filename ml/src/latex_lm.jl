# M8.11f: a small decoder language model over canonical LaTeX, fine-tuned
# offline from a pretrained checkpoint (data/models.toml, `lm-prior`), then
# sampled to enrich the n-gram LaTeX prior. Never shipped: only the n-gram
# prior built from its samples is.
#
# The architecture is the Llama layout of the registered model: RMSNorm,
# rotary positions (halves rotated, not interleaved), grouped-query attention
# and a SwiGLU feed-forward, with the output layer tied to the embedding.
# The tokenizer is a byte-level BPE with digits split one by one, for ASCII
# text only (canonical LaTeX is ASCII).

module LatexLM

import Flux, JSON
import Random

const NNlib = Flux.NNlib

# ---------------------------------------------------------------- tokenizer

"""
    Tokenizer(vocab, merges)

Byte-level BPE. `vocab` maps token strings (in the byte-to-Unicode alphabet)
to ids starting at 0, `merges` lists the merge pairs by rank.
"""
struct Tokenizer
    vocab::Dict{String,Int}
    inverse::Dict{Int,String}
    ranks::Dict{Tuple{String,String},Int}
    byte_char::Vector{Char}
    char_byte::Dict{Char,UInt8}
    cache::Dict{String,Vector{Int}}
end

"The GPT-2 byte-to-Unicode table: printable bytes map to themselves."
function byte_table()
    keep = vcat(Int('!'):Int('~'), Int('¡'):Int('¬'), Int('®'):Int('ÿ'))
    chars = Vector{Char}(undef, 256)
    extra = 0
    for b in 0:255
        if b in keep
            chars[b+1] = Char(b)
        else
            chars[b+1] = Char(256 + extra)
            extra += 1
        end
    end
    return chars
end

function Tokenizer(vocab::Dict{String,Int}, merges::Vector{Tuple{String,String}})
    table = byte_table()
    Tokenizer(vocab, Dict(v => k for (k, v) in vocab),
        Dict(m => i for (i, m) in enumerate(merges)),
        table, Dict(c => UInt8(i - 1) for (i, c) in enumerate(table)), Dict{String,Vector{Int}}())
end

"Read a `tokenizer.json` with a BPE model."
function load_tokenizer(path)
    j = JSON.parsefile(path)
    model = j["model"]
    model["type"] == "BPE" || error("$path: expected a BPE model")
    vocab = Dict{String,Int}(k => Int(v) for (k, v) in model["vocab"])
    merges = map(model["merges"]) do m
        a, b = m isa AbstractString ? split(m, ' '; limit = 2) : m
        (String(a), String(b))
    end
    return Tokenizer(vocab, merges)
end

isletter_(c) = 'a' <= c <= 'z' || 'A' <= c <= 'Z'
isdigit_(c) = '0' <= c <= '9'
isspace_(c) = c == ' ' || c == '\t' || c == '\n' || c == '\r'

"""
    pretokenize(text)

The pieces of the pre-tokenizer for ASCII text: every digit alone, then the
GPT-2 pattern `'s|'t|'re|'ve|'m|'ll|'d| ?L+| ?N+| ?[^\\s L N]+|\\s+(?!\\S)|\\s+`
on the runs between digits.
"""
function pretokenize(text::AbstractString)
    all(isascii, text) || throw(ArgumentError("ASCII text only"))
    pieces = String[]
    run = IOBuffer()
    for c in text
        if isdigit_(c)
            r = String(take!(run))
            isempty(r) || append!(pieces, gpt2_split(r))
            push!(pieces, string(c))
        else
            print(run, c)
        end
    end
    r = String(take!(run))
    isempty(r) || append!(pieces, gpt2_split(r))
    return pieces
end

function gpt2_split(s::String)
    out = String[]
    c = collect(s)
    n = length(c)
    i = 1
    while i <= n
        # Contractions.
        if c[i] == '\''
            matched = false
            for suffix in ("s", "t", "re", "ve", "m", "ll", "d")
                k = length(suffix)
                if i + k <= n && String(c[i+1:i+k]) == suffix
                    push!(out, String(c[i:i+k])); i += k + 1; matched = true
                    break
                end
            end
            matched && continue
        end
        j = i + (c[i] == ' ' && i < n ? 1 : 0)
        class = isletter_(c[j]) ? 1 : isdigit_(c[j]) ? 2 : !isspace_(c[j]) ? 3 : 0
        if class > 0 && !(j > i && class == 0)
            k = j
            same(x) = class == 1 ? isletter_(x) : class == 2 ? isdigit_(x) : !(isspace_(x) || isletter_(x) || isdigit_(x))
            while k <= n && same(c[k])
                k += 1
            end
            if k > j
                push!(out, String(c[i:k-1])); i = k
                continue
            end
        end
        # Whitespace: \s+(?!\S) then \s+.
        k = i
        while k <= n && isspace_(c[k])
            k += 1
        end
        if k > n || k - i == 1
            push!(out, String(c[i:k-1])); i = k
        else
            push!(out, String(c[i:k-2])); i = k - 1
        end
    end
    return out
end

function bpe(t::Tokenizer, piece::String)
    haskey(t.cache, piece) && return t.cache[piece]
    word = [string(t.byte_char[b+1]) for b in codeunits(piece)]
    while length(word) > 1
        best, at = typemax(Int), 0
        for i in 1:length(word)-1
            r = get(t.ranks, (word[i], word[i+1]), typemax(Int))
            r < best && ((best, at) = (r, i))
        end
        at == 0 && break
        a, b = word[at], word[at+1]
        merged = String[]
        i = 1
        while i <= length(word)
            if i < length(word) && word[i] == a && word[i+1] == b
                push!(merged, a * b); i += 2
            else
                push!(merged, word[i]); i += 1
            end
        end
        word = merged
    end
    ids = [t.vocab[w] for w in word]
    t.cache[piece] = ids
    return ids
end

"Token ids (from 0) of ASCII text."
encode(t::Tokenizer, text::AbstractString) = reduce(vcat, (bpe(t, p) for p in pretokenize(text)); init = Int[])

"Text of token ids (from 0)."
function decode(t::Tokenizer, ids)
    bytes = UInt8[]
    for id in ids
        for c in t.inverse[id]
            push!(bytes, t.char_byte[c])
        end
    end
    return String(bytes)
end

# -------------------------------------------------------------------- model

Base.@kwdef struct Config
    vocab::Int = 49152
    dim::Int = 576
    hidden::Int = 1536
    layers::Int = 30
    heads::Int = 9
    kv_heads::Int = 3
    theta::Float64 = 100000.0
    eps::Float32 = 1f-5
end

head_dim(c::Config) = c.dim ÷ c.heads

"Parameter names in a fixed order, Hugging Face Llama layout."
function names(c::Config)
    out = ["model.embed_tokens.weight"]
    for l in 0:c.layers-1
        p = "model.layers.$l."
        append!(out, p .* ["input_layernorm.weight", "self_attn.q_proj.weight", "self_attn.k_proj.weight",
            "self_attn.v_proj.weight", "self_attn.o_proj.weight", "post_attention_layernorm.weight",
            "mlp.gate_proj.weight", "mlp.up_proj.weight", "mlp.down_proj.weight"])
    end
    push!(out, "model.norm.weight")
    return out
end

"Shapes as Julia matrices `(out, in)`, vectors for norms, `(vocab, dim)` embedding."
function shapes(c::Config)
    d, hd = c.dim, head_dim(c)
    out = Tuple[(c.vocab, d)]
    for _ in 1:c.layers
        append!(out, [(d,), (c.heads * hd, d), (c.kv_heads * hd, d), (c.kv_heads * hd, d), (d, c.heads * hd),
            (d,), (c.hidden, d), (c.hidden, d), (d, c.hidden)])
    end
    push!(out, (d,))
    return out
end

"Random parameters (tests and smoke runs)."
function random_params(c::Config; seed = 1)
    rng = Random.Xoshiro(seed)
    [length(s) == 1 ? ones(Float32, s) : 0.02f0 .* randn(rng, Float32, s) for s in shapes(c)]
end

# Safetensors: little-endian header length, JSON header, row-major data.
function read_safetensors(path)
    open(path) do io
        n = ltoh(read(io, UInt64))
        header = JSON.parse(String(read(io, n)))
        base = position(io)
        out = Dict{String,Array{Float32}}()
        for (name, h) in header
            name == "__metadata__" && continue
            a, b = h["data_offsets"]
            seek(io, base + a)
            raw = read(io, b - a)
            shape = Int.(h["shape"])
            values = if h["dtype"] == "BF16"
                u = reinterpret(UInt16, raw)
                reinterpret(Float32, UInt32.(ltoh.(u)) .<< 16)
            elseif h["dtype"] == "F32"
                Float32.(ltoh.(reinterpret(Float32, raw)))
            else
                error("$path: unsupported dtype $(h["dtype"]) for $name")
            end
            # Row-major [d1, d2] reads as a column-major (d2, d1) array.
            out[name] = length(shape) == 2 ? permutedims(reshape(collect(values), shape[2], shape[1])) :
                        reshape(collect(values), Tuple(shape))
        end
        out
    end
end

function write_safetensors(path, tensors::AbstractVector{<:Pair}; bf16 = false)
    header = Dict{String,Any}()
    offset = 0
    for (name, t) in tensors
        all(isfinite, t) || error("non-finite values in $name")
        bytes = length(t) * (bf16 ? 2 : 4)
        header[name] = (dtype = bf16 ? "BF16" : "F32", shape = size(t), data_offsets = (offset, offset + bytes))
        offset += bytes
    end
    json = JSON.json(header)
    json *= " "^mod(-sizeof(json), 8)
    tmp = path * ".tmp"
    open(tmp, "w") do io
        write(io, htol(UInt64(sizeof(json))), json)
        for (_, t) in tensors
            v = ndims(t) == 2 ? vec(permutedims(t)) : vec(t)
            if bf16
                u = reinterpret(UInt32, v)
                # Round to nearest even.
                write(io, htol.(UInt16.((u .+ 0x7fff .+ ((u .>> 16) .& 1)) .>> 16)))
            else
                write(io, htol.(v))
            end
        end
    end
    mv(tmp, path; force = true)
    return nothing
end

"Parameters of a checkpoint in the order of `names`."
function load_params(path, c::Config)
    t = read_safetensors(path)
    ps = Array{Float32}[]
    for (n, s) in zip(names(c), shapes(c))
        haskey(t, n) || error("$path: missing $n")
        size(t[n]) == s || error("$path: $n has shape $(size(t[n])), expected $s")
        push!(ps, t[n])
    end
    return ps
end

save_params(path, c::Config, ps; bf16 = false) =
    write_safetensors(path, [n => p for (n, p) in zip(names(c), ps)]; bf16)

function rmsnorm(x, w, eps)
    s = sum(abs2, x; dims = 1) ./ size(x, 1)
    return w .* x ./ sqrt.(s .+ eps)
end

"cos and sin tables `(head_dim, T)` for positions `start:start+T-1`."
function rope_tables(c::Config, T, start = 0)
    hd = head_dim(c)
    inv = [Float32(c.theta^(-(2i) / hd)) for i in 0:hd÷2-1]
    f = inv .* Float32.(start:start+T-1)'
    return vcat(cos.(f), cos.(f)), vcat(sin.(f), sin.(f))
end

"Rotate the halves of `x` `(head_dim, heads, T, B)` by the tables."
function rope(x, cosT, sinT)
    h = size(x, 1) ÷ 2
    rot = vcat(-x[h+1:end, :, :, :], x[1:h, :, :, :])
    c = reshape(cosT, size(cosT, 1), 1, size(cosT, 2), 1)
    s = reshape(sinT, size(sinT, 1), 1, size(sinT, 2), 1)
    return x .* c .+ rot .* s
end

silu(x) = x * NNlib.sigmoid(x)

"Causal mask `(T, T)`: 0 where key ≤ query, a large negative value elsewhere."
causal(T) = Float32[k <= q ? 0f0 : -1f9 for k in 1:T, q in 1:T]

"""
    forward(c, ps, tokens) -> logits

`tokens` holds ids from 0, size `(T, B)`. Returns logits `(vocab, T, B)`.
"""
function forward(c::Config, ps, tokens::AbstractMatrix{<:Integer})
    T, B = size(tokens)
    d, hd, H, K = c.dim, head_dim(c), c.heads, c.kv_heads
    E = ps[1]
    x = permutedims(E[vec(tokens) .+ 1, :])          # (d, T*B)
    cosT, sinT = Flux.ChainRulesCore.ignore_derivatives(() -> rope_tables(c, T))
    mask = Flux.ChainRulesCore.ignore_derivatives(() -> causal(T))
    scale = 1f0 / sqrt(Float32(hd))
    for l in 1:c.layers
        w_in, wq, wk, wv, wo, w_post, wg, wu, wd = ps[2+9(l-1):1+9l]
        h = rmsnorm(x, w_in, c.eps)
        q = rope(reshape(wq * h, hd, H, T, B), cosT, sinT)
        k = rope(reshape(wk * h, hd, K, T, B), cosT, sinT)
        v = reshape(wv * h, hd, K, T, B)
        # Each key-value head serves H ÷ K consecutive query heads.
        rep = H ÷ K
        k = repeat(reshape(k, hd, K, 1, T, B), 1, 1, rep, 1, 1)
        v = repeat(reshape(v, hd, K, 1, T, B), 1, 1, rep, 1, 1)
        k = reshape(permutedims(k, (1, 4, 3, 2, 5)), hd, T, H * B)   # heads ordered (rep, K)
        v = reshape(permutedims(v, (1, 4, 3, 2, 5)), hd, T, H * B)
        qh = reshape(permutedims(reshape(q, hd, rep, K, T, B), (1, 4, 2, 3, 5)), hd, T, H * B)
        scores = NNlib.batched_mul(NNlib.batched_transpose(k), qh) .* scale .+ mask   # (Tk, Tq, H*B)
        attn = NNlib.softmax(scores; dims = 1)
        o = NNlib.batched_mul(v, attn)                                   # (hd, Tq, H*B)
        o = permutedims(reshape(o, hd, T, rep, K, B), (1, 3, 4, 2, 5))  # (hd, rep, K, T, B)
        x = x .+ wo * reshape(o, d, T * B)
        h = rmsnorm(x, w_post, c.eps)
        x = x .+ wd * (silu.(wg * h) .* (wu * h))
    end
    x = rmsnorm(x, ps[end], c.eps)
    return reshape(E * x, c.vocab, T, B)
end

"Mean cross-entropy of next-token prediction over a block `(T, B)`."
function loss(c::Config, ps, block::AbstractMatrix{<:Integer})
    logits = forward(c, ps, block[1:end-1, :])
    targets = block[2:end, :]
    lp = NNlib.logsoftmax(reshape(logits, c.vocab, :); dims = 1)
    idx = CartesianIndex.(vec(targets) .+ 1, 1:length(targets))
    return -sum(lp[idx]) / length(targets)
end

# --------------------------------------------------------------- optimiser

"AdamW state: first and second moments per parameter."
mutable struct AdamW
    m::Vector{Array{Float32}}
    v::Vector{Array{Float32}}
    step::Int
end
AdamW(ps) = AdamW([zero(p) for p in ps], [zero(p) for p in ps], 0)

function update!(opt::AdamW, ps, gs; rate, decay = 0.01f0, β1 = 0.9f0, β2 = 0.95f0, ε = 1f-8, clip = 1f0)
    opt.step += 1
    norm = sqrt(sum(sum(abs2, g) for g in gs if g !== nothing))
    k = norm > clip ? clip / norm : 1f0
    b1, b2 = 1 - β1^opt.step, 1 - β2^opt.step
    for (i, (p, g)) in enumerate(zip(ps, gs))
        g === nothing && continue
        m, v = opt.m[i], opt.v[i]
        @. m = β1 * m + (1 - β1) * k * g
        @. v = β2 * v + (1 - β2) * (k * g)^2
        wd = ndims(p) == 2 ? decay : 0f0
        @. p -= rate * (m / b1 / (sqrt(v / b2) + ε) + wd * p)
    end
    return norm
end

# ---------------------------------------------------------------- sampling

"""
    sample(c, ps, n; eos, max_len, temperature, rng, batch, unfinished) -> Vector{Vector{Int}}

Draw `n` token sequences from the start token `eos`, each ending before
the next `eos`. A sequence that reaches `max_len` tokens without it is
dropped, or kept when `unfinished` is true, so at most `n` sequences are
returned and the number of model calls is bounded. Uses a key-value cache;
no gradients.
"""
function sample(c::Config, ps, n; eos = 0, max_len = 96, temperature = 1f0, rng, batch = 64,
                unfinished = false)
    out = Vector{Int}[]
    for first in 1:batch:n
        B = min(batch, n - first + 1)
        append!(out, sample_batch(c, ps, B; eos, max_len, temperature, rng, unfinished))
    end
    return out
end

function sample_batch(c::Config, ps, B; eos, max_len, temperature, rng, unfinished = false)
    d, hd, H, K = c.dim, head_dim(c), c.heads, c.kv_heads
    rep = H ÷ K
    E = ps[1]
    kc = [zeros(Float32, hd, max_len + 1, K, B) for _ in 1:c.layers]
    vc = [zeros(Float32, hd, max_len + 1, K, B) for _ in 1:c.layers]
    seqs = [Int[] for _ in 1:B]
    done = falses(B)
    ended = falses(B)
    token = fill(eos, B)
    scale = 1f0 / sqrt(Float32(hd))
    for t in 1:max_len+1
        x = permutedims(E[token .+ 1, :])              # (d, B)
        cosT, sinT = rope_tables(c, 1, t - 1)
        for l in 1:c.layers
            w_in, wq, wk, wv, wo, w_post, wg, wu, wd = ps[2+9(l-1):1+9l]
            h = rmsnorm(x, w_in, c.eps)
            q = rope(reshape(wq * h, hd, H, 1, B), cosT, sinT)
            k = rope(reshape(wk * h, hd, K, 1, B), cosT, sinT)
            v = reshape(wv * h, hd, K, 1, B)
            kc[l][:, t, :, :] .= k[:, :, 1, :]
            vc[l][:, t, :, :] .= v[:, :, 1, :]
            o = similar(x, hd, H, B)
            for b in 1:B, g in 1:K
                keys = view(kc[l], :, 1:t, g, b)
                vals = view(vc[l], :, 1:t, g, b)
                for r in 1:rep
                    hq = (g - 1) * rep + r
                    s = (keys' * view(q, :, hq, 1, b)) .* scale
                    a = NNlib.softmax(s)
                    o[:, hq, b] .= vals * a
                end
            end
            x = x .+ wo * reshape(o, d, B)
            h = rmsnorm(x, w_post, c.eps)
            x = x .+ wd * (silu.(wg * h) .* (wu * h))
        end
        logits = E * rmsnorm(x, ps[end], c.eps)          # (vocab, B)
        for b in 1:B
            done[b] && continue
            p = NNlib.softmax(logits[:, b] ./ temperature)
            r = rand(rng)
            acc = 0f0
            choice = length(p)
            for i in eachindex(p)
                acc += p[i]
                if acc >= r
                    choice = i
                    break
                end
            end
            id = choice - 1
            if id == eos
                done[b] = true; ended[b] = true
            elseif length(seqs[b]) == max_len
                done[b] = true
            else
                push!(seqs[b], id)
            end
            token[b] = id
        end
        all(done) && break
    end
    return [seqs[b] for b in 1:B if ended[b] || unfinished]
end

end # module
