# M2.8. Robustness to everyday ink (ml/recipes/m2.8.toml). Warm start each
# seed from its M2.7b arm (b) checkpoint (133 classes, seed 27 is the
# candidate behind the demo) and continue with the M2.7b (b) mix:
#   - 2,310 real PluColl words, the M2.4d French tablet replay, 200 French
#     and 100 English special words, a quarter of numeric samples, drawn
#     as M2.7b drew them (the numeric registers are the M2.7e fixed ones);
#   - plus one more quarter of the continuation, the same tablet sample ids
#     in both arms, outside the replay:
#       "control": the plain M2.4c tablet samples (extra epochs and data);
#       "robust":  their twins from the robust corpus (inksynth
#                  [robustness], data/synth/m28/robust.toml): same prompts,
#                  hands, writers and engine seeds, with capitals, print-like
#                  letters, pen lifts and mouse-like capture.
# Six epochs, Adam 0.001, batch 32, clip 5, last epoch kept, `strokes` mark
# order, as in M2.7b. See eval/reports/m2.8-robustness.md.
include("m27b.jl")

const M28_ARMS = ["control", "robust"]
const M28_SHARE = 1 / 4
const ROBUST_OFFSET = 3_000_000
# First 16 hex digits of each base checkpoint (eval/reports/m2.7b-retrain.md).
const M27B_BASES = Dict(7 => "edf66170e47433fd", 17 => "1fcc419d8dd94b59", 27 => "c7d8b57b50e8e9b4")

# Ids of `count` (French, English) training samples outside `used`, drawn
# once per seed so both arms see the same prompts, writers and hands.
function share_ids(entries, used, counts, rng)
    free = shuffle!(rng, sort!([e.id for e in entries if !(e.id in used)]))
    language = Dict(e.id => e.language for e in entries)
    take(l, n) = filter(id -> language[id] == l, free)[1:n]
    return [take("fr", counts[1]); take("en", counts[2])]
end

# The robust corpus must be a twin of the tablet corpus: the same config
# apart from [robustness], the same register, hands and sample layout.
function check_twin(tablet, robust)
    t, r = tablet.manifest, robust.manifest
    config = copy(r["config"])
    pop!(config, "robustness", nothing) === nothing && error("robust corpus has no [robustness]")
    config == t["config"] || error("robust corpus config differs from the tablet corpus")
    for key in ("texts_sha256", "hands", "counts", "samples", "exclude_nluk_tokens")
        r[key] == t[key] || error("robust corpus differs from the tablet corpus in $key")
    end
    for split in ("train", "valid", "test")
        [(e.id, e.hand, e.language, relpath(e.path, tablet.dir)) for e in tablet.groups[split]] ==
            [(e.id, e.hand, e.language, relpath(e.path, robust.dir)) for e in robust.groups[split]] ||
            error("robust $split index is not the tablet layout")
    end
    return true
end

# Twins carry the same prompt, up to a capital first letter.
function check_pairs(plain, twins)
    length(plain) == length(twins) || error("unpaired twins")
    for (p, t) in zip(plain, twins)
        t.id == p.id + ROBUST_OFFSET && lowercase(t.truth) == lowercase(p.truth) ||
            error("twin $(t.id) does not match sample $(p.id)")
    end
    return count(((p, t),) -> p.truth != t.truth, zip(plain, twins))
end

function check_m27b(dir, seed, chars)
    run = JSON.parsefile(joinpath(dir, "run.json"))
    weights = joinpath(dir, "model.safetensors")
    sha = digest(weights)
    startswith(sha, M27B_BASES[seed]) && run["best"]["sha256"] == sha &&
        run["settings"]["seed"] == seed && run["settings"]["arm"] == "numeric-special" &&
        readlines(joinpath(dir, "model.alphabet.txt")) == [string.(chars); "<blank>"] ||
        error("unexpected M2.7b (b) checkpoint for seed $seed")
    return weights
end

