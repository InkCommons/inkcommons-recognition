# M2.9. Real handwriting: delayed marks and shapes (ml/recipes/m2.9.toml).
# Warm start each seed from its M2.8 arm (b) checkpoint (133 classes; seed 27
# is the published m2.8-preview) and continue with the M2.8 (b) mix: 2,310
# PluColl words, the M2.4d French tablet replay, 300 special words, a
# quarter of numeric samples and the M2.8 robust quarter, drawn as M2.8 drew
# them. Every arm sees the same sample ids:
#   "control": the M2.8 (b) training set again (six more epochs);
#   "delayed": the special words, the numeric samples and the robust quarter
#              replaced by their M2.9 twins (inksynth [delayed]: 5 written
#              body then bar, marks moved, rotated and resized, school
#              letter forms), and a seeded share of those twins rewritten
#              from truth spans with every mark after its word (school
#              order) or right after its letter (M2.6b machinery);
#   "start":   the "delayed" data read with line features v2 (ADR 0035,
#              rejected after this run). Version 2 left the format, so this
#              arm only runs from commit 70d040d, the commit of the run.
# Six epochs, Adam 0.001, batch 32, clip 5, last epoch kept, `strokes` mark
# order. See eval/reports/m2.9-real-delayed-marks.md.
include("m28.jl")

const M29_ARMS = ["control", "delayed", "start"]
# School and letter shares of the M2.9 twins in the delayed arms.
const M29_ORDERS = (1 / 6, 1 / 3)
const M29_OFFSET = 4_000_000
# First 16 hex digits of each M2.8 (b) checkpoint (eval/reports/m2.8-robustness.md).
const M28_BASES = Dict(7 => "0719eef01f326706", 17 => "608e5fee55a6130d", 27 => "1dba15855c0857e0")

# `twin` must be `plain` plus one config section: same register, hands and
# sample layout.
function check_twin_of(plain, twin, key)
    p, t = plain.manifest, twin.manifest
    config = copy(t["config"])
    pop!(config, key, nothing) === nothing && error("$(twin.dir) has no [$key]")
    config == p["config"] || error("$(twin.dir) config differs from $(plain.dir) beyond [$key]")
    for k in ("texts_sha256", "hands", "counts", "samples")
        get(t, k, nothing) == get(p, k, nothing) || error("$(twin.dir) differs from $(plain.dir) in $k")
    end
    for split in ("train", "valid", "test")
        [(e.id, e.hand, e.language, relpath(e.path, plain.dir)) for e in plain.groups[split]] ==
            [(e.id, e.hand, e.language, relpath(e.path, twin.dir)) for e in twin.groups[split]] ||
            error("$(twin.dir) $split index is not the layout of $(plain.dir)")
    end
    return true
end

function check_m28(dir, seed, chars)
    run = JSON.parsefile(joinpath(dir, "run.json"))
    weights = joinpath(dir, "model.safetensors")
    sha = digest(weights)
    startswith(sha, M28_BASES[seed]) && run["best"]["sha256"] == sha &&
        run["settings"]["seed"] == seed && run["settings"]["arm"] == "robust" &&
        readlines(joinpath(dir, "model.alphabet.txt")) == [string.(chars); "<blank>"] ||
        error("unexpected M2.8 (b) checkpoint for seed $seed")
    return weights
end

# Twins keep the prompt exactly: [delayed] never changes a label.
function check_same_truth(plain, twins)
    length(plain) == length(twins) || error("unpaired twins")
    all(p.truth == t.truth for (p, t) in zip(plain, twins)) || error("a twin changed its prompt")
    return true
end

