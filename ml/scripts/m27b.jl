# M2.7b. Retrain the line model with digits, numbers and inline symbols
# (ADR 0026, ml/recipes/m2.7b.toml). Warm start each seed from its M2.4d
# `french` checkpoint (seed 27 is the M2.5 preview):
#   - the alphabet grows from 125 scalars to 132 with * < = > ^ × °; classes
#     stay sorted by code point with the blank last, so the head rows are
#     copied by scalar, never by index; new rows start silent (zero weights,
#     the smallest existing bias minus 1);
#   - six epochs of the M2.4d continuation (2,310 real PluColl words, 770
#     French and 385 English tablet lines, Adam 0.001, batch 32, clip 5, last
#     epoch kept), with a quarter of the samples drawn from a numeric and
#     mixed tablet corpus (data/texts-numeric.toml);
#   - arm "numeric-special" adds the M2.6b continuation share of special
#     words (200 French, 100 English) before the numeric quarter is sized.
# All ink, real and synthetic, is read in the `strokes` mark order that
# recognition uses by default. See eval/reports/m2.7b-retrain.md.
include("m26b.jl")

const M27B_ADD = ['*', '<', '=', '>', '^', '×', '°']
const M27B_ARMS = [
    "numeric" => (; special = (0, 0)),
    "numeric-special" => (; special = (200, 100)),
]
const NUMERIC_SHARE = 1 / 4
const NUMERIC_OFFSET = 2_000_000

# Sorted union of the base scalars and the additions, which must be new.
function extended_alphabet(old, add)
    issorted(old) && allunique(old) || error("base alphabet must be sorted and unique")
    any(in(old), add) && error("an added scalar is already in the alphabet")
    return sort!([old; add])
end

# A model over `new` (blank last) with the encoder of `base` and its head
# rows copied by scalar. New rows have zero weights and the smallest
# existing bias minus 1: a constant logit under every trained one.
function widen(base::CtcModel, old, new)
    W, b = base.head.weight, base.head.bias
    size(W, 1) == length(old) + 1 || error("base head does not match its alphabet")
    issubset(old, new) && issorted(new) && allunique(new) || error("new alphabet must extend the base")
    row = Dict(c => i for (i, c) in enumerate(old))
    weight = zeros(eltype(W), length(new) + 1, size(W, 2))
    bias = fill(minimum(b) - 1, length(new) + 1)
    for (j, c) in enumerate(new)
        i = get(row, c, 0)
        i == 0 && continue
        weight[j, :] = W[i, :]
        bias[j] = b[i]
    end
    weight[end, :] = W[end, :]
    bias[end] = b[end]
    return CtcModel(deepcopy(base.encoder), Flux.Dense(weight, bias))
end

# Greedy readings of `model` over `chars` (blank last), one per sample.
function readings(model, samples, chars)
    alphabet = [chars; '\0']
    out = Vector{String}(undef, length(samples))
    Threads.@threads for j in eachindex(samples)
        out[j] = ctc_greedy_decode(model(samples[j].features), alphabet; blank = length(alphabet))
    end
    return out
end

# Number of samples whose greedy reading differs between the base and the
# widened model. Labels index the base alphabet; only features are read.
function identity_changes(base, model, samples, old, new)
    return count(readings(base, samples, old) .!= readings(model, samples, new))
end

# Numeric samples so that they form `share` of the whole continuation, half
# French (rounded up) and half English.
function numeric_counts(others, share)
    n = round(Int, share * others / (1 - share))
    return (cld(n, 2), fld(n, 2))
end

# Seeded draw of `counts` (French, English) samples from a shuffled pool.
function draw(pool, language, counts, rng)
    shuffled = shuffle!(rng, copy(pool))
    take(l, n) = filter(s -> language(s) == l, shuffled)[1:n]
    return [take("fr", counts[1]); take("en", counts[2])]
end

