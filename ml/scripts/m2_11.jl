# M2.11 training (eval/thresholds/m2.11-plucoll.toml): a large gain on real
# PluColl words. One process trains one arm of one seed, single-threaded.
#
#   julia -t1,0 --project=ml ml/scripts/m2_11.jl TABLET ROBUST28 ROBUST29 NUMERIC NUMERIC29 \
#       SPECIAL SPECIAL29 PLUCOLL SESSIONS NLUK.txt TEXTS.toml START_DIR OUT SEED ARM \
#       [--widen 128] [--name NAME] [--epochs 6] [--epoch-offset 0] [--dry-run | --check]
#
# The first eleven paths are the M2.9 inputs (ml/scripts/m29.jl) plus the
# PluColl sessions corpus (inkcorpus --plucoll-nluk-sessions). START_DIR holds
# the model.safetensors and model.alphabet.txt to start from: the M2.9
# delayed checkpoint of SEED in phase 1 (its hash is checked against the
# rule), the phase 1 winner of SEED in phase 2. ARM is the data recipe:
#   C   the M2.9 delayed mix again: 2,310 PluColl session-1 words, unaugmented;
#   S   2,310 PluColl words per epoch drawn without replacement from session 1
#       and the training writers' sessions 2-5, a fresh draw each epoch;
#   A   the 2,310 session-1 words through augment_ink (strength 1), fresh
#       each epoch;
#   SA  the S draw, augmented as A.
# Arm P (population profile) is not implemented: its tooling was not merged,
# so the rule drops it. Every other sample of the mix (replay, special,
# numeric and robust twins) is the M2.9 delayed arm's, drawn as M2.9 drew it.
# Phase 2: `--widen 128` widens the start model (widen_model, seed 211) before
# training (arm W128); without it the start model continues at its width
# (W64). `--epoch-offset 6` keeps the S draws of phase 2 apart from phase 1's.
# `--name` names the output directory OUT/SEED/NAME (default ARM).
#
# Six epochs, Adam 0.001, clip 5, batch 32, last epoch kept, `strokes` mark
# order. Writes model.safetensors, model.alphabet.txt and run.json (inputs,
# hashes, settings, per-epoch loss, seconds and peak RSS). `--dry-run` builds
# the data, takes one update on the 32 longest samples (on a copy) to measure
# peak memory and writes dry.json instead of a model: training host only.
# `--check` builds the data and prints its counts without any update or
# output, so it may run on any machine.
include("m29.jl")
include("writer_finetune.jl")
using Random: shuffle

const M211_ARMS = ["C", "S", "A", "SA"]
const M211_REAL = 2310
const SESSIONS_OFFSET = 5_000_000
# M2.9 delayed checkpoints, first 16 hex digits (eval/reports/m2.9-real-delayed-marks.md).
const M29_DELAYED = Dict(7 => "de0643d3a2098e76", 17 => "a5fa4e068bb22aa5", 27 => "a9fca0f86f48871a")
# inkcorpus --plucoll-nluk-sessions on the frozen inventory (docs/datasets/loaders.md).
const SESSIONS_INDEXES = Dict(
    "train/en" => "54643f60e357e049f6ab2cbcdcab886564642c019a90f3343a1694a52eac9baa",
    "valid/en" => "55c0dc36528191886bf462e23bf506046c12cc24abca069484bc8757ea6738c2")

# Raw ink of one PluColl word, read as recognition reads it (Y flipped,
# `strokes` mark order), so it can be augmented before preprocessing.
struct RawWord
    id::Int
    truth::String
    xy::Matrix{Float32}
    offsets::Vector{Int}
    labels::Vector{Int}
end

