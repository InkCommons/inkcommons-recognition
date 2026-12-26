# M2.14 training (eval/thresholds/m2.14-lines.toml): two short runs from the
# M2.12 I-SA checkpoint, with and without synthetic special words. One
# process trains one arm of one seed, single-threaded.
#
#   julia -t1,0 --project=ml ml/scripts/m2_14.jl train TABLET ROBUST28 ROBUST29 NUMERIC NUMERIC29 \
#       SPECIAL SPECIAL29 PLUCOLL SESSIONS NLUK.txt TEXTS.toml CONTROL SPECIAL214 \
#       START_DIR START_SHA_PREFIX OUT SEED ARM [--epochs 2] [--blas 1] [--dry-run | --check]
#   julia -t1,0 --project=ml ml/scripts/m2_14.jl check-start KIND DIR SEED
#
# `train`: the first twelve paths are the M2.13 inputs (ml/scripts/m2_13.jl):
# PLUCOLL and SESSIONS need their training ink only (`dev_ink = false`), and
# CONTROL is the M2.12 control pool, checked against the M2.12 rule.
# SPECIAL214 is the [special] pool (data/synth/m214/special.toml, seed 214,
# data/texts-special.toml), read from its train split only (the training
# hands), with the M2.12 coherence checks. START_DIR holds the M2.12 I-SA
# checkpoint of SEED: its SHA-256 must begin with START_SHA_PREFIX (16 hex
# digits) and with the rule's [start] isa_sha256_prefix of SEED. ARM is
#   S2c  2 epochs, SA real words, 2,310 control samples per epoch
#   S2   2 epochs, SA real words, the same first 1,540 control samples and
#        770 special words per epoch
# S0 (the I-SA checkpoint) and I (the M2.13 arm I) are not trained: their
# checkpoints are read as they are, checked by `check-start`.
# SA real words are the M2.11 [arms.SA] recipe, drawn as epochs 25 and 26
# (M2.11 1-6, M2.12 13-18, M2.13 19-24). The control and special ids are
# drawn per seed and epoch only, so S2 and S2c see the same real words and
# the same 1,540 control samples, and differ only by 770 samples. The other
# 4,383 samples are the M2.9 delayed mix's: 9,003 samples per epoch.
#
# Adam 0.001, clip 5, batch 32, last epoch kept, `strokes` mark order.
# Writes OUT/SEED/ARM/{model.safetensors, model.alphabet.txt, run.json}.
# `--dry-run` times updates on the 32 longest samples of epoch 1 (one to
# compile, then the median of three) and writes OUT/SEED/ARM-dry/dry.json.
# `--check` builds the data and prints counts. `--blas N`: 1 or 2.
#
# `check-start`: KIND is isa (S0, the start of S2 and S2c) or i (the M2.13
# arm I); checks DIR/model.safetensors against the rule's [start] prefix of
# SEED and its alphabet, and prints the SHA-256.
include("m2_13.jl")

const M214_ARMS = ["S2c", "S2"]
const M214_EXTRA_CONTROL = 1540
const M214_EXTRA_SPECIAL = 770
const M214_REAL_EPOCH_OFFSET = 24
const M214_EPOCHS = 2
const M214_SPECIAL_SEED = 214
const M214_SPECIAL_SAMPLES = 8000
const SPECIAL214_OFFSET = 10_000_000
const M214_RULE = joinpath(ROOT, "eval", "thresholds", "m2.14-lines.toml")
const SPECIAL_TEXTS = joinpath(ROOT, "data", "texts-special.toml")

"The control ids of one epoch: 2,310 drawn by seed and epoch only; S2 keeps the first 1,540."
function m214_control_ids(ids, seed, epoch, arm)
    arm in M214_ARMS || error("arms: $(join(M214_ARMS, ", "))")
    drawn = shuffle(Xoshiro(hash((seed, epoch, :m214_control))), ids)[1:M213_EXTRA]
    return arm == "S2" ? drawn[1:M214_EXTRA_CONTROL] : drawn
end