# The M2.9 mix of one seed, drawn exactly as M2.9 drew it (shared with M2.11,
# ml/scripts/m2_11.jl): `v1` holds the control data, `delayed1` the delayed
# arm's (built only if `delayed`).
function m29_mix(synth, robust28, robust29, numeric, numeric29, special, special29, real, list, texts,
                 seed; delayed = true, mode = :strokes, dev_ink = true)
    BLAS.set_num_threads(1)
    threads = Threads.nthreads()
    threads <= 4 || error("use at most four threads")
    excluded = exclusions(list)
    numeric_texts = joinpath(ROOT, "data", "texts-numeric.toml")
    eval_texts = joinpath(ROOT, "data", "texts-numeric-eval.toml")
    special_texts = joinpath(ROOT, "data", "texts-special.toml")
    recipe = joinpath(ROOT, "ml", "recipes", "m2.9.toml")
    corpora = Dict(name => load_corpus(dir, register)
                   for (name, dir, register) in (("tablet", synth, texts), ("robust28", robust28, texts),
                                                 ("robust29", robust29, texts),
                                                 ("numeric", numeric, numeric_texts),
                                                 ("numeric29", numeric29, numeric_texts),
                                                 ("special", special, special_texts),
                                                 ("special29", special29, special_texts)))
    hands = corpora["tablet"].manifest["hands"]
    all(c.manifest["hands"] == hands for c in values(corpora)) || error("corpora must share the hand split")
    check_twin(corpora["tablet"], corpora["robust28"])
    check_twin_of(corpora["robust28"], corpora["robust29"], "delayed")
    check_twin_of(corpora["numeric"], corpora["numeric29"], "delayed")
    check_twin_of(corpora["special"], corpora["special29"], "delayed")
    chars = extended_alphabet(repertoire(texts), M27B_ADD)
    length(chars) + 1 == 133 || error("expected 133 classes")
    classes = Dict(c => i for (i, c) in enumerate(chars))
    unit(name) = Dict(row["id"] => (lang, row["unit"]) for lang in LANGUAGES
                      for line in eachline(joinpath(corpora[name].dir, "train", lang, "index.jsonl"))
                      for row in (JSON.parse(line),))
    # Truth orders of the M2.9 twins, assigned once per seed and corpus.
    orders = Dict(name => Dict(k => truth_orders(corpora[name].dir, "train", k) for k in (:school, :letter))
                  for name in ("robust29", "numeric29", "special29"))
    salts = Dict("robust29" => 11, "numeric29" => 13, "special29" => 17)

    # Every draw below depends on the seed only, so both feature versions
    # get the same sample ids.
    function build(config, assigned)
        plain = arranger(Dict{Symbol,Dict{Int,Matrix{UInt32}}}(), Dict{Int,Symbol}(), mode)
        load(entries; reorder = plain) = load_samples(entries, config, classes; reorder)
        ordered, dev, data = adaptation_data(real, config, classes, seed, excluded; reorder = plain, dev_ink)
        train = load(corpora["tablet"].groups["train"])
        replay = replay_subset(shuffle!(Xoshiro(seed), copy(train)), unit("tablet"),
                               Dict(RETENTION_GRID)["french"])
        pool = [Sample(s.id + SPECIAL_OFFSET, s.truth, s.features, s.labels)
                for s in load(corpora["special"].groups["train"])]
        sunits = unit("special")
        specials = draw(pool, s -> sunits[s.id - SPECIAL_OFFSET][1], (200, 100), Xoshiro(seed + 2))
        audit_special(specials, heldout_prompts(texts), excluded)
        loaded = [Sample(s.id + NUMERIC_OFFSET, s.truth, s.features, s.labels)
                  for s in load(corpora["numeric"].groups["train"])]
        numeric_pool = without_heldout(loaded, [heldout_prompts(numeric_texts); register_prompts(eval_texts)])
        nunits = unit("numeric")
        real_count = 2310
        others = real_count + length(replay) + length(specials)
        counts = numeric_counts(others, NUMERIC_SHARE)
        numbers = draw(numeric_pool, s -> nunits[s.id - NUMERIC_OFFSET][1], counts, Xoshiro(seed + 3))
        base = [ordered[1:real_count]; replay]
        share_counts = numeric_counts(length(base) + length(specials) + length(numbers), M28_SHARE)
        ids = share_ids(corpora["tablet"].groups["train"], Set(s.id for s in replay), share_counts,
                        Xoshiro(seed + 4))
        entries(name) = Dict(e.id => e for e in corpora[name].groups["train"])
        quarter = [Sample(s.id + ROBUST_OFFSET, s.truth, s.features, s.labels)
                   for s in load([entries("robust28")[id] for id in ids])]
        # Twins of the same ids, with truth orders where assigned.
        twin(name, ids, offset) = [Sample(s.id + offset, s.truth, s.features, s.labels)
                                   for s in load([entries(name)[id] for id in ids];
                                                 reorder = arranger(orders[name], assigned[name], mode))]
        special_ids = [s.id - SPECIAL_OFFSET for s in specials]
        numeric_ids = [s.id - NUMERIC_OFFSET for s in numbers]
        twins = (; special = twin("special29", special_ids, M29_OFFSET + SPECIAL_OFFSET),
                 numeric = twin("numeric29", numeric_ids, M29_OFFSET + NUMERIC_OFFSET),
                 quarter = twin("robust29", ids, M29_OFFSET + ROBUST_OFFSET))
        check_same_truth(specials, twins.special)
        check_same_truth(numbers, twins.numeric)
        check_same_truth(quarter, twins.quarter)
        return (; dev, data, base, specials, numbers, quarter, twins, ids, special_ids, numeric_ids,
                counts, share_counts, real_count, numeric_pool, loaded)
    end
    assigned = Dict(name => Dict{Int,Symbol}() for name in keys(salts))
    v1 = build(FeatureConfig(step = 0.15f0), assigned)
    # Orders apply to the twins actually drawn, so the shares are exact.
    for (name, ids) in (("special29", v1.special_ids), ("numeric29", v1.numeric_ids), ("robust29", v1.ids))
        assigned[name] = order_shares([(; id) for id in ids], M29_ORDERS, seed, salts[name])
    end
    delayed1 = delayed ? build(FeatureConfig(step = 0.15f0), assigned) : nothing
    variants = Dict{String,Int}()
    for (name, ids) in (("special29", v1.special_ids), ("numeric29", v1.numeric_ids), ("robust29", v1.ids))
        wanted = Set(ids)
        for lang in LANGUAGES, line in eachline(joinpath(corpora[name].dir, "train", lang, "index.jsonl"))
            row = JSON.parse(line)
            row["id"] in wanted || continue
            key = name * ":" * (isempty(row["variants"]) ? "none" : join(sort(row["variants"]), "+"))
            variants[key] = get(variants, key, 0) + 1
        end
    end
    audit = Dict("numeric" => audit_text((s.truth for s in v1.numeric_pool), excluded),
                 "numeric_heldout_dropped" => length(v1.loaded) - length(v1.numeric_pool),
                 "twin_variants" => variants,
                 "orders" => Dict(n => Dict(string(k) => count(==(k), values(a)) for k in (:school, :letter))
                                  for (n, a) in assigned))

    return (; threads, excluded, numeric_texts, eval_texts, recipe, corpora, chars, v1, delayed1, audit)