function load_raw(entries, classes, reorder; offset = 0)
    words = Vector{RawWord}(undef, length(entries))
    for (i, e) in enumerate(entries)
        doc = read_inkml(read(e.path, String))
        doc.hand == e.hand && doc.language == e.language || error("profile/index mismatch: $(e.path)")
        doc.xy[2, :] .*= -1
        xy, offsets = reorder(e, doc.xy, doc.offsets)
        words[i] = RawWord(e.id + offset, doc.truth, Float32.(xy), collect(Int, offsets),
                           [classes[c] for c in doc.truth])
    end
    return words
end

feasible(labels, features) =
    length(labels) + count(j -> labels[j] == labels[j-1], 2:length(labels)) <= size(features, 2)

# One training sample; with `rng`, through augment_ink first. An augmented
# copy too short for its CTC target falls back to the plain ink (counted).
function word_sample(w::RawWord, config, rng, fallback::Ref{Int})
    if !isnothing(rng)
        xy, offsets = augment_ink(rng, w.xy, w.offsets)
        features = preprocess(xy, offsets; config).features
        feasible(w.labels, features) && return Sample(w.id, w.truth, features, w.labels)
        fallback[] += 1
    end
    return Sample(w.id, w.truth, preprocess(w.xy, w.offsets; config).features, w.labels)
end

# The sessions corpus: its own manifest, pinned indexes, approved for
# training, and writers and spellings inside the NLUK v1 training pools.
function sessions_corpus(dir, v1_train, v1_dev)
    manifest = JSON.parsefile(joinpath(dir, "manifest.json"))
    require_training_sources(manifest)
    only(manifest["sources"])["protocol"]["id"] == "nluk-v1-sessions" || error("not a PluColl sessions corpus")
    groups = Dict{String,Vector{Entry}}()
    for split in ("train", "valid")
        path = joinpath(dir, split, "en", "index.jsonl")
        digest(path) == SESSIONS_INDEXES["$split/en"] || error("unexpected sessions index $split/en")
        groups[split] = [Entry(row["id"], joinpath(dir, row["path"]), "en", row["hand"])
                         for row in JSON.parse.(eachline(path))]
        length(groups[split]) == manifest["counts"]["$split/en"] || error("incomplete sessions index")
    end
    ispath(joinpath(dir, "test")) && error("a sessions corpus has no test split")
    hands(entries) = Set(e.hand for e in entries)
    issubset(hands(groups["train"]), hands(v1_train)) && issubset(hands(groups["valid"]), hands(v1_dev)) ||
        error("sessions writers outside their NLUK v1 split")
    return groups, (; dir, sha256 = digest(joinpath(dir, "manifest.json")), indexes = SESSIONS_INDEXES)
end

# The PluColl words of one epoch for an arm. Draws depend on seed and epoch only.
function epoch_words(arm, real, pool, seed, epoch, config, fallback)
    draw = arm in ("S", "SA") ?
        shuffle(Xoshiro(hash((seed, epoch, :m211_draw))), pool)[1:M211_REAL] : real
    rng = arm in ("A", "SA") ? Xoshiro(hash((seed, epoch, :m211_augment))) : nothing
    return [word_sample(w, config, rng, fallback) for w in draw]
end

