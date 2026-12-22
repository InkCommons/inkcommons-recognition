# M8.11f: fine-tune the registered LaTeX language model (data/models.toml,
# `lm-prior`) on canonical formula lines, then sample formulas from it.
# Rules: eval/thresholds/m8.11f-latex-prior.toml. Offline only.
#
#   julia --project=ml/test ml/scripts/latex_lm.jl train --base DIR --out DIR \
#       --corpus FILE... [--seed 11] [--block 128] [--batch 8] [--rate 1e-4]
#       [--micro-batch 8] [--max-tokens 1000000] [--valid-share 0.02] [--checkpoint-minutes 10]
#   julia --project=ml/test ml/scripts/latex_lm.jl sample --base DIR --model DIR \
#       --out FILE --count N [--seed 12] [--batch 64] [--max-len 96]
#
# --base holds the pretrained model.safetensors, config.json and
# tokenizer.json. Each corpus line is one canonical formula; the training
# text is <eos> formula <eos> formula ..., packed in blocks of --block + 1
# tokens and shuffled with --seed. A share of the lines (--valid-share,
# chosen by hash) is held out to report a validation loss; nothing else
# reads it. Training is resumable: OUT/checkpoint.safetensors (weights) and
# OUT/optimiser.safetensors (moments, bf16) with OUT/state.json are written
# every --checkpoint-minutes and read at start. The final weights go to
# OUT/model.safetensors with OUT/run.json. Sampling appends to FILE in
# chunks of --batch and resumes from the number of lines already there.

using InkCommonsML: LatexLM
using JSON, SHA, Random, Printf

const Flux = LatexLM.Flux

function options(args)
    out = Dict{String,Vector{String}}()
    key = ""
    for a in args
        if startswith(a, "--")
            key = a[3:end]
            out[key] = String[]
        else
            push!(out[key], a)
        end
    end
    return out
end
opt(o, k, default) = haskey(o, k) ? only(o[k]) : default
num(o, k, default, T) = parse(T, opt(o, k, string(default)))

function config(base)
    j = JSON.parsefile(joinpath(base, "config.json"))
    j["tie_word_embeddings"] == true && j["rope_scaling"] === nothing && get(j, "rope_interleaved", false) == false ||
        error("unsupported configuration")
    LatexLM.Config(vocab = j["vocab_size"], dim = j["hidden_size"], hidden = j["intermediate_size"],
        layers = j["num_hidden_layers"], heads = j["num_attention_heads"], kv_heads = j["num_key_value_heads"],
        theta = j["rope_theta"], eps = Float32(j["rms_norm_eps"]))
end

sha(path) = bytes2hex(open(sha256, path))
logline(io, s) = (println(io, s); flush(io); println(s))