end

function m29(synth, robust28, robust29, numeric, numeric29, special, special29, real, list, texts,
             prior, out, seed, names; mode = :strokes, epochs = 6)
    issubset(names, M29_ARMS) || error("arms: $(join(M29_ARMS, ", "))")
    "start" in names && error("the start arm read line features v2 (ADR 0035, rejected): run it from commit 70d040d")
    (; threads, excluded, numeric_texts, eval_texts, recipe, corpora, chars, v1, delayed1, audit) =
        m29_mix(synth, robust28, robust29, numeric, numeric29, special, special29, real, list, texts, seed;
                delayed = "delayed" in names, mode)
    dir = joinpath(prior, string(seed), "robust")
    weights = check_m28(dir, seed, chars)
    model = CtcModel(length(chars) + 1; layers = 3, hidden = 64, seed)
    restore!(model, weights)
    hashes(name) = (; dir = corpora[name].dir, sha256 = corpora[name].sha256, indexes = corpora[name].hashes)
    common = (; synth = hashes("tablet"), robust28 = hashes("robust28"), robust29 = hashes("robust29"),
              numeric = hashes("numeric"), numeric29 = hashes("numeric29"),
              special = hashes("special"), special29 = hashes("special29"),
              delayed = corpora["robust29"].manifest["config"]["delayed"],
              texts, texts_sha256 = digest(texts), numeric_texts_sha256 = digest(numeric_texts),
              numeric_eval_texts_sha256 = digest(eval_texts), excluded_sha256 = NLUK_SHA,
              julia = string(VERSION), flux = string(pkgversion(Flux)),
              training_commit = readchomp(`git -C $ROOT rev-parse HEAD`),
              script_sha256 = digest(@__FILE__), recipe_sha256 = digest(recipe),
              seed, threads, blas_threads = 1, layers = 3, hidden = 64, optimizer = "Adam",
              batch_size = 32, clip_norm = 5f0, fixed_epochs = true, decoder = "greedy",
              mark_order = mode, base_sha256 = digest(weights), warm_start = "M2.8 (b) checkpoint, unchanged",
              audit, epochs, learning_rate = 0.001f0, patience = max(epochs, 1), real_count = v1.real_count,
              special_counts = (200, 100), numeric_counts = v1.counts, share = M28_SHARE,
              share_counts = v1.share_counts, share_ids = v1.ids, special_ids = v1.special_ids,
              numeric_ids = v1.numeric_ids, orders_share = M29_ORDERS)
    for name in names
        d, config = name == "control" ? (v1, FeatureConfig(step = 0.15f0)) : (delayed1, FeatureConfig(step = 0.15f0))
        training = name == "control" ? [d.base; d.specials; d.numbers; d.quarter] :
                   [d.base; d.twins.special; d.twins.numeric; d.twins.quarter]
        println(name)
        opts = (; common..., d.data..., arm = name, config, frames = sum(frames, training),
                out = joinpath(out, string(seed), name), train_ids = [s.id for s in training],
                valid_ids = [s.id for s in d.dev])
        fit_samples!(deepcopy(model), opts, training, d.dev, chars, config, "inkcommons/m29-$name")
    end
end

if abspath(PROGRAM_FILE) == @__FILE__
    length(ARGS) >= 14 ||
        error("m29.jl TABLET ROBUST28 ROBUST29 NUMERIC NUMERIC29 SPECIAL SPECIAL29 PLUCOLL NLUK.txt TEXTS.toml M28 OUT SEED ARM...")
    m29(ARGS[1:12]..., parse(Int, ARGS[13]), ARGS[14:end])
end