function m2_11(synth, robust28, robust29, numeric, numeric29, special, special29, real, sessions, list,
               texts, start, out, seed, arm; widen = 0, name = arm, epochs = 6, epoch_offset = 0,
               dry_run = false, check = false, mode = :strokes)
    arm in M211_ARMS || error("arms: $(join(M211_ARMS, ", ")) (arm P was dropped: no population-profile tooling)")
    mix = m29_mix(synth, robust28, robust29, numeric, numeric29, special, special29, real, list, texts, seed;
                  delayed = true, mode)
    (; threads, chars, corpora, delayed1, audit) = mix
    d = delayed1
    config = FeatureConfig(step = 0.15f0)
    classes = Dict(c => i for (i, c) in enumerate(chars))
    plain = arranger(Dict{Symbol,Dict{Int,Matrix{UInt32}}}(), Dict{Int,Symbol}(), mode)
    # The 2,310 session-1 words, in the M2.9 order, as raw ink.
    v1_rows, _ = indexes(real, JSON.parsefile(joinpath(real, "manifest.json")); nluk = true, include_test = false)
    v1_by_id = Dict(e.id => e for e in v1_rows["train"])
    session1 = d.base[1:d.real_count]
    d.real_count == M211_REAL || error("expected $M211_REAL PluColl words")
    real_words = load_raw([v1_by_id[s.id] for s in session1], classes, plain)
    # Same features as the M2.9 mix: the unaugmented words reproduce arm C exactly.
    all(preprocess(w.xy, w.offsets; config).features == s.features for (w, s) in zip(real_words, session1)) ||
        error("raw PluColl ink does not reproduce the M2.9 features")
    groups, sessions_info = sessions_corpus(sessions, v1_rows["train"], v1_rows["valid"])
    extra = load_raw(groups["train"], classes, plain; offset = SESSIONS_OFFSET)
    spellings = Set(w.truth for w in real_words)
    all(w.truth in spellings for w in extra) || error("a session word outside the 70 training spellings")
    pool = [real_words; extra]
    rest = [d.base[d.real_count+1:end]; d.twins.special; d.twins.numeric; d.twins.quarter]

    weights = joinpath(start, "model.safetensors")
    labels = joinpath(start, "model.alphabet.txt")
    readlines(labels) == [string.(chars); "<blank>"] || error("unexpected alphabet in $start")
    base_sha = digest(weights)
    header = open(io -> JSON.parse(read(io, Int(ltoh(read(io, UInt64))))), weights)
    hidden = parse(Int, header["__metadata__"]["hidden"])
    if epoch_offset == 0
        startswith(base_sha, M29_DELAYED[seed]) || error("phase 1 starts from the M2.9 delayed checkpoint of seed $seed")
        widen == 0 || error("--widen is phase 2 only")
    end
    model = CtcModel(length(chars) + 1; layers = 3, hidden, seed)
    restore!(model, weights)
    widen > 0 && (model = widen_model(model, widen; seed = 211))
    width = size(first(model.encoder.layers).forward.cell.Wh, 2)

    hashes(n) = (; dir = corpora[n].dir, sha256 = corpora[n].sha256, indexes = corpora[n].hashes)
    settings = (; arm, name, seed, epochs, epoch_offset, widen, hidden_from = hidden, hidden = width,
                synth = hashes("tablet"), robust28 = hashes("robust28"), robust29 = hashes("robust29"),
                numeric = hashes("numeric"), numeric29 = hashes("numeric29"),
                special = hashes("special"), special29 = hashes("special29"), d.data...,
                sessions = sessions_info, sessions_words = length(extra), pool_words = length(pool),
                texts, texts_sha256 = digest(texts), excluded_sha256 = NLUK_SHA, audit,
                base = start, base_sha256 = base_sha, alphabet_sha256 = digest(labels),
                rest_ids = [s.id for s in rest], real_ids = [w.id for w in real_words],
                julia = string(VERSION), flux = string(pkgversion(Flux)), threads, blas_threads = 1,
                training_commit = readchomp(`git -C $ROOT rev-parse HEAD`),
                script_sha256 = digest(@__FILE__), rule_sha256 = digest(joinpath(ROOT, "eval", "thresholds", "m2.11-plucoll.toml")),
                optimizer = "Adam", learning_rate = 0.001f0, batch_size = 32, clip_norm = 5f0,
                mark_order = mode, config, real_per_epoch = M211_REAL, samples_per_epoch = M211_REAL + length(rest))
    settings.samples_per_epoch == 6693 || error("expected 6,693 samples per epoch, got $(settings.samples_per_epoch)")
    if check
        fallback = Ref(0)
        words = epoch_words(arm, real_words, pool, seed, epoch_offset + 1, config, fallback)
        println(JSON.json((; arm, seed, hidden = width, real = length(words), rest = length(rest),
                           pool = length(pool), sessions = length(extra), fallback = fallback[],
                           base_sha256 = base_sha, max_rss_bytes = Sys.maxrss())))
        return nothing
    end
    dir = joinpath(out, string(seed), name)
    mkpath(dirname(abspath(dir)))
    mkdir(dir)
    rule = Flux.OptimiserChain(Flux.ClipNorm(settings.clip_norm), Flux.Adam(settings.learning_rate))
    state = Flux.setup(rule, model)
    if dry_run
        fallback = Ref(0)
        words = epoch_words(arm, real_words, pool, seed, epoch_offset + 1, config, fallback)
        longest = sort([words; rest]; by = frames, rev = true)[1:32]
        start_time = time()
        loss = train_epoch!(deepcopy(model), Flux.setup(rule, deepcopy(model)), sort(longest; by = frames), 32, Xoshiro(seed))
        write(joinpath(dir, "dry.json"), JSON.json((; settings, loss, seconds = time() - start_time,
            max_rss_bytes = Sys.maxrss(), fallback = fallback[],
            epoch1_real_ids_sha256 = bytes2hex(SHA.sha256(join(string.(s.id for s in words), ','))))))
        println("dry run $name seed $seed: $(length(words)) PluColl + $(length(rest)) others, peak RSS $(Sys.maxrss() ÷ 2^20) MiB")
        return nothing
    end
    history = NamedTuple[]
    record() = write(joinpath(dir, "run.json"), JSON.json((; settings, history)))
    record()
    rng = Xoshiro(seed + 211)
    for epoch in 1:epochs
        t = time()
        fallback = Ref(0)
        words = epoch_words(arm, real_words, pool, seed, epoch_offset + epoch, config, fallback)
        loss = train_epoch!(model, state, sort([words; rest]; by = frames), settings.batch_size, rng)
        push!(history, (; epoch, loss, seconds = time() - t, max_rss_bytes = Sys.maxrss(),
                        augment_fallback = fallback[],
                        real_ids_sha256 = bytes2hex(SHA.sha256(join(string.(s.id for s in words), ',')))))
        record()
        println("$name seed $seed epoch $epoch loss $loss seconds $(round(time() - t; digits = 1))")
        flush(stdout)
    end
    params = reduce(vcat, vec.(Flux.trainables(model)))
    version = bytes2hex(SHA.sha256(reinterpret(UInt8, params)))[1:12] * "-$epochs"
    metadata = (; id = "inkcommons/m211-$name", version, languages = LANGUAGES,
                training_commit = settings.training_commit, mark_order = mode)
    save_model(joinpath(dir, "model.safetensors"), model, [string.(chars); "<blank>"]; metadata, config)
    read(joinpath(dir, "model.alphabet.txt")) == read(labels) || error("alphabet changed")
    return dir
end

function m2_11_main(args)
    length(args) >= 15 || error("usage: see the header of ml/scripts/m2_11.jl")
    pos, flags = args[1:15], args[16:end]
    opts = Dict{Symbol,Any}()
    i = 1
    while i <= length(flags)
        f = flags[i]
        if f in ("--dry-run", "--check")
            opts[Symbol(replace(f[3:end], "-" => "_"))] = true
            i += 1
        elseif f in ("--widen", "--epochs", "--epoch-offset") && i < length(flags)
            opts[Symbol(replace(f[3:end], '-' => '_'))] = parse(Int, flags[i+1])
            i += 2
        elseif f == "--name" && i < length(flags)
            opts[:name] = flags[i+1]
            i += 2
        else
            error("unknown option $f")
        end
    end
    m2_11(pos[1:13]..., parse(Int, pos[14]), pos[15]; opts...)
end

if abspath(PROGRAM_FILE) == @__FILE__
    BLAS.set_num_threads(1)
    m2_11_main(ARGS)
end
