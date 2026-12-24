# M2.12 training (eval/thresholds/m2.12-styles.toml): more varied synthetic
# writers. One process trains one arm of one seed, single-threaded.
#
#   julia -t1,0 --project=ml ml/scripts/m2_12.jl TABLET ROBUST28 ROBUST29 NUMERIC NUMERIC29 \
#       SPECIAL SPECIAL29 PLUCOLL SESSIONS NLUK.txt TEXTS.toml CONTROL POPULATION RANDOM \
#       POPULATION_SHA256 START_DIR START_SHA_PREFIX OUT SEED ARM \
#       [--epochs 6] [--blas 1] [--dry-run | --check]
#
# The first eleven paths are the M2.11 inputs (ml/scripts/m2_11.jl). CONTROL,
# POPULATION and RANDOM are the inksynth pools of data/synth/m212 (seed 212,
# --exclude-nluk-tokens); POPULATION_SHA256 is the population file they
# were drawn with (checked in the pool manifests). START_DIR holds the
# model.safetensors and model.alphabet.txt to start from ([start] of the
# rule), whose SHA-256 must begin with START_SHA_PREFIX (16 hex digits) and
# with the start of ARM and SEED in amendment 1 of the rule (M2.9 delayed;
# for I-SA, the M2.11 SA checkpoint). ARM is one of
#   C-SA, P-SA, R-SA, PR-SA, I-SA
#                           real words as M2.11 arm SA (sessions draw and
#                           augmentation, fresh each epoch, drawn as epochs
#                           13-18 so they differ from the M2.11 draws);
# and the letter part names the pool of the 2,310 extra synthetic samples of
# each epoch: C and I control, P population, R random prior, PR one of P or
# R per sample by a seeded coin. The extra ids are drawn per seed and epoch only,
# so every arm of a seed sees the same texts. The other 4,383 samples are
# the M2.9 delayed mix's, as M2.11 drew them: 9,003 samples per epoch.
#
# Six epochs, Adam 0.001, clip 5, batch 32, last epoch kept, `strokes` mark
# order. Writes OUT/SEED/ARM/{model.safetensors, model.alphabet.txt,
# run.json}. `--dry-run` takes updates on the 32 longest samples of epoch 1
# (on copies: one to compile, then the median of three timed) and writes
# dry.json: training host only. `--check` builds the data, checks the pools
# and prints counts without any update or output.
# `--blas N` sets the BLAS threads (1 or 2, [training] of the rule).
include("m2_11.jl")

# Amendment 1 of the rule: the SA levers in every arm, control C-SA, and
# I-SA (C-SA from the M2.11 SA checkpoint).
const M212_ARMS = ["C-SA", "P-SA", "R-SA", "PR-SA", "I-SA"]
const M212_EXTRA = 2310
const M212_POOL_SEED = 212
const POOL_OFFSET = 8_000_000
const POOLS = ("control", "population", "random")
# The SA draws of M2.11 used epochs 1-12 (phases 1 and 2); M2.12 draws past them.
const REAL_EPOCH_OFFSET = 12

const RULE = joinpath(ROOT, "eval", "thresholds", "m2.12-styles.toml")

# The [coherence] and [pools] letter_forms of the rule, which every pool
# manifest must match.
function coherence_rule()
    rule = TOML.parsefile(RULE)
    c = rule["coherence"]
    thresholds = Dict(k => c[k] for k in ("max_overlap", "max_body_cv", "ascender", "descender",
                                          "max_read_cer", "max_attempts"))
    return (; thresholds, model = c["read_model_sha256"], max_fallback_share = c["max_fallback_share"],
            letter_forms = rule["pools"]["letter_forms"])
end

"First 16 hex digits of the SHA-256 of the start of `arm` and `seed` (amendment 1 of the rule)."
function rule_start(arm, seed)
    a = TOML.parsefile(RULE)["amendment1"]
    table = arm == "I-SA" ? a["i_sa_start_sha256_prefix"] : a["start_sha256_prefix"]
    return table[string(seed)]
end