# Training labels may not repeat a validation or test prompt of the numeric
# registers. The registers drop exact duplicates only, so a few training
# prompts are spacing variants of held-out ones ("7*10" and "7 * 10"):
# remove those samples from the training pool.
function without_heldout(train, heldout)
    key(t) = filter(!isspace, t)
    forbidden = Set(key(t) for t in heldout)
    return filter(s -> !(key(s.truth) in forbidden), train)
end

# Every prompt of a register, whatever its split.
function register_prompts(texts)
    paths = [m[1] for m in eachmatch(r"\npath = \"([^\"]+)\"", read(texts, String))]
    return reduce(vcat, readlines(joinpath(dirname(texts), p)) for p in paths)
end

function check_base(dir, seed, chars)
    run = JSON.parsefile(joinpath(dir, "run.json"))
    weights = joinpath(dir, "model.safetensors")
    run["best"]["sha256"] == digest(weights) && run["settings"]["seed"] == seed &&
        run["settings"]["recipe"] == "french" && run["best"]["epoch"] == 6 &&
        readlines(joinpath(dir, "model.alphabet.txt")) == [string.(chars); "<blank>"] ||
        error("unexpected M2.4d french checkpoint for seed $seed")
    return weights
end

function m27b(synth, numeric, special, real, list, texts, prior, out, seed, names;
              mode = :strokes, epochs = 6)
    BLAS.set_num_threads(1)
    threads = Threads.nthreads()
    threads <= 4 || error("use at most four threads")
    excluded = exclusions(list)
    numeric_texts = joinpath(ROOT, "data", "texts-numeric.toml")
    eval_texts = joinpath(ROOT, "data", "texts-numeric-eval.toml")
    special_texts = joinpath(ROOT, "data", "texts-special.toml")
    corpora = Dict{String,Any}()
    for (name, dir, register) in (("tablet", synth, texts), ("numeric", numeric, numeric_texts),
                                  ("special", special, special_texts))
        path = joinpath(dir, "manifest.json")
        manifest = JSON.parsefile(path)
        manifest["exclude_nluk_tokens"]["sha256"] == NLUK_SHA &&
            manifest["texts_sha256"] == digest(register) || error("unexpected $name corpus")
        groups, hashes = indexes(dir, manifest)
        corpora[name] = (; dir, manifest, groups, hashes, sha256 = digest(path))
    end
    hands = corpora["tablet"].manifest["hands"]
    all(corpora[k].manifest["hands"] == hands for k in ("numeric", "special")) ||
        error("corpora must share the hand split")
    old = repertoire(texts)
    chars = extended_alphabet(old, M27B_ADD)
    length(chars) + 1 == 133 || error("expected 133 classes")
    issubset(repertoire(numeric_texts), chars) || error("numeric register needs more classes")
    classes = Dict(c => i for (i, c) in enumerate(chars))
    config = FeatureConfig(step = 0.15f0)
    plain = arranger(Dict{Symbol,Dict{Int,Matrix{UInt32}}}(), Dict{Int,Symbol}(), mode)
    load(name, split) = load_samples(corpora[name].groups[split], config, classes; reorder = plain)
    unit(name) = Dict(row["id"] => (lang, row["unit"]) for lang in LANGUAGES
                      for line in eachline(joinpath(corpora[name].dir, "train", lang, "index.jsonl"))
                      for row in (JSON.parse(line),))
    ordered, dev, data = adaptation_data(real, config, classes, seed, excluded; reorder = plain)
    train, valid = load("tablet", "train"), load("tablet", "valid")
    loaded = [Sample(s.id + NUMERIC_OFFSET, s.truth, s.features, s.labels)
              for s in load("numeric", "train")]
    numeric_pool = without_heldout(loaded, [heldout_prompts(numeric_texts);
                                            register_prompts(eval_texts)])
    numeric_units = unit("numeric")
    audit = Dict("tablet" => audit_text((s.truth for s in [train; valid]), excluded),
                 "numeric" => audit_text((s.truth for s in numeric_pool), excluded),
                 "numeric_heldout_dropped" => length(loaded) - length(numeric_pool))

    dir = joinpath(prior, string(seed), "french")
    weights = check_base(dir, seed, old)
    base = CtcModel(length(old) + 1; layers = 3, hidden = 64, seed)
    restore!(base, weights)
    model = widen(base, old, chars)
    # Silent new rows: the widened model reads every validation sample as
    # the base does before any update.
    probe_set = [valid; dev]
    changes = identity_changes(base, model, probe_set, old, chars)
    changes == 0 || error("$changes validation readings change after widening")
    println("identity: 0 of $(length(probe_set)) validation readings change")

    common = (; synth, synth_sha256 = corpora["tablet"].sha256, synth_indexes = corpora["tablet"].hashes,
              numeric, numeric_sha256 = corpora["numeric"].sha256,
              numeric_indexes = corpora["numeric"].hashes,
              special, special_sha256 = corpora["special"].sha256,
              special_indexes = corpora["special"].hashes,
              texts, texts_sha256 = digest(texts), numeric_texts_sha256 = digest(numeric_texts),
              numeric_eval_texts_sha256 = digest(eval_texts), excluded_sha256 = NLUK_SHA,
              julia = string(VERSION), flux = string(pkgversion(Flux)),
              training_commit = readchomp(`git -C $ROOT rev-parse HEAD`),
              script_sha256 = digest(@__FILE__), recipe_sha256 = digest(joinpath(ROOT, "ml", "recipes", "m2.7b.toml")),
              seed, threads, blas_threads = 1, config, layers = 3, hidden = 64, optimizer = "Adam",
              batch_size = 32, clip_norm = 5f0, fixed_epochs = true, decoder = "greedy",
              mark_order = mode, base_sha256 = digest(weights), added = String(M27B_ADD),
              warm_start = "copy-by-scalar; new rows weight 0, bias min-1",
              identity_samples = length(probe_set), identity_changes = changes, audit,
              epochs, learning_rate = 0.001f0, patience = max(epochs, 1))
    # The M2.4d French replay, drawn exactly as M2.4d drew it.
    replay = replay_subset(shuffle!(Xoshiro(seed), copy(train)), unit("tablet"),
                           Dict(RETENTION_GRID)["french"])
    real_count = 2310
    for name in names
        arm = Dict(M27B_ARMS)[name]
        specials = Sample[]
        if sum(arm.special) > 0
            # The M2.6b continuation draw of special words.
            pool = [Sample(s.id + SPECIAL_OFFSET, s.truth, s.features, s.labels)
                    for s in load("special", "train")]
            sunits = unit("special")
            specials = draw(pool, s -> sunits[s.id - SPECIAL_OFFSET][1], arm.special, Xoshiro(seed + 2))
            audit_special(specials, heldout_prompts(texts), excluded)
        end
        others = real_count + length(replay) + length(specials)
        counts = numeric_counts(others, NUMERIC_SHARE)
        numbers = draw(numeric_pool, s -> numeric_units[s.id - NUMERIC_OFFSET][1], counts,
                       Xoshiro(seed + 3))
        training = [ordered[1:real_count]; replay; specials; numbers]
        println(name)
        opts = (; common..., data..., arm = name, real_count, special_counts = arm.special,
                numeric_counts = counts, frames = sum(frames, training),
                special_ids = [s.id for s in specials], numeric_ids = [s.id for s in numbers],
                out = joinpath(out, string(seed), name), train_ids = [s.id for s in training],
                valid_ids = [s.id for s in dev])
        fit_samples!(deepcopy(model), opts, training, dev, chars, config, "inkcommons/m27b-$name")
    end
end

if abspath(PROGRAM_FILE) == @__FILE__
    length(ARGS) >= 10 ||
        error("m27b.jl TABLET NUMERIC SPECIAL PLUCOLL NLUK.txt TEXTS.toml M24D OUT SEED ARM...")
    m27b(ARGS[1:8]..., parse(Int, ARGS[9]), ARGS[10:end])
end
