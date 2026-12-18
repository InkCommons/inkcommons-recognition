# M2.6b. Retrain the M2.4d recipe (12-epoch tablet pretraining, then six
# epochs of French-weighted replay with real PluColl words) with
#   - seeded shares of synthetic samples rewritten from truth spans
#     (`inkrec truth-order`): one third with every mark after its word
#     (school order) and one third with every mark right after its letter,
#     the body resuming in a new stroke; the rest keeps the native order;
#   - generic special words with capitals, accented capitals, œ/æ and ç
#     (`inksynth build-special`, data/texts-special.toml).
# Every sample, real or synthetic, is then read in the delayed-mark order
# that recognition uses by default (`markOrder: "strokes"`), so training and
# inference see the same order. See eval/reports/m2.6b-retrain.md.
include("retention.jl")

# Truth-order shares (school, letter) of synthetic samples, special words in
# pretraining (French, English) and in the six-epoch continuation.
const M26B_ARMS = [
    "baseline" => (; shares = (0.0, 0.0), special = (0, 0), replay = (0, 0)),
    "marks" => (; shares = (1 / 3, 1 / 3), special = (0, 0), replay = (0, 0)),
    "special" => (; shares = (0.0, 0.0), special = (1000, 1000), replay = (200, 100)),
    "both" => (; shares = (1 / 3, 1 / 3), special = (1000, 1000), replay = (200, 100)),
]
const SPECIAL_OFFSET = 1_000_000

# Piece lists (3 × k, zero-based stroke, start, end) from `inkrec truth-order`.
function truth_orders(corpus, part, kind)
    path = tempname()
    run(`$INKREC truth-order $corpus $part $kind $path`)
    rows = Dict{Int,Matrix{UInt32}}()
    for line in Iterators.drop(eachline(path), 1)
        id, _, _, pieces = split(line, '\t')
        rows[parse(Int, id)] = reduce(hcat, (parse.(UInt32, split(p, (':', '-')))
                                             for p in split(pieces, ',')))
    end
    rm(path)
    return rows
end

# Truth order for the samples assigned one, then the recogniser's mark order.
function arranger(orders, assigned, mode)
    return function (e, xy, offsets)
        kind = get(assigned, e.id, nothing)
        if !isnothing(kind)
            xy, offsets = reorder_ink(xy, offsets, orders[kind][e.id])
        end
        mode == :off && return xy, offsets
        return reorder_ink(xy, offsets, mark_order(xy, offsets; mode))
    end
end

# Assign the school and letter shares once per seed over a corpus' train
# split, so a sample keeps its order in pretraining and continuation.
function order_shares(entries, shares, seed, salt)
    ids = shuffle!(Xoshiro(seed + salt), sort!([e.id for e in entries]))
    school, letter = round.(Int, shares .* length(ids))
    return merge(Dict(id => :school for id in ids[1:school]),
                 Dict(id => :letter for id in ids[school+1:school+letter]))
end

# Close forms of a word: lenient key and simple inflections, as in
# crates/synth/src/special.rs. Used to audit special training labels.
function close_forms(word)
    key = replace(lowercase(Base.Unicode.normalize(word; stripmark = true)),
                  "œ" => "oe", "æ" => "ae", "-" => "", "'" => "", "’" => "")
    forms = [key]
    for suffix in ("es", "s", "x", "e")
        endswith(key, suffix) && length(key) - length(suffix) >= 3 &&
            push!(forms, key[1:prevind(key, end, length(suffix))])
    end
    return forms
end

# Whole words (letters joined by hyphens or apostrophes) and letter runs.
word_tokens(text) = [m.match for r in (r"[\p{L}'’-]*\p{L}[\p{L}'’-]*", r"\p{L}+")
                     for m in eachmatch(r, text)]