function load_corpus(dir, register)
    path = joinpath(dir, "manifest.json")
    manifest = JSON.parsefile(path)
    manifest["exclude_nluk_tokens"]["sha256"] == NLUK_SHA &&
        manifest["texts_sha256"] == digest(register) || error("unexpected corpus $dir")
    groups, hashes = indexes(dir, manifest)
    return (; dir, manifest, groups, hashes, sha256 = digest(path))
end

function m28(synth, robust, numeric, special, real, list, texts, prior, out, seed, names;
             mode = :strokes, epochs = 6)
    BLAS.set_num_threads(1)
    threads = Threads.nthreads()
    threads <= 4 || error("use at most four threads")
    issubset(names, M28_ARMS) || error("arms: $(join(M28_ARMS, ", "))")
    excluded = exclusions(list)
    numeric_texts = joinpath(ROOT, "data", "texts-numeric.toml")
    eval_texts = joinpath(ROOT, "data", "texts-numeric-eval.toml")
    special_texts = joinpath(ROOT, "data", "texts-special.toml")
    recipe = joinpath(ROOT, "ml", "recipes", "m2.8.toml")
    corpora = Dict(name => load_corpus(dir, register)
                   for (name, dir, register) in (("tablet", synth, texts), ("robust", robust, texts),
                                                 ("numeric", numeric, numeric_texts),
                                                 ("special", special, special_texts)))
    hands = corpora["tablet"].manifest["hands"]
    all(corpora[k].manifest["hands"] == hands for k in ("numeric", "special", "robust")) ||
        error("corpora must share the hand split")
    check_twin(corpora["tablet"], corpora["robust"])
    chars = extended_alphabet(repertoire(texts), M27B_ADD)
    length(chars) + 1 == 133 || error("expected 133 classes")
    issubset(repertoire(numeric_texts), chars) || error("numeric register needs more classes")
    classes = Dict(c => i for (i, c) in enumerate(chars))
    config = FeatureConfig(step = 0.15f0)
    plain = arranger(Dict{Symbol,Dict{Int,Matrix{UInt32}}}(), Dict{Int,Symbol}(), mode)
    load(entries) = load_samples(entries, config, classes; reorder = plain)
    load(name, split) = load(corpora[name].groups[split])
    unit(name) = Dict(row["id"] => (lang, row["unit"]) for lang in LANGUAGES
                      for line in eachline(joinpath(corpora[name].dir, "train", lang, "index.jsonl"))
                      for row in (JSON.parse(line),))

    # The M2.7b (b) continuation, drawn as M2.7b drew it.
    ordered, dev, data = adaptation_data(real, config, classes, seed, excluded; reorder = plain)
    train = load("tablet", "train")
    replay = replay_subset(shuffle!(Xoshiro(seed), copy(train)), unit("tablet"),
                           Dict(RETENTION_GRID)["french"])
    pool = [Sample(s.id + SPECIAL_OFFSET, s.truth, s.features, s.labels) for s in load("special", "train")]
    sunits = unit("special")
    specials = draw(pool, s -> sunits[s.id - SPECIAL_OFFSET][1], (200, 100), Xoshiro(seed + 2))
    audit_special(specials, heldout_prompts(texts), excluded)
    loaded = [Sample(s.id + NUMERIC_OFFSET, s.truth, s.features, s.labels) for s in load("numeric", "train")]
    numeric_pool = without_heldout(loaded, [heldout_prompts(numeric_texts); register_prompts(eval_texts)])
    nunits = unit("numeric")
    real_count = 2310
    others = real_count + length(replay) + length(specials)
    counts = numeric_counts(others, NUMERIC_SHARE)
    numbers = draw(numeric_pool, s -> nunits[s.id - NUMERIC_OFFSET][1], counts, Xoshiro(seed + 3))
    base_mix = [ordered[1:real_count]; replay; specials; numbers]

    # The M2.8 quarter: the same ids in both arms.
    share_counts = numeric_counts(length(base_mix), M28_SHARE)
    ids = share_ids(corpora["tablet"].groups["train"], Set(s.id for s in replay), share_counts,
                    Xoshiro(seed + 4))
    by_id = Dict(s.id => s for s in train)
    extra_plain = [by_id[id] for id in ids]
    robust_entries = Dict(e.id => e for e in corpora["robust"].groups["train"])
    extra_robust = [Sample(s.id + ROBUST_OFFSET, s.truth, s.features, s.labels)
                    for s in load([robust_entries[id] for id in ids])]
    capitals = check_pairs(extra_plain, extra_robust)
    issubset(Set(c for s in extra_robust for c in s.truth), Set(chars)) || error("robust label outside the alphabet")
    variants = Dict{String,Int}()
    for lang in LANGUAGES, line in eachline(joinpath(robust, "train", lang, "index.jsonl"))
        row = JSON.parse(line)
        row["id"] in ids || continue
        key = isempty(row["variants"]) ? "none" : join(row["variants"], "+")
        variants[key] = get(variants, key, 0) + 1
    end
    audit = Dict("tablet" => audit_text((s.truth for s in [train; extra_robust]), excluded),
                 "numeric" => audit_text((s.truth for s in numeric_pool), excluded),
                 "numeric_heldout_dropped" => length(loaded) - length(numeric_pool),
                 "robust_capitals" => capitals, "robust_variants" => variants)

    dir = joinpath(prior, string(seed), "numeric-special")
    weights = check_m27b(dir, seed, chars)
    model = CtcModel(length(chars) + 1; layers = 3, hidden = 64, seed)
    restore!(model, weights)
    common = (; synth, synth_sha256 = corpora["tablet"].sha256, synth_indexes = corpora["tablet"].hashes,
              robust, robust_sha256 = corpora["robust"].sha256, robust_indexes = corpora["robust"].hashes,
              robustness = corpora["robust"].manifest["config"]["robustness"],
              numeric, numeric_sha256 = corpora["numeric"].sha256, numeric_indexes = corpora["numeric"].hashes,
              special, special_sha256 = corpora["special"].sha256, special_indexes = corpora["special"].hashes,
              texts, texts_sha256 = digest(texts), numeric_texts_sha256 = digest(numeric_texts),
              numeric_eval_texts_sha256 = digest(eval_texts), excluded_sha256 = NLUK_SHA,
              julia = string(VERSION), flux = string(pkgversion(Flux)),
              training_commit = readchomp(`git -C $ROOT rev-parse HEAD`),
              script_sha256 = digest(@__FILE__), recipe_sha256 = digest(recipe),
              seed, threads, blas_threads = 1, config, layers = 3, hidden = 64, optimizer = "Adam",
              batch_size = 32, clip_norm = 5f0, fixed_epochs = true, decoder = "greedy",
              mark_order = mode, base_sha256 = digest(weights), warm_start = "M2.7b (b) checkpoint, unchanged",
              audit, epochs, learning_rate = 0.001f0, patience = max(epochs, 1), real_count,
              special_counts = (200, 100), numeric_counts = counts, share = M28_SHARE,
              share_counts, share_ids = ids, special_ids = [s.id for s in specials],
              numeric_ids = [s.id for s in numbers])
    for name in names
        extra = name == "robust" ? extra_robust : extra_plain
        training = [base_mix; extra]
        println(name)
        opts = (; common..., data..., arm = name, frames = sum(frames, training),
                out = joinpath(out, string(seed), name), train_ids = [s.id for s in training],
                valid_ids = [s.id for s in dev])
        fit_samples!(deepcopy(model), opts, training, dev, chars, config, "inkcommons/m28-$name")
    end
end

if abspath(PROGRAM_FILE) == @__FILE__
    length(ARGS) >= 11 ||
        error("m28.jl TABLET ROBUST NUMERIC SPECIAL PLUCOLL NLUK.txt TEXTS.toml M27B OUT SEED ARM...")
    m28(ARGS[1:9]..., parse(Int, ARGS[10]), ARGS[11:end])
end