function train(o)
    base, out = opt(o, "base", ""), opt(o, "out", "")
    seed = num(o, "seed", 11, Int)
    block, batch = num(o, "block", 128, Int), num(o, "batch", 8, Int)
    micro = num(o, "micro-batch", batch, Int)
    rate, max_tokens = num(o, "rate", 1e-4, Float32), num(o, "max-tokens", 1_000_000, Int)
    valid_share = num(o, "valid-share", 0.02, Float64)
    every = num(o, "checkpoint-minutes", 10, Float64) * 60
    isdir(out) || mkpath(out)
    log = open(joinpath(out, "train.log"), "a")
    c = config(base)
    tok = LatexLM.load_tokenizer(joinpath(base, "tokenizer.json"))
    eos = tok.vocab["<|endoftext|>"]
    lines = String[]
    for f in o["corpus"]
        append!(lines, filter(l -> !isempty(l) && isascii(l), readlines(f)))
    end
    # Validation lines by hash, so the split does not depend on file order.
    isvalid_(l) = (hash(l, UInt(seed)) % 10_000) < valid_share * 10_000
    valid = filter(isvalid_, lines)
    train_lines = filter(!isvalid_, lines)
    rng = Xoshiro(seed)
    shuffle!(rng, train_lines)
    # Encode shuffled lines only up to the token budget (plus one batch).
    # (`toks`, not `ids`: a closure would share the caller's variable.)
    function stream(ls, budget)
        toks = Int[]
        for l in ls
            length(toks) >= budget && break
            push!(toks, eos)
            append!(toks, LatexLM.encode(tok, l))
        end
        push!(toks, eos)
        return toks
    end
    ids = stream(train_lines, max_tokens + (block + 1) * (batch + 1))
    shuffle!(Xoshiro(seed + 1), valid)
    vids = stream(valid, 64 * (block + 1))
    nblocks = length(ids) ÷ (block + 1)
    blocks = [ids[(i-1)*(block+1)+1:i*(block+1)] for i in 1:nblocks]
    vblocks = [vids[(i-1)*(block+1)+1:i*(block+1)] for i in 1:min(64, length(vids) ÷ (block + 1))]
    steps = min(nblocks ÷ batch, max_tokens ÷ (block * batch))
    order = randperm(rng, nblocks)
    n_train, n_valid = length(train_lines), length(valid)
    logline(log, @sprintf("lines %d train / %d valid, tokens %d, blocks %d, steps %d of %d blocks of %d",
        n_train, n_valid, length(ids), nblocks, steps, batch, block))
    # Drop the corpus lines: millions of strings would slow every full GC.
    lines = train_lines = valid = ids = vids = nothing
    GC.gc()
    ckpt, optf, statef = joinpath(out, "checkpoint.safetensors"), joinpath(out, "optimiser.safetensors"), joinpath(out, "state.json")
    ps = LatexLM.load_params(isfile(ckpt) ? ckpt : joinpath(base, "model.safetensors"), c)
    adam = LatexLM.AdamW(ps)
    start = 0
    if isfile(statef) && isfile(ckpt) && isfile(optf)
        st = JSON.parsefile(statef)
        start = st["step"]
        adam.step = start
        m = LatexLM.read_safetensors(optf)
        for (i, n) in enumerate(LatexLM.names(c))
            adam.m[i] .= m["m." * n]
            adam.v[i] .= m["v." * n]
        end
        logline(log, "resumed at step $start")
    end
    vloss() = isempty(vblocks) ? NaN : sum(LatexLM.loss(c, ps, reduce(hcat, vblocks[i:min(i+7, end)])) *
        length(i:min(i+7, length(vblocks))) for i in 1:8:length(vblocks)) / length(vblocks)
    start == 0 && logline(log, @sprintf("step 0 valid %.4f", vloss()))
    last = time()
    warm = 100
    for step in start+1:steps
        idx = order[(step-1)*batch+1:step*batch]
        # Gradients summed over micro-batches: the same batch in less memory.
        # Linear warm-up, then cosine decay to a tenth of the rate.
        r = step <= warm ? rate * step / warm : rate * (0.1f0 + 0.9f0 * (1 + cos(Float32(pi) * (step - warm) / max(1, steps - warm))) / 2)
        l, g = 0f0, nothing
        for part in Iterators.partition(idx, micro)
            x = reduce(hcat, blocks[part])
            lp, gp = Flux.withgradient(p -> LatexLM.loss(c, p, x), ps)
            w = Float32(length(part) / batch)
            l += w * lp
            gp = only(gp)
            g = g === nothing ? [q === nothing ? nothing : w .* q for q in gp] :
                [a === nothing ? nothing : a .+ w .* q for (a, q) in zip(g, gp)]
        end
        norm = LatexLM.update!(adam, ps, g; rate = r)
        # Give freed buffers back to the system, so the resident size stays
        # under the remote host's ceiling.
        g = nothing
        GC.gc()
        Sys.islinux() && ccall(:malloc_trim, Cint, (Csize_t,), 0)
        step % 20 == 0 && logline(log, @sprintf("step %d loss %.4f norm %.3f rate %.2e %s", step, l, norm, r, time()))
        if time() - last > every || step == steps
            step % 200 == 0 || step == steps ? logline(log, @sprintf("step %d valid %.4f", step, vloss())) : nothing
            LatexLM.save_params(ckpt, c, ps; bf16 = true)
            LatexLM.write_safetensors(optf, vcat(["m." * n => m for (n, m) in zip(LatexLM.names(c), adam.m)],
                ["v." * n => v for (n, v) in zip(LatexLM.names(c), adam.v)]); bf16 = true)
            write(statef * ".tmp", JSON.json(Dict("step" => step)))
            mv(statef * ".tmp", statef; force = true)
            last = time()
        end
    end
    v = vloss()
    logline(log, @sprintf("final valid %.4f", v))
    model = joinpath(out, "model.safetensors")
    LatexLM.save_params(model, c, ps; bf16 = true)
    corpus = Dict(basename(f) => sha(f) for f in o["corpus"])
    write(joinpath(out, "run.json"), JSON.json(Dict(
        "task" => "M8.11f", "base_sha256" => sha(joinpath(base, "model.safetensors")),
        "corpus_sha256" => corpus, "seed" => seed, "block" => block, "batch" => batch, "rate" => rate,
        "steps" => steps, "train_lines" => n_train, "valid_lines" => n_valid,
        "valid_loss" => v, "model_sha256" => sha(model)), 2))
    rm(ckpt; force = true); rm(optf; force = true)
    close(log)
end

function sample_cmd(o)
    base, model, out = opt(o, "base", ""), opt(o, "model", ""), opt(o, "out", "")
    count, seed = num(o, "count", 10000, Int), num(o, "seed", 12, Int)
    batch, max_len = num(o, "batch", 64, Int), num(o, "max-len", 96, Int)
    c = config(base)
    tok = LatexLM.load_tokenizer(joinpath(base, "tokenizer.json"))
    eos = tok.vocab["<|endoftext|>"]
    ps = LatexLM.load_params(joinpath(model, "model.safetensors"), c)
    have = isfile(out) ? countlines(out) : 0
    # One generator per chunk, so a resumed run draws the same samples.
    chunk = have ÷ batch
    have % batch == 0 || error("$out: partial chunk, remove the last $(have % batch) lines")
    open(out, "a") do io
        while chunk * batch < count
            rng = Xoshiro(hash((seed, chunk)))
            seqs = LatexLM.sample(c, ps, batch; eos, max_len, rng, batch)
            lines = [replace(LatexLM.decode(tok, s), r"\s+" => " ") for s in seqs]
            # Dropped (unfinished) samples still fill the chunk, as empty lines.
            for i in 1:batch
                println(io, i <= length(lines) ? strip(lines[i]) : "")
            end
            flush(io)
            chunk += 1
            chunk % 10 == 0 && println("sampled $(chunk * batch) $(time())")
        end
    end
end

cmd, rest = ARGS[1], options(ARGS[2:end])
cmd == "train" ? train(rest) : cmd == "sample" ? sample_cmd(rest) : error("train or sample")