# One inksynth pool: the corpus checks of load_corpus (NLUK exclusion, texts
# register, indexes), its own seed and style source, its population file,
# its letter forms and its coherence checks.
function pool_corpus(dir, texts, name, population_sha, rule = coherence_rule())
    c = load_corpus(dir, texts)
    m = c.manifest
    m["config"]["seed"] == M212_POOL_SEED || error("$dir: expected pool seed $M212_POOL_SEED")
    get(m, "held_out_removed", 0) > 0 || error("$dir: held-out texts were not removed")
    style = get(m, "style", nothing)
    if name == "control"
        isnothing(style) || error("$dir: the control pool has no style")
    else
        !isnothing(style) && style["source"] == name || error("$dir: expected style source $name")
        style["population_sha256"] == population_sha || error("$dir: drawn with another population file")
        get(m["config"]["style"], "letter_forms", "none") == rule.letter_forms ||
            error("$dir: letter forms other than the rule's $(rule.letter_forms)")
    end
    coherence = get(m, "coherence", nothing)
    isnothing(coherence) && error("$dir: no coherence checks")
    all(Float64.(vcat(coherence["thresholds"][k])) == Float64.(vcat(v)) for (k, v) in rule.thresholds) ||
        error("$dir: coherence thresholds differ from the rule")
    coherence["read_model_sha256"] == rule.model || error("$dir: read back with another model")
    coherence["fallbacks"] <= rule.max_fallback_share * coherence["samples"] ||
        error("$dir: $(coherence["fallbacks"]) fallbacks in $(coherence["samples"]) samples")
    return c
end

# Attempts of a sample's coherence checks, from its InkML source annotation
# (1: passed at once).
function attempts(xml)
    m = match(r"\"coherence\":\{\"attempts\":(\d+),", xml)
    isnothing(m) && error("a sample without coherence record")
    return parse(Int, m[1])
end

# Same training ids and the same text for every id in the three pools; no
# NLUK token and no held-out prompt text in them. Returns the ids and, per
# pool, the ids of the samples drawn again by the coherence checks.
function check_style_pools(pools, excluded, held)
    ids = Dict(n => sort([e.id for e in pools[n].groups["train"]]) for n in POOLS)
    ids["control"] == ids["population"] == ids["random"] || error("pools differ in their training ids")
    truths = Dict{String,Dict{Int,String}}()
    regenerated = Dict{String,Set{Int}}()
    for n in POOLS
        truths[n], regenerated[n] = Dict{Int,String}(), Set{Int}()
        for e in pools[n].groups["train"]
            xml = read(e.path, String)
            truths[n][e.id] = read_inkml(xml).truth
            attempts(xml) > 1 && push!(regenerated[n], e.id)
        end
    end
    all(truths["control"][i] == truths["population"][i] == truths["random"][i] for i in ids["control"]) ||
        error("pools differ in their texts")
    audit_text(values(truths["control"]), excluded)
    any(t -> held_out_key(t) in held, values(truths["control"])) && error("a held-out text in a pool")
    return ids["control"], regenerated
end

family(arm) = split(arm, '-')[1]
real_recipe(arm) = endswith(arm, "-SA") ? "SA" : "C"
extra_ids(ids, seed, epoch) = shuffle(Xoshiro(hash((seed, epoch, :m212_extra))), ids)[1:M212_EXTRA]
pr_source(seed, epoch, id) = rand(Xoshiro(hash((seed, epoch, id, :m212_pr)))) < 0.5 ? "population" : "random"

function extra_source(arm, seed, epoch, id)
    f = family(arm)
    f in ("C", "I") && return "control"
    f == "P" && return "population"
    f == "R" && return "random"
    return pr_source(seed, epoch, id)
end

# The extra synthetic samples of one epoch, loaded and preprocessed now (the
# pools are not kept in memory), with the count per pool and the number the
# coherence checks drew again.
function epoch_extra(arm, pools, ids, regenerated, seed, epoch, config, classes, plain)
    drawn = extra_ids(ids, seed, epoch)
    by_id = Dict(n => Dict(e.id => e for e in pools[n].groups["train"]) for n in POOLS if haskey(pools, n))
    sources = [extra_source(arm, seed, epoch, id) for id in drawn]
    entries = [by_id[s][id] for (s, id) in zip(sources, drawn)]
    loaded = load_samples(entries, config, classes; reorder = plain)
    samples = [Sample(s.id + POOL_OFFSET, s.truth, s.features, s.labels) for s in loaded]
    counts = Dict{String,Int}(n => count(==(n), sources) for n in POOLS)
    # Samples the coherence checks drew again, for the rejection rate per arm.
    counts["regenerated"] = count(((s, id),) -> id in regenerated[s], zip(sources, drawn))
    return samples, counts