# A label word is excluded when the word, or a letter run of three or more
# letters, has a close form among the held-out tokens.
function audit_special(train, heldout, excluded)
    forbidden = Set(f for t in heldout for w in word_tokens(t) for f in close_forms(w))
    union!(forbidden, (f for w in excluded for f in close_forms(w)))
    leaks(word) = any(f in forbidden for t in word_tokens(word)
                      if t == word || length(t) >= 3 for f in close_forms(t))
    hits = [s.truth for s in train if any(leaks, split(s.truth))]
    isempty(hits) || error("$(length(hits)) special training labels match held-out words, e.g. $(first(hits))")
    return 0
end

function m26b(synth, special, real, list, texts, prior, out, seed, names;
              mode = :strokes, epochs = (12, 6))
    BLAS.set_num_threads(1)
    threads = Threads.nthreads()
    threads <= 4 || error("use at most four threads")
    excluded = exclusions(list)
    path = joinpath(synth, "manifest.json")
    manifest = JSON.parsefile(path)
    manifest["exclude_nluk_tokens"]["sha256"] == NLUK_SHA &&
        manifest["texts_sha256"] == digest(texts) || error("unexpected prompt filter or source")
    groups, hashes = indexes(synth, manifest)
    spath = joinpath(special, "manifest.json")
    smanifest = JSON.parsefile(spath)
    smanifest["exclude_nluk_tokens"]["sha256"] == NLUK_SHA &&
        smanifest["hands"] == manifest["hands"] || error("unexpected special corpus")
    sgroups, shashes = indexes(special, smanifest)
    # Keep the M2.4c alphabet. Special prompts use the reserved capitals.
    alphabet = readlines(joinpath(prior, string(seed), "base", "model.alphabet.txt"))
    chars = only.(alphabet[1:end-1])
    chars == repertoire(texts) || error("alphabet differs from the M2.4c base")
    classes = Dict(c => i for (i, c) in enumerate(chars))
    config = FeatureConfig(step = 0.15f0)
    orders = Dict(k => truth_orders(synth, "train", k) for k in (:school, :letter))
    sorders = Dict(k => truth_orders(special, "train", k) for k in (:school, :letter))
    lm = check_lm(joinpath(prior, "lm"), excluded, digest(texts))
    unit(corpus, split) = Dict(row["id"] => (lang, row["unit"]) for lang in LANGUAGES
                               for line in eachline(joinpath(corpus, split, lang, "index.jsonl"))
                               for row in (JSON.parse(line),))
    tablet_units = unit(synth, "train")
    special_units = unit(special, "train")
    plain = arranger(orders, Dict{Int,Symbol}(), mode)
    ordered, dev, data = adaptation_data(real, config, classes, seed, excluded; reorder = plain)
    valid = load_samples(groups["valid"], config, classes; reorder = plain)
    common = (; synth, synth_sha256 = digest(path), synth_indexes = hashes,
              special, special_sha256 = digest(spath), special_indexes = shashes,
              texts, texts_sha256 = digest(texts), excluded_sha256 = NLUK_SHA,
              julia = string(VERSION), flux = string(pkgversion(Flux)),
              training_commit = readchomp(`git -C $ROOT rev-parse HEAD`),
              script_sha256 = digest(@__FILE__), seed, threads, blas_threads = 1, config,
              layers = 3, hidden = 64, blank_bias = 4f0, optimizer = "Adam", batch_size = 32,
              clip_norm = 5f0, fixed_epochs = true, decoder = "greedy", mark_order = mode,
              lm_manifest_sha256 = lm)
    model = CtcModel(length(chars) + 1; common.layers, common.hidden, seed)
    for direction in (model.encoder[1].forward, model.encoder[1].backward)
        direction.cell.Wi[:, 1:2] ./= config.step
    end
    model.head.bias[end] = common.blank_bias
    function fit(initial, dir, id, training, validation, settings)
        println(dir)
        opts = (; common..., settings..., out = joinpath(out, string(seed), dir),
                patience = settings.epochs, train_ids = [s.id for s in training],
                valid_ids = [s.id for s in validation])
        first(fit_samples!(deepcopy(initial), opts, training, validation, chars, config,
                           "inkcommons/m26b-$id"))
    end
    for name in names
        arm = Dict(M26B_ARMS)[name]
        assigned = order_shares(groups["train"], arm.shares, seed, 0)
        sassigned = order_shares(sgroups["train"], arm.shares, seed, 1)
        train = load_samples(groups["train"], config, classes; reorder = arranger(orders, assigned, mode))
        audit = audit_text((s.truth for s in [train; valid]), excluded)
        # Fixed per-seed draws of special words, nested from pretraining to replay.
        specials = Sample[]
        if sum(arm.special) > 0
            pool = load_samples(sgroups["train"], config, classes;
                                reorder = arranger(sorders, sassigned, mode))
            pool = [Sample(s.id + SPECIAL_OFFSET, s.truth, s.features, s.labels) for s in pool]
            shuffled = shuffle!(Xoshiro(seed + 2), pool)
            lang(s) = special_units[s.id - SPECIAL_OFFSET][1]
            take(l, n) = filter(s -> lang(s) == l, shuffled)[1:n]
            specials = [take("fr", arm.special[1]); take("en", arm.special[2])]
            replay_specials = [take("fr", arm.replay[1]); take("en", arm.replay[2])]
            audit_special(specials, heldout_prompts(texts), excluded)
        else
            replay_specials = Sample[]
        end
        # Samples whose truth order differs from the native one, per corpus and kind.
        native(p) = issorted(p[1, :]) && allunique(p[1, :])
        changed(a, o, k) = count(p -> p.second == k && !native(o[k][p.first]), a)
        moved = Dict(string(c, "/", k) => changed(a, o, k)
                     for (c, a, o) in (("tablet", assigned, orders), ("special", sassigned, sorders))
                     for k in (:school, :letter))
        settings = (; arm = name, order_shares = arm.shares, changed_samples = moved,
                    special_counts = arm.special, special_replay = arm.replay,
                    special_ids = [s.id for s in specials], audit)
        base = fit(model, joinpath(name, "base"), "$name-base", [train; specials], valid,
                   (; settings..., epochs = epochs[1], learning_rate = 0.003f0))
        weights = joinpath(out, string(seed), name, "base", "model.safetensors")
        # Continuation: M2.4d "french" replay (770 French and 385 English
        # tablet lines) with the same seeded draw, plus the special replay.
        shuffled = shuffle!(Xoshiro(seed), copy(train))
        groups_by_id = tablet_units
        replay = replay_subset(shuffled, groups_by_id, Dict(RETENTION_GRID)["french"])
        real_count = 2310
        training = [ordered[1:real_count]; replay; replay_specials]
        fit(base, joinpath(name, "final"), name, training, dev,
            (; settings..., data..., epochs = epochs[2], learning_rate = 0.001f0, real_count,
             base_sha256 = digest(weights), frames = sum(frames, training),
             recipe = "french+$name"))
    end
end

# Validation and test prompts of the main register: every word and line a
# synthetic evaluation can contain.
function heldout_prompts(texts)
    held = String[]
    for block in split(read(texts, String), "[source.files.")[2:end]
        path = match(r"path = \"([^\"]+)\"", block)[1]
        n = parse(Int, match(r"\ntrain = (\d+)", block)[1])
        append!(held, readlines(joinpath(dirname(texts), path))[n+1:end])
    end
    return held
end

if abspath(PROGRAM_FILE) == @__FILE__
    length(ARGS) >= 9 || error("m26b.jl TABLET SPECIAL PLUCOLL NLUK.txt TEXTS.toml M24C OUT SEED ARM...")
    m26b(ARGS[1:7]..., parse(Int, ARGS[8]), ARGS[9:end])
end