"The special ids of one epoch for S2: 770 drawn by seed and epoch only; none for S2c."
function m214_special_ids(ids, seed, epoch, arm)
    arm in M214_ARMS || error("arms: $(join(M214_ARMS, ", "))")
    arm == "S2" || return eltype(ids)[]
    return shuffle(Xoshiro(hash((seed, epoch, :m214_special))), ids)[1:M214_EXTRA_SPECIAL]
end

"First 16 hex digits of the SHA-256 of a read checkpoint: KIND isa (S0, the start) or i (M2.13 arm I)."
function m214_rule_start(kind, seed)
    s = TOML.parsefile(M214_RULE)["start"]
    key = kind == "isa" ? "isa_sha256_prefix" : kind == "i" ? "m213_i_sha256_prefix" : error("kind: isa or i")
    return s[key][string(seed)]
end

"The model in DIR is the rule's KIND checkpoint of SEED, with the training alphabet; its SHA-256."
function m214_check_start(kind, dir, seed; chars = nothing)
    sha = digest(joinpath(dir, "model.safetensors"))
    startswith(sha, m214_rule_start(kind, seed)) || error("$dir ($sha) is not the rule's $kind checkpoint of seed $seed")
    isnothing(chars) || readlines(joinpath(dir, "model.alphabet.txt")) == [string.(chars); "<blank>"] ||
        error("unexpected alphabet in $dir")
    return sha
end

# ------------------------------------------------------------ special pool --

"""
The [special] pool, checked: the corpus checks of load_corpus (NLUK exclusion,
the special register), the rule's seed and size, the M2.12 coherence
thresholds and read-back model, the tablet corpus's hands, and training
hands only in its train split. Its train texts are audited against the
held-out prompts, their close forms and the NLUK spellings.
"""
function special_pool(dir, tablet_hands, list, texts)
    c = load_corpus(dir, SPECIAL_TEXTS)
    m = c.manifest
    m["config"]["seed"] == M214_SPECIAL_SEED || error("$dir: expected seed $M214_SPECIAL_SEED")
    m["samples"] == M214_SPECIAL_SAMPLES || error("$dir: expected $M214_SPECIAL_SAMPLES samples")
    m["hands"] == tablet_hands || error("$dir: hands differ from the tablet corpus")
    rule = coherence_rule()
    coherence = get(m, "coherence", nothing)
    isnothing(coherence) && error("$dir: no coherence checks")
    all(Float64.(vcat(coherence["thresholds"][k])) == Float64.(vcat(v)) for (k, v) in rule.thresholds) ||
        error("$dir: coherence thresholds differ from the M2.12 rule")
    coherence["read_model_sha256"] == rule.model || error("$dir: read back with another model")
    coherence["fallbacks"] <= rule.max_fallback_share * coherence["samples"] ||
        error("$dir: $(coherence["fallbacks"]) fallbacks in $(coherence["samples"]) samples")
    train = c.groups["train"]
    all(e -> m["hands"][e.hand] == "train", train) || error("$dir: a train sample outside the training hands")
    excluded = exclusions(list)
    truths = [(; truth = read_inkml(read(e.path, String)).truth) for e in train]
    audit_text((t.truth for t in truths), excluded)
    audit_special(truths, heldout_prompts(texts), excluded)
    held = held_out_texts()
    any(t -> held_out_key(t.truth) in held, truths) && error("a held-out text in the special pool")
    length(train) >= M214_EXTRA_SPECIAL || error("$dir: fewer than $M214_EXTRA_SPECIAL training samples")
    return (; c.dir, c.sha256, c.hashes, coherence, ids = sort([e.id for e in train]),
            by_id = Dict(e.id => e for e in train))
end