end

function m2_12(synth, robust28, robust29, numeric, numeric29, special, special29, real, sessions, list,
               texts, control, population, random, population_sha, start, start_prefix, out, seed, arm;
               epochs = 6, blas = 1, dry_run = false, check = false, mode = :strokes)
    arm in M212_ARMS || error("arms: $(join(M212_ARMS, ", "))")
    blas in (1, 2) || error("--blas is 1 or 2")
    occursin(r"^[0-9a-f]{16}$", start_prefix) || error("START_SHA_PREFIX: 16 hex digits")
    occursin(r"^[0-9a-f]{64}$", population_sha) || error("POPULATION_SHA256: 64 hex digits")
    mix = m29_mix(synth, robust28, robust29, numeric, numeric29, special, special29, real, list, texts, seed;
                  delayed = true, mode)
    BLAS.set_num_threads(blas)
    (; threads, chars, corpora, delayed1, audit) = mix
    d = delayed1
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

    # The three pools, checked together whatever the arm.
    pools = Dict(n => pool_corpus(dir, texts, n, population_sha)
                 for (n, dir) in zip(POOLS, (control, population, random)))
    pool_ids, regenerated = check_style_pools(pools, exclusions(list), held_out_texts())
    length(pool_ids) >= M212_EXTRA || error("a pool has fewer than $M212_EXTRA training samples")

    weights = joinpath(start, "model.safetensors")
    labels = joinpath(start, "model.alphabet.txt")
    readlines(labels) == [string.(chars); "<blank>"] || error("unexpected alphabet in $start")
    base_sha = digest(weights)
    startswith(base_sha, start_prefix) || error("start model $base_sha does not match $start_prefix")
    startswith(base_sha, rule_start(arm, seed)) ||
        error("start model $base_sha is not the rule's start of $arm, seed $seed")
    header = open(io -> JSON.parse(read(io, Int(ltoh(read(io, UInt64))))), weights)
    hidden = parse(Int, header["__metadata__"]["hidden"])
    model = CtcModel(length(chars) + 1; layers = 3, hidden, seed)
    restore!(model, weights)
    shapes = [size(p) for p in Flux.trainables(model)]

    hashes(n) = (; dir = corpora[n].dir, sha256 = corpora[n].sha256, indexes = corpora[n].hashes)
    pool_info(n) = (; dir = pools[n].dir, sha256 = pools[n].sha256, indexes = pools[n].hashes,
                    style = get(pools[n].manifest, "style", nothing),
                    coherence = pools[n].manifest["coherence"])
    settings = (; arm, seed, epochs, hidden, real_recipe = real_recipe(arm), extra_family = family(arm),
                real_epoch_offset = REAL_EPOCH_OFFSET,
                synth = hashes("tablet"), robust28 = hashes("robust28"), robust29 = hashes("robust29"),
                numeric = hashes("numeric"), numeric29 = hashes("numeric29"),
                special = hashes("special"), special29 = hashes("special29"), d.data...,
                sessions = sessions_info, sessions_words = length(extra), pool_words = length(pool),
                pools = Dict(n => pool_info(n) for n in POOLS), pool_train_samples = length(pool_ids),
                pool_regenerated = Dict(n => length(regenerated[n]) for n in POOLS),
                population_sha256 = population_sha,
                texts, texts_sha256 = digest(texts), excluded_sha256 = NLUK_SHA, audit,
                base = start, base_sha256 = base_sha, alphabet_sha256 = digest(labels),
                rest_ids = [s.id for s in rest], real_ids = [w.id for w in real_words],
                julia = string(VERSION), flux = string(pkgversion(Flux)), threads, blas_threads = blas,
                training_commit = readchomp(`git -C $ROOT rev-parse HEAD`),
                script_sha256 = digest(@__FILE__),
                rule_sha256 = digest(joinpath(ROOT, "eval", "thresholds", "m2.12-styles.toml")),
                optimizer = "Adam", learning_rate = 0.001f0, batch_size = 32, clip_norm = 5f0,
                mark_order = mode, config, real_per_epoch = M211_REAL, extra_per_epoch = M212_EXTRA,
                samples_per_epoch = M211_REAL + length(rest) + M212_EXTRA)
    settings.samples_per_epoch == 9003 || error("expected 9,003 samples per epoch, got $(settings.samples_per_epoch)")
    if check
        fallback = Ref(0)
        words = epoch_words(real_recipe(arm), real_words, pool, seed, REAL_EPOCH_OFFSET + 1, config, fallback)
        extras, counts = epoch_extra(arm, pools, pool_ids, regenerated, seed, 1, config, classes, plain)
        println(JSON.json((; arm, seed, hidden, real = length(words), rest = length(rest), extra = length(extras),
                           extra_sources = counts, pool_train = length(pool_ids), fallback = fallback[],
                           base_sha256 = base_sha, max_rss_bytes = Sys.maxrss())))
        return nothing
    end
    dir = joinpath(out, string(seed), arm * (dry_run ? "-dry" : ""))
    mkpath(dirname(abspath(dir)))
    mkdir(dir)
    rule = Flux.OptimiserChain(Flux.ClipNorm(settings.clip_norm), Flux.Adam(settings.learning_rate))
    state = Flux.setup(rule, model)
    if dry_run
        fallback = Ref(0)
        words = epoch_words(real_recipe(arm), real_words, pool, seed, REAL_EPOCH_OFFSET + 1, config, fallback)
        extras, counts = epoch_extra(arm, pools, pool_ids, regenerated, seed, 1, config, classes, plain)
        longest = sort(sort([words; rest; extras]; by = frames, rev = true)[1:32]; by = frames)
        update() = train_epoch!(deepcopy(model), Flux.setup(rule, deepcopy(model)), longest, 32, Xoshiro(seed))
        update()  # compiles
        # Median of three timed updates, for the BLAS choice of [training].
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
            epoch1_extra_ids_sha256 = bytes2hex(SHA.sha256(join(string.(s.id for s in extras), ','))))))
        println("dry run $arm seed $seed: $(length(words)) + $(length(rest)) + $(length(extras)), ",
                "update $(round(seconds; digits = 2)) s, peak RSS $(Sys.maxrss() ÷ 2^20) MiB")
        return nothing
    end
    history = NamedTuple[]
    record() = write(joinpath(dir, "run.json"), JSON.json((; settings, history)))
    record()
    rng = Xoshiro(seed + 212)
    for epoch in 1:epochs
        t = time()
        fallback = Ref(0)
        words = epoch_words(real_recipe(arm), real_words, pool, seed, REAL_EPOCH_OFFSET + epoch, config, fallback)
        extras, counts = epoch_extra(arm, pools, pool_ids, regenerated, seed, epoch, config, classes, plain)
        loss = train_epoch!(model, state, sort([words; rest; extras]; by = frames), settings.batch_size, rng)
        push!(history, (; epoch, loss, seconds = time() - t, max_rss_bytes = Sys.maxrss(),
                        augment_fallback = fallback[], extra_sources = counts,
                        real_ids_sha256 = bytes2hex(SHA.sha256(join(string.(s.id for s in words), ','))),
                        extra_ids_sha256 = bytes2hex(SHA.sha256(join(string.(s.id for s in extras), ',')))))
        record()
        println("$arm seed $seed epoch $epoch loss $loss seconds $(round(time() - t; digits = 1))")
        flush(stdout)
    end
    [size(p) for p in Flux.trainables(model)] == shapes || error("the architecture changed")
    params = reduce(vcat, vec.(Flux.trainables(model)))
    version = bytes2hex(SHA.sha256(reinterpret(UInt8, params)))[1:12] * "-$epochs"
    metadata = (; id = "inkcommons/m212-$arm", version, languages = LANGUAGES,
                training_commit = settings.training_commit, mark_order = mode)
    save_model(joinpath(dir, "model.safetensors"), model, [string.(chars); "<blank>"]; metadata, config)
    read(joinpath(dir, "model.alphabet.txt")) == read(labels) || error("alphabet changed")
    return dir
end

function m2_12_main(args)
    length(args) >= 20 || error("usage: see the header of ml/scripts/m2_12.jl")
    pos, flags = args[1:20], args[21:end]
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
    m2_12(pos[1:18]..., parse(Int, pos[19]), pos[20]; opts...)
end

if abspath(PROGRAM_FILE) == @__FILE__
    BLAS.set_num_threads(1)
    m2_12_main(ARGS)
end
