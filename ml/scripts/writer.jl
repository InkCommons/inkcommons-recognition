# M5.1a. Each arm starts from the preview for each writer and fold.
include("train.jl")

const INDEX_HASH = (
    valid = "8d28a4e066172f51aadfd2d40efce6b6ad21f64470b0217eb1283e0b140ab4f5",
    train = "75078e235d93007e95ad046f67bbc2180fc5529ddc07cce8352c5f14dbefa4c2",
)
const ARMS = ((name="head", frozen=3, rate=0.0003f0),
              (name="fast_head", frozen=3, rate=0.003f0),
              (name="last", frozen=2, rate=0.0003f0),
              (name="all", frozen=0, rate=0.0003f0))

function writer_folds(words, seed)
    allunique(s.truth for s in words) && length(words) % 5 == 0 || error("invalid word pool")
    rng = Xoshiro(seed)
    chunks = collect(Iterators.partition(shuffle!(rng, copy(words)), length(words) ÷ 5))
    return [(shuffle!(rng, reduce(vcat, chunks[1:5 .!= i])), chunks[i]) for i in 1:5]
end

function learn!(net, opt, x, y)
    loss, grad = Flux.withgradient(m -> Flux.Losses.ctc_loss(m(x), y) / length(y), net)
    isfinite(loss) || error("non-finite CTC loss")
    Flux.update!(opt, net, only(grad))
end

function writer_curve(base, words, alphabet, seed, budgets; other=nothing)
    decode(m, s) = ctc_greedy_decode(m(s.features), alphabet; blank=length(alphabet))
    rows = [(arm="base", n=0, updates=0, id=s.id, hyp=decode(base, s)) for s in words]
    donor = isnothing(other) ? nothing : Dict(s.truth => s for s in other)
    modes(name) = isnothing(other) || name ∉ ("fast_head", "all") ?
        ("",) : ("", "other_", "errors_")
    for (support, query) in writer_folds(words, seed), (; name, frozen, rate) in ARMS,
        mode in modes(name)
        arm = mode * name
        model = deepcopy(base)
        layers = model.encoder.layers
        prefix = frozen == 0 ? identity : Flux.Chain(layers[1:frozen]...)
        net = Flux.Chain(layers[frozen+1:end]..., model.head)
        opt = Flux.setup(Flux.Adam(rate), net)
        updates = 0
        for n in 1:last(budgets)
            # Same prompts and order. The errors control simulates correcting
            # only mistakes made by the current personalised model.
            s = mode == "other_" ? donor[support[n].truth] : support[n]
            if mode != "errors_" || decode(model, s) != s.truth
                learn!(net, opt, prefix(s.features), s.labels)
                updates += 1
            end
            if n in budgets
                for q in query
                    push!(rows, (; arm, n, updates, id=q.id, hyp=decode(model, q)))
                end
            end
        end
    end
    return rows
end

function score_curves(out, samples, writers, curves)
    refs = joinpath(out, "refs.tsv")
    write(refs, join("$(s.id)\t$(s.truth)\n" for s in samples))
    owner = Dict(s.id => w for (s,w) in zip(samples, writers))
    rows = reduce(vcat, curves)
    counts = NamedTuple[]
    for (arm,n) in unique((r.arm,r.n) for r in rows)
        subset = filter(r -> r.arm == arm && r.n == n, rows)
        updates = Dict(r.id => r.updates for r in subset)
        length(updates) == length(subset) == length(samples) || error("incomplete curve")
        hyps = joinpath(out, "$arm-$n.tsv")
        write(hyps, join("$(r.id)\t$(r.hyp)\n" for r in subset))
        for line in readlines(`$INKREC score $refs $hyps --per-sample`)[2:end]
            f = split(line, '\t')
            isempty(f[1]) && continue
            f[4] == "0" || error("missing prediction")
            id = parse(Int, f[1])
            push!(counts, (; arm, n, id, updates=updates[id], writer=owner[id], variant=f[2],
                           edits=parse.(Int, f[[5,6,8,9]])))
        end
    end
    write(joinpath(out, "counts.json"), JSON.json(counts))
    for variant in ("strict", "lenient"), (arm,n) in unique((r.arm,r.n) for r in rows)
        selected = filter(c -> c.arm == arm && c.n == n && c.variant == variant, counts)
        length(selected) == length(samples) || error("incomplete scores")
        tally = sum(c.edits for c in selected)
        mean_updates = sum(c.updates for c in selected) / length(selected)
        println(variant, " ", arm, " ", n, " ", tally, " updates=", mean_updates)
    end
end

function study(bundle, corpus, out; splits=keys(INDEX_HASH))
    BLAS.set_num_threads(1)
    weights = joinpath(bundle, "model.safetensors")
    labels = joinpath(bundle, "model.alphabet.txt")
    model_sha256, alphabet_sha256 = digest(weights), digest(labels)
    model_sha256 == "7e200d346d6b86a0ca2376a314a8caf0cbdbed212b7410d3cd3304c421d45669" ||
        error("expected research preview")
    alphabet_sha256 == "1901880b3fe77d0e58fa06d7ca9c3b0ba8700be48b329818a0d55c7c8a7d6231" ||
        error("wrong alphabet")
    chars = only.(readlines(labels)[1:end-1])
    classes = Dict(c => i for (i,c) in enumerate(chars))
    seed = 1729
    base = CtcModel(length(chars)+1; seed)
    restore!(base, weights)
    mkdir(out)
    # The general indexes() helper would open both test indexes.
    for split in splits
        hash = INDEX_HASH[split]
        index = joinpath(corpus, string(split), "en", "index.jsonl")
        digest(index) == hash || error("expected frozen NLUK v1 index")
        rows = JSON.parse.(readlines(index))
        entries = [Entry(r["id"], joinpath(corpus,r["path"]), "en", r["hand"]) for r in rows]
        config = FeatureConfig(step=0.15f0)
        samples = load_samples(entries, config, classes; y_up=true)
        writers = [r["writer"] for r in rows]
        groups = [samples[writers .== w] for w in unique(writers)]
        budgets = split == :valid ? [1,5,10,20,28] : [1,5,10,20,28,56]
        dir = mkdir(joinpath(out, string(split)))
        settings = (; bundle, corpus, model_sha256, alphabet_sha256, index_sha256=hash,
                    script_sha256=digest(@__FILE__), inkrec_sha256=digest(INKREC),
                    julia=string(VERSION), flux=string(pkgversion(Flux)), threads=Threads.nthreads(),
                    blas_threads=1, config, y_up=true, decoder="greedy", optimizer="Adam",
                    batch_size=1, arms=ARMS, budgets, folds=5, seed, frames=sum(frames,samples),
                    controls=split == :valid ? ["next writer", "current errors"] : String[],
                    ink_sha256=bytes2hex(SHA.sha256(join(digest(e.path) for e in entries))))
        write(joinpath(dir, "run.json"), JSON.json(settings))
        println(split, " ", length(groups), " writers")
        flush(stdout)
        curves = Vector{Vector}(undef, length(groups))
        Threads.@threads for i in eachindex(groups)
            other = split == :valid ? groups[mod1(i+1, length(groups))] : nothing
            curves[i] = writer_curve(base, groups[i], [chars; '\0'], seed+i, budgets; other)
        end
        score_curves(dir, samples, writers, curves)
        flush(stdout)
    end
end

if abspath(PROGRAM_FILE) == @__FILE__
    length(ARGS) == 3 || error("writer.jl PREVIEW PLUCOLL NEW_OUT")
    study(ARGS...)
end