# The 2,310 extra synthetic samples of one epoch.
function m214_extra(arm, control, regenerated, special, seed, epoch, config, classes, plain)
    cids = m214_control_ids(control.ids, seed, epoch, arm)
    sids = m214_special_ids(special.ids, seed, epoch, arm)
    c = load_samples([control.by_id[id] for id in cids], config, classes; reorder = plain)
    s = isempty(sids) ? Sample[] : load_samples([special.by_id[id] for id in sids], config, classes; reorder = plain)
    samples = [[Sample(x.id + POOL_OFFSET, x.truth, x.features, x.labels) for x in c];
               [Sample(x.id + SPECIAL214_OFFSET, x.truth, x.features, x.labels) for x in s]]
    length(samples) == M213_EXTRA || error("expected $M213_EXTRA extra samples")
    return samples, Dict("control" => length(cids), "special" => length(sids),
                         "regenerated" => count(in(regenerated), cids))
end

# ------------------------------------------------------------------ training --

function m2_14(synth, robust28, robust29, numeric, numeric29, special, special29, real, sessions, list,
               texts, control_dir, special_dir, start, start_prefix, out, seed, arm;
               epochs = M214_EPOCHS, blas = 1, dry_run = false, check = false, mode = :strokes)
    arm in M214_ARMS || error("arms: $(join(M214_ARMS, ", ")) (S0 and I are read, not trained)")
    blas in (1, 2) || error("--blas is 1 or 2")
    epochs == M214_EPOCHS || error("the rule trains $M214_EPOCHS epochs")
    occursin(r"^[0-9a-f]{16}$", start_prefix) || error("START_SHA_PREFIX: 16 hex digits")
    mix = m29_mix(synth, robust28, robust29, numeric, numeric29, special, special29, real, list, texts, seed;
                  delayed = true, mode, dev_ink = false)
    BLAS.set_num_threads(blas)
    (; threads, chars, corpora, delayed1, audit) = mix
    d = delayed1
    isempty(d.dev) || error("the validation ink was read")
    config = FeatureConfig(step = 0.15f0)
    classes = Dict(c => i for (i, c) in enumerate(chars))
    plain = arranger(Dict{Symbol,Dict{Int,Matrix{UInt32}}}(), Dict{Int,Symbol}(), mode)
    # Real words exactly as M2.11 built them.
    v1_rows, _ = indexes(real, JSON.parsefile(joinpath(real, "manifest.json")); nluk = true, include_test = false)
    v1_by_id = Dict(e.id => e for e in v1_rows["train"])
    session1 = d.base[1:d.real_count]
    d.real_count == M211_REAL || error("expected $M211_REAL PluColl words")
    real_words = load_raw([v1_by_id[s.id] for s in session1], classes, plain)
    all(preprocess(w.xy, w.offsets; config).features == s.features for (w, s) in zip(real_words, session1)) ||
        error("raw PluColl ink does not reproduce the M2.9 features")
    groups, sessions_info = sessions_corpus(sessions, v1_rows["train"], v1_rows["valid"])
    extra = load_raw(groups["train"], classes, plain; offset = SESSIONS_OFFSET)
    spellings = Set(w.truth for w in real_words)
    all(w.truth in spellings for w in extra) || error("a session word outside the 70 training spellings")
    pool = [real_words; extra]
    rest = [d.base[d.real_count+1:end]; d.twins.special; d.twins.numeric; d.twins.quarter]

    # The M2.12 control pool, with the M2.12 checks of its own rule.
    excluded, held = exclusions(list), held_out_texts()
    c = pool_corpus(control_dir, texts, "control", "")
    ids = sort([e.id for e in c.groups["train"]])
    regenerated = Set{Int}()
    truths = String[]
    for e in c.groups["train"]
        xml = read(e.path, String)
        push!(truths, read_inkml(xml).truth)
        attempts(xml) > 1 && push!(regenerated, e.id)
    end
    audit_text(truths, excluded)
    any(t -> held_out_key(t) in held, truths) && error("a held-out text in the control pool")
    length(ids) >= M213_EXTRA || error("the control pool has fewer than $M213_EXTRA training samples")
    control = (; ids, by_id = Dict(e.id => e for e in c.groups["train"]))
    # The special pool, checked whatever the arm.
    sp = special_pool(special_dir, corpora["tablet"].manifest["hands"], list, texts)
    all(c -> haskey(classes, c), (ch for e in values(sp.by_id) for ch in read_inkml(read(e.path, String)).truth)) ||
        error("a special pool character outside the model alphabet")

    weights = joinpath(start, "model.safetensors")
    labels = joinpath(start, "model.alphabet.txt")
    base_sha = m214_check_start("isa", start, seed; chars)
    startswith(base_sha, start_prefix) || error("start model $base_sha does not match $start_prefix")
    header = open(io -> JSON.parse(read(io, Int(ltoh(read(io, UInt64))))), weights)
    hidden = parse(Int, header["__metadata__"]["hidden"])
    hidden == 64 || error("expected 64 units, got $hidden")
    model = CtcModel(length(chars) + 1; layers = 3, hidden, seed)
    restore!(model, weights)
    shapes = [size(p) for p in Flux.trainables(model)]

    hashes(n) = (; dir = corpora[n].dir, sha256 = corpora[n].sha256, indexes = corpora[n].hashes)
    settings = (; arm, seed, epochs, hidden, real_recipe = "SA", start_kind = "isa",
                real_epoch_offset = M214_REAL_EPOCH_OFFSET,
                synth = hashes("tablet"), robust28 = hashes("robust28"), robust29 = hashes("robust29"),
                numeric = hashes("numeric"), numeric29 = hashes("numeric29"),
                special = hashes("special"), special29 = hashes("special29"), d.data..., dev_ink = false,
                sessions = sessions_info, sessions_words = length(extra), pool_words = length(pool),
                control = (; dir = c.dir, sha256 = c.sha256, indexes = c.hashes, coherence = c.manifest["coherence"],
                           train_samples = length(ids), regenerated = length(regenerated)),
                special214 = (; dir = sp.dir, sha256 = sp.sha256, indexes = sp.hashes, coherence = sp.coherence,
                              train_samples = length(sp.ids)),
                texts, texts_sha256 = digest(texts), excluded_sha256 = NLUK_SHA, audit,
                base = start, base_sha256 = base_sha, alphabet_sha256 = digest(labels),
                rest_ids = [s.id for s in rest], real_ids = [w.id for w in real_words],
                julia = string(VERSION), flux = string(pkgversion(Flux)), threads, blas_threads = blas,
                training_commit = readchomp(`git -C $ROOT rev-parse HEAD`),
                script_sha256 = digest(@__FILE__), rule_sha256 = digest(M214_RULE),
                optimizer = "Adam", learning_rate = 0.001f0, batch_size = 32, clip_norm = 5f0,
                mark_order = mode, config, real_per_epoch = M211_REAL, extra_per_epoch = M213_EXTRA,
                extra_control = arm == "S2" ? M214_EXTRA_CONTROL : M213_EXTRA,
                extra_special = arm == "S2" ? M214_EXTRA_SPECIAL : 0,
                samples_per_epoch = M211_REAL + length(rest) + M213_EXTRA)
    settings.samples_per_epoch == 9003 || error("expected 9,003 samples per epoch, got $(settings.samples_per_epoch)")
    epoch_data(epoch, fallback) =
        (epoch_words("SA", real_words, pool, seed, M214_REAL_EPOCH_OFFSET + epoch, config, fallback),
         m214_extra(arm, control, regenerated, sp, seed, epoch, config, classes, plain)...)
    if check
        fallback = Ref(0)
        words, extras, counts = epoch_data(1, fallback)
        println(JSON.json((; arm, seed, hidden, real = length(words), rest = length(rest), extra = length(extras),
                           extra_sources = counts, control_train = length(ids), special_train = length(sp.ids),
                           fallback = fallback[], base_sha256 = base_sha, max_rss_bytes = Sys.maxrss())))
        return nothing
    end
    dir = joinpath(out, string(seed), arm * (dry_run ? "-dry" : ""))
    mkpath(dirname(abspath(dir)))
    mkdir(dir)
    rule = Flux.OptimiserChain(Flux.ClipNorm(settings.clip_norm), Flux.Adam(settings.learning_rate))
    state = Flux.setup(rule, model)
    ids_sha(xs) = bytes2hex(SHA.sha256(join(string.(s.id for s in xs), ',')))
    if dry_run
        fallback = Ref(0)
        words, extras, counts = epoch_data(1, fallback)
        longest = sort(sort([words; rest; extras]; by = frames, rev = true)[1:32]; by = frames)
        update() = train_epoch!(deepcopy(model), Flux.setup(rule, deepcopy(model)), longest, 32, Xoshiro(seed))
        update()  # compiles
        times = Float64[]
        loss = 0.0
        for _ in 1:3
            t = time()
            loss = update()
            push!(times, time() - t)
        end
        seconds = sort(times)[2]
        write(joinpath(dir, "dry.json"), JSON.json((; settings, loss, seconds, times,
            max_rss_bytes = Sys.maxrss(), fallback = fallback[], extra_sources = counts,
            longest_frames = frames.(longest), extra_max_frames = maximum(frames, extras),
            epoch1_real_ids_sha256 = ids_sha(words), epoch1_extra_ids_sha256 = ids_sha(extras))))
        println("dry run $arm seed $seed: $(length(words)) + $(length(rest)) + $(length(extras)), ",
                "update $(round(seconds; digits = 2)) s, peak RSS $(Sys.maxrss() ÷ 2^20) MiB")
        return nothing
    end
    history = NamedTuple[]
    record() = write(joinpath(dir, "run.json"), JSON.json((; settings, history)))
    record()
    rng = Xoshiro(seed + 214)
    for epoch in 1:epochs
        t = time()
        fallback = Ref(0)
        words, extras, counts = epoch_data(epoch, fallback)
        loss = train_epoch!(model, state, sort([words; rest; extras]; by = frames), settings.batch_size, rng)
        push!(history, (; epoch, loss, seconds = time() - t, max_rss_bytes = Sys.maxrss(),
                        augment_fallback = fallback[], extra_sources = counts,
                        real_ids_sha256 = ids_sha(words), extra_ids_sha256 = ids_sha(extras)))
        record()
        println("$arm seed $seed epoch $epoch loss $loss seconds $(round(time() - t; digits = 1))")
        flush(stdout)
    end
    [size(p) for p in Flux.trainables(model)] == shapes || error("the architecture changed")
    params = reduce(vcat, vec.(Flux.trainables(model)))
    version = bytes2hex(SHA.sha256(reinterpret(UInt8, params)))[1:12] * "-$epochs"
    metadata = (; id = "inkcommons/m214-$arm", version, languages = LANGUAGES,
                training_commit = settings.training_commit, mark_order = mode)
    save_model(joinpath(dir, "model.safetensors"), model, [string.(chars); "<blank>"]; metadata, config)
    read(joinpath(dir, "model.alphabet.txt")) == read(labels) || error("alphabet changed")
    return dir
end

function m2_14_main(args)
    isempty(args) && error("usage: see the header of ml/scripts/m2_14.jl")
    cmd, rest = args[1], args[2:end]
    if cmd == "check-start"
        length(rest) == 3 || error("check-start KIND DIR SEED")
        println(m214_check_start(rest[1], rest[2], parse(Int, rest[3])))
        return nothing
    end
    cmd == "train" || error("commands: train, check-start")
    length(rest) >= 18 || error("usage: see the header of ml/scripts/m2_14.jl")
    pos, flags = rest[1:18], rest[19:end]
    opts = Dict{Symbol,Any}()
    i = 1
    while i <= length(flags)
        f = flags[i]
        if f in ("--dry-run", "--check")
            opts[Symbol(replace(f[3:end], "-" => "_"))] = true
            i += 1
        elseif f in ("--epochs", "--blas") && i < length(flags)
            opts[Symbol(f[3:end])] = parse(Int, flags[i+1])
            i += 2
        else
            error("unknown option $f")
        end
    end
    m2_14(pos[1:16]..., parse(Int, pos[17]), pos[18]; opts...)
end

if abspath(PROGRAM_FILE) == @__FILE__
    BLAS.set_num_threads(1)
    m2_14_main(ARGS)
end
