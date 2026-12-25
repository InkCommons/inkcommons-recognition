# M2.13 training (eval/thresholds/m2.13-lines.toml): two starts, the SA
# real-word levers and synthetic document lines. One process trains one arm
# of one seed, single-threaded.
#
#   julia -t1,0 --project=ml ml/scripts/m2_13.jl train TABLET ROBUST28 ROBUST29 NUMERIC NUMERIC29 \
#       SPECIAL SPECIAL29 PLUCOLL SESSIONS NLUK.txt TEXTS.toml CONTROL DOCS \
#       START_DIR START_SHA_PREFIX OUT SEED ARM [--epochs 6] [--blas 1] [--dry-run | --check]
#   julia -t1,0 --project=ml ml/scripts/m2_13.jl doclines DOCUMENTS NLUK.txt TEXTS.toml OUT [--dropped FILE]
#   julia -t1,0 --project=ml ml/scripts/m2_13.jl docview DOCUMENTS valid|test TEXTS.toml OUT [--dropped FILE]
#
# `train`: the first eleven paths are the M2.11 inputs (ml/scripts/m2_11.jl).
# PLUCOLL and SESSIONS need their training ink only: the validation ink is
# never read (`dev_ink = false`), so it can stay on the maintainer's
# machine. CONTROL is the M2.12 control pool (data/synth/m212/control.toml,
# seed 212), checked against the M2.12 rule's [coherence] section, which
# generated it. DOCS is the document-line pool written by `doclines`,
# filtered by the #388 phase 2 manifest; pass `-` when no document arm runs.
# START_DIR holds the model.safetensors and model.alphabet.txt to start
# from, whose SHA-256 must begin with START_SHA_PREFIX (16 hex digits) and
# with the rule's [start] prefix of ARM and SEED. ARM is one of
#   C     M2.9 delayed, C real words, control extra share (the current mix)
#   SA    M2.9 delayed, SA real words, control extra share
#   I     the M2.12 I-SA checkpoint, SA real words, control extra share
#   D     M2.9 delayed, C real words, filtered document lines
#   D-SA  M2.9 delayed, SA real words, filtered document lines
#   I-D   the M2.12 I-SA checkpoint, SA real words, filtered document lines
# SA real words are the M2.11 [arms.SA] recipe (sessions draw and
# augmentation, fresh each epoch), drawn as epochs 19-24 so they differ
# from every earlier draw (M2.11 1-12, M2.12 13-18). The 2,310 extra ids of
# a pool are drawn per seed and epoch only, so every arm of a pool sees the
# same samples; the control draws differ from M2.12's. The other 4,383
# samples are the M2.9 delayed mix's: 9,003 samples per epoch.
#
# Six epochs, Adam 0.001, clip 5, batch 32, last epoch kept, `strokes` mark
# order. Writes OUT/SEED/ARM/{model.safetensors, model.alphabet.txt,
# run.json}. `--dry-run` times updates on the 32 longest samples of epoch 1
# (on copies: one to compile, then the median of three) and writes dry.json;
# it accepts a document pool below the rule's minimum, to size memory
# before the pool lands. `--check` builds the data and prints counts.
# `--blas N` sets the BLAS threads (1 or 2, [training] of the rule).
#
# `doclines`: the training line pool of [documents]. Reads DOCUMENTS
# (an `inksynth documents` corpus rendered for train) and its train split
# only. One sample per text line: its line InkML (strokes of its words and
# of the crossings-out and underlines on it), labelled with the line's
# reading (without crossed-out words). Leaves out, and counts, lines whose
# reading is empty or has a character outside the model alphabet, an NLUK
# token or a held-out prompt, lines too short for their label, and, with
# `--dropped`, the lines the filter dropped (one line id per line, such as
# `train-00012-03`). Then caps either language at 80 % of the pool. Writes
# OUT/doclines.tsv (id, language, InkML path, its SHA-256, reading) and
# OUT/doclines.json (hashes and counts).
include("m2_12.jl")

# Amendment 1 of the rule (2026-12-25) dropped arm U (unfiltered documents).
const M213_ARMS = ["C", "SA", "I", "D", "D-SA", "I-D"]
const M213_DOC_ARMS = ["D", "D-SA", "I-D"]
const M213_EXTRA = 2310
const DOC_OFFSET = 9_000_000
const M213_REAL_EPOCH_OFFSET = 18
const MIN_DOC_LINES = 18_000
const MAX_LANGUAGE_SHARE = 0.8
const M213_RULE = joinpath(ROOT, "eval", "thresholds", "m2.13-lines.toml")

m213_recipe(arm) = arm in ("C", "D") ? "C" : "SA"
m213_start(arm) = arm in ("I", "I-D") ? "isa" : "m29"
m213_pool(arm) = arm in ("C", "SA", "I") ? "control" : "docs"
m213_extra_ids(ids, seed, epoch, pool) = shuffle(Xoshiro(hash((seed, epoch, pool, :m213_extra))), ids)[1:M213_EXTRA]

"First 16 hex digits of the SHA-256 of the start of `arm` and `seed` ([start] of the rule)."
function m213_rule_start(arm, seed)
    s = TOML.parsefile(M213_RULE)["start"]
    table = m213_start(arm) == "isa" ? s["isa_sha256_prefix"] : s["m29_sha256_prefix"]
    return table[string(seed)]
end

# ------------------------------------------------------------ document lines --

"The reading of a document line, or the reason it is left out of the pool."
function line_verdict(reading, classes, excluded, held)
    isempty(reading) && return :empty
    all(c -> haskey(classes, c), reading) || return :alphabet
    any(m -> lowercase(m.match) in excluded, eachmatch(r"\p{L}+", reading)) && return :nluk
    held_out_key(reading) in held && return :held_out
    return :kept
end

"At most `share` of `rows` in either language: the surplus of the larger one, dropped by a seeded draw."
function cap_languages(rows, share; seed = 213)
    n = length(rows)
    by = Dict(l => [r for r in rows if r.language == l] for l in unique(r.language for r in rows))
    for (l, group) in by
        others = n - length(group)
        # The largest k with k / (k + others) <= share.
        keep = others == 0 ? 0 : min(length(group), floor(Int, share * others / (1 - share) + 1e-9))
        keep < length(group) || continue
        kept = Set(r.id for r in shuffle(Xoshiro(hash((seed, l, :m213_language))), group)[1:keep])
        rows = [r for r in rows if r.language != l || r.id in kept]
        return rows, length(group) - keep
    end
    return rows, 0
end

"""
Points and stroke offsets of a document-line InkML (plain traces, no
profile annotations, as `inksynth documents --render` writes them): X and Y
of each point, offsets from zero including the final point count, as
`read_inkml` returns them.
"""
function line_ink(xml::AbstractString)
    xs, ys, offsets = Float32[], Float32[], UInt32[0]
    for m in eachmatch(r"<trace\b[^>]*>([^<]*)</trace>", xml)
        for point in split(m[1], ',')
            v = split(strip(point))
            isempty(v) && continue
            push!(xs, parse(Float32, v[1])); push!(ys, parse(Float32, v[2]))
        end
        length(xs) > offsets[end] || error("an empty trace")
        push!(offsets, length(xs))
    end
    length(offsets) > 1 || error("no trace")
    return (; xy = permutedims([xs ys]), offsets)
end

function doclines(documents, list, texts, out; dropped = nothing, mode = :strokes)
    m = JSON.parsefile(joinpath(documents, "manifest.json"))
    m["kind"] == "documents" || error("$documents is not an inksynth documents corpus")
    train = m["splits"]["train"]
    train["rendered"] === true || error("$documents: the train split was not rendered (--render train)")
    index = joinpath(documents, "train", "index.jsonl")
    digest(index) == train["index_sha256"] || error("$documents: train index differs from its manifest")
    chars = extended_alphabet(repertoire(texts), M27B_ADD)
    classes = Dict(c => i for (i, c) in enumerate(chars))
    excluded, held = exclusions(list), held_out_texts()
    drop = isnothing(dropped) ? Set{String}() : Set(filter(!isempty, strip.(readlines(dropped))))
    config = FeatureConfig(step = 0.15f0)
    plain = arranger(Dict{Symbol,Dict{Int,Matrix{UInt32}}}(), Dict{Int,Symbol}(), mode)
    counts = Dict{String,Int}("lines" => 0, "filter_dropped" => 0, "too_short" => 0)
    rows = NamedTuple[]
    seen = Set{String}()
    for line in eachline(index)
        doc = JSON.parse(line)
        startswith(doc["id"], "train-") || error("a non-train document in the train index")
        for l in doc["images"]["lines"]
            counts["lines"] += 1
            id = splitext(basename(l["inkml"]))[1]
            id in seen && error("duplicate line $id")
            push!(seen, id)
            if id in drop
                counts["filter_dropped"] += 1
                continue
            end
            verdict = line_verdict(l["reading"], classes, excluded, held)
            if verdict != :kept
                counts[string(verdict)] = get(counts, string(verdict), 0) + 1
                continue
            end
            path = joinpath(documents, l["inkml"])
            digest(path) == l["inkml_sha256"] || error("$path differs from its index")
            ink = line_ink(read(path, String))
            xy, offsets = plain((; id = 0), ink.xy, ink.offsets)
            if !feasible([classes[c] for c in l["reading"]], preprocess(xy, offsets; config).features)
                counts["too_short"] += 1
                continue
            end
            push!(rows, (; id, language = doc["language"], path = l["inkml"], sha256 = l["inkml_sha256"],
                         reading = l["reading"]))
        end
    end
    isempty(setdiff(drop, seen)) || error("--dropped lists lines that are not in the train split")
    rows, capped = cap_languages(rows, MAX_LANGUAGE_SHARE)
    counts["language_capped"] = capped
    any(occursin(r"[\t\n]", r.reading) for r in rows) && error("a reading with a tab or a newline")
    mkpath(out)
    tsv = joinpath(out, "doclines.tsv")
    open(tsv, "w") do io
        for r in rows
            println(io, join((r.id, r.language, r.path, r.sha256, r.reading), '\t'))
        end
    end
    languages = Dict(l => count(r -> r.language == l, rows) for l in unique(r.language for r in rows))
    info = (; format = "inkcommons-m213-doclines", version = 1, filtered = !isnothing(dropped),
            documents = abspath(documents), documents_manifest_sha256 = digest(joinpath(documents, "manifest.json")),
            train_index_sha256 = train["index_sha256"],
            dropped_sha256 = isnothing(dropped) ? nothing : digest(dropped), dropped_listed = length(drop),
            excluded_sha256 = digest(list), texts_sha256 = digest(texts), alphabet = String(chars),
            mark_order = mode, counts, languages, lines = length(rows), doclines_sha256 = digest(tsv),
            script_sha256 = digest(@__FILE__))
    write(joinpath(out, "doclines.json"), JSON.json(info))
    println("doclines: $(length(rows)) lines ($(JSON.json(languages))) of $(counts["lines"]); ",
            "left out $(JSON.json(counts))")
    return info
end

"A document-line pool written by `doclines`, checked."
function doc_pool(dir, list, texts, chars; filtered, dry_run = false)
    info = JSON.parsefile(joinpath(dir, "doclines.json"))
    info["format"] == "inkcommons-m213-doclines" && info["version"] == 1 || error("$dir: not a doclines pool")
    info["filtered"] == filtered || error("$dir: expected a $(filtered ? "filtered" : "unfiltered") pool")
    tsv = joinpath(dir, "doclines.tsv")
    digest(tsv) == info["doclines_sha256"] || error("$dir: doclines.tsv differs from doclines.json")
    info["excluded_sha256"] == digest(list) && info["texts_sha256"] == digest(texts) &&
        info["alphabet"] == String(chars) || error("$dir: built with another exclusion list, register or alphabet")
    documents = info["documents"]
    digest(joinpath(documents, "manifest.json")) == info["documents_manifest_sha256"] ||
        error("$dir: the documents changed")
    rows = [split(l, '\t') for l in eachline(tsv)]
    entries = [(; id = DOC_OFFSET + i, line = String(r[1]), language = String(r[2]),
                path = joinpath(documents, r[3]), sha256 = String(r[4]), truth = String(r[5]))
               for (i, r) in enumerate(rows)]
    length(entries) == info["lines"] || error("$dir: line count differs")
    shares = [count(e -> e.language == l, entries) / length(entries) for l in unique(e.language for e in entries)]
    all(<=(MAX_LANGUAGE_SHARE + 1e-9), shares) || error("$dir: a language above $(MAX_LANGUAGE_SHARE)")
    length(entries) >= MIN_DOC_LINES || dry_run ||
        error("$dir: $(length(entries)) lines, fewer than the rule's $MIN_DOC_LINES")
    length(entries) >= M213_EXTRA || error("$dir: fewer than $M213_EXTRA lines")
    return (; dir, info, entries, sha256 = digest(joinpath(dir, "doclines.json")))
end

function doc_samples(entries, classes, plain, config)
    samples = Vector{Sample}(undef, length(entries))
    Threads.@threads for i in eachindex(entries)
        e = entries[i]
        bytes = read(e.path)
        bytes2hex(SHA.sha256(bytes)) == e.sha256 || error("$(e.path) changed")
        ink = line_ink(String(bytes))
        xy, offsets = plain(e, ink.xy, ink.offsets)
        features = preprocess(xy, offsets; config).features
        labels = [classes[c] for c in e.truth]
        feasible(labels, features) || error("$(e.path): infeasible CTC target")
        samples[i] = Sample(e.id, e.truth, features, labels)
    end
    return samples
end

# The 2,310 extra synthetic samples of one epoch, from the arm's pool.
function m213_extra(arm, control, regenerated, docs, seed, epoch, config, classes, plain)
    pool = m213_pool(arm)
    if pool == "control"
        drawn = m213_extra_ids(control.ids, seed, epoch, pool)
        loaded = load_samples([control.by_id[id] for id in drawn], config, classes; reorder = plain)
        samples = [Sample(s.id + POOL_OFFSET, s.truth, s.features, s.labels) for s in loaded]
        return samples, Dict(pool => length(drawn), "regenerated" => count(in(regenerated), drawn))
    end
    p = docs[pool]
    drawn = m213_extra_ids(collect(eachindex(p.entries)), seed, epoch, pool)
    samples = doc_samples(p.entries[drawn], classes, plain, config)
    return samples, Dict(pool => length(drawn), "regenerated" => 0)
end

# ------------------------------------------------------------------ training --

function m2_13(synth, robust28, robust29, numeric, numeric29, special, special29, real, sessions, list,
               texts, control_dir, docs_dir, start, start_prefix, out, seed, arm;
               epochs = 6, blas = 1, dry_run = false, check = false, mode = :strokes)
    arm in M213_ARMS || error("arms: $(join(M213_ARMS, ", "))")
    blas in (1, 2) || error("--blas is 1 or 2")
    occursin(r"^[0-9a-f]{16}$", start_prefix) || error("START_SHA_PREFIX: 16 hex digits")
    arm in M213_DOC_ARMS && docs_dir == "-" && error("arm $arm needs the document-line pools")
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
    # The document-line pool, checked whatever the arm.
    docs = Dict{String,Any}()
    if docs_dir != "-"
        docs["docs"] = doc_pool(docs_dir, list, texts, chars; filtered = true, dry_run)
        for p in values(docs)
            audit_text((e.truth for e in p.entries), excluded)
            any(e -> held_out_key(e.truth) in held, p.entries) && error("a held-out text in $(p.dir)")
        end
    end

    weights = joinpath(start, "model.safetensors")
    labels = joinpath(start, "model.alphabet.txt")
    readlines(labels) == [string.(chars); "<blank>"] || error("unexpected alphabet in $start")
    base_sha = digest(weights)
    startswith(base_sha, start_prefix) || error("start model $base_sha does not match $start_prefix")
    startswith(base_sha, m213_rule_start(arm, seed)) ||
        error("start model $base_sha is not the rule's start of $arm, seed $seed")
    header = open(io -> JSON.parse(read(io, Int(ltoh(read(io, UInt64))))), weights)
    hidden = parse(Int, header["__metadata__"]["hidden"])
    hidden == 64 || error("expected 64 units, got $hidden")
    model = CtcModel(length(chars) + 1; layers = 3, hidden, seed)
    restore!(model, weights)
    shapes = [size(p) for p in Flux.trainables(model)]

    hashes(n) = (; dir = corpora[n].dir, sha256 = corpora[n].sha256, indexes = corpora[n].hashes)
    doc_info(p) = (; dir = p.dir, sha256 = p.sha256, lines = length(p.entries), info = p.info)
    settings = (; arm, seed, epochs, hidden, real_recipe = m213_recipe(arm), extra_pool = m213_pool(arm),
                start_kind = m213_start(arm), real_epoch_offset = M213_REAL_EPOCH_OFFSET,
                synth = hashes("tablet"), robust28 = hashes("robust28"), robust29 = hashes("robust29"),
                numeric = hashes("numeric"), numeric29 = hashes("numeric29"),
                special = hashes("special"), special29 = hashes("special29"), d.data..., dev_ink = false,
                sessions = sessions_info, sessions_words = length(extra), pool_words = length(pool),
                control = (; dir = c.dir, sha256 = c.sha256, indexes = c.hashes, coherence = c.manifest["coherence"],
                           train_samples = length(ids), regenerated = length(regenerated)),
                documents = Dict(k => doc_info(p) for (k, p) in docs),
                texts, texts_sha256 = digest(texts), excluded_sha256 = NLUK_SHA, audit,
                base = start, base_sha256 = base_sha, alphabet_sha256 = digest(labels),
                rest_ids = [s.id for s in rest], real_ids = [w.id for w in real_words],
                julia = string(VERSION), flux = string(pkgversion(Flux)), threads, blas_threads = blas,
                training_commit = readchomp(`git -C $ROOT rev-parse HEAD`),
                script_sha256 = digest(@__FILE__), rule_sha256 = digest(M213_RULE),
                optimizer = "Adam", learning_rate = 0.001f0, batch_size = 32, clip_norm = 5f0,
                mark_order = mode, config, real_per_epoch = M211_REAL, extra_per_epoch = M213_EXTRA,
                samples_per_epoch = M211_REAL + length(rest) + M213_EXTRA)
    settings.samples_per_epoch == 9003 || error("expected 9,003 samples per epoch, got $(settings.samples_per_epoch)")
    epoch_data(epoch, fallback) =
        (epoch_words(m213_recipe(arm), real_words, pool, seed, M213_REAL_EPOCH_OFFSET + epoch, config, fallback),
         m213_extra(arm, control, regenerated, docs, seed, epoch, config, classes, plain)...)
    if check
        fallback = Ref(0)
        words, extras, counts = epoch_data(1, fallback)
        println(JSON.json((; arm, seed, hidden, real = length(words), rest = length(rest), extra = length(extras),
                           extra_sources = counts, control_train = length(ids),
                           documents = Dict(k => length(p.entries) for (k, p) in docs), fallback = fallback[],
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
            documents_below_minimum = any(p -> length(p.entries) < MIN_DOC_LINES, values(docs)),
            epoch1_extra_ids_sha256 = bytes2hex(SHA.sha256(join(string.(s.id for s in extras), ','))))))
        println("dry run $arm seed $seed: $(length(words)) + $(length(rest)) + $(length(extras)), ",
                "update $(round(seconds; digits = 2)) s, peak RSS $(Sys.maxrss() ÷ 2^20) MiB")
        return nothing
    end
    history = NamedTuple[]
    record() = write(joinpath(dir, "run.json"), JSON.json((; settings, history)))
    record()
    rng = Xoshiro(seed + 213)
    for epoch in 1:epochs
        t = time()
        fallback = Ref(0)
        words, extras, counts = epoch_data(epoch, fallback)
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
    metadata = (; id = "inkcommons/m213-$arm", version, languages = LANGUAGES,
                training_commit = settings.training_commit, mark_order = mode)
    save_model(joinpath(dir, "model.safetensors"), model, [string.(chars); "<blank>"]; metadata, config)
    read(joinpath(dir, "model.alphabet.txt")) == read(labels) || error("alphabet changed")
    return dir
end

# ------------------------------------------------------------ document views --
# `docview`: one split of an `inksynth documents` corpus as a v1 line corpus
# that `inkrec batch` reads with the rule's [decoder] (amendment 1): valid,
# the secondary signal, and test, read once. The truth comes from each
# document's DocumentTruth v1 (SPLIT/<id>.truth.json, checked against the
# index), as `inksynth documents --render` uses it: a line's ink is the
# page strokes of its words and of the crossings-out and underlines on it,
# in page order, and its reading is its text without the crossed-out
# words. Lines with an empty reading are left out and counted.
const DOC_VIEW_FORMAT = "inkcommons-m213-docview"

"The reading of line `i` (from 0) of a DocumentTruth v1: its text without the words a crossing-out targets."
function truth_reading(truth, i)
    struck = Set(t[2] for d in truth["drawings"] if d["kind"] == "crossing-out" for t in d["targets"] if t[1] == i)
    words = split(truth["lines"][i+1]["text"], ' ')
    return join([w for (k, w) in enumerate(words) if !((k - 1) in struck)], ' ')
end

"Page stroke indices (from 0) of line `i`: its words', and the crossings-out and underlines on it, sorted."
function truth_line_strokes(truth, i)
    strokes = Int[s for w in truth["lines"][i+1]["words"] for s in w]
    for d in truth["drawings"]
        d["kind"] in ("crossing-out", "underline") && any(t -> t[1] == i, d["targets"]) && append!(strokes, d["strokes"])
    end
    return sort!(strokes)
end

xml_escape(s) = replace(s, '&' => "&amp;", '<' => "&lt;", '>' => "&gt;")

"A line InkML: the page's trace format, a profile (truth, hand, language) and the selected page traces."
function line_inkml(context, traces, strokes, reading, hand, language)
    io = IOBuffer()
    println(io, """<?xml version="1.0" encoding="UTF-8"?>\n<ink xmlns="http://www.w3.org/2003/InkML">""")
    println(io, "  ", context)
    println(io, """  <annotation type="truth">$(xml_escape(reading))</annotation>""")
    println(io, """  <annotation type="hand">$(xml_escape(hand))</annotation>""")
    println(io, """  <annotation type="language">$(xml_escape(language))</annotation>""")
    println(io, """  <annotation type="inkcommons-profile" encoding="application/json">{"version":1,"traceIds":[],"truthSpans":[],"recognition":null}</annotation>""")
    for s in strokes
        println(io, "  ", traces[s+1])
    end
    print(io, "</ink>\n")
    return String(take!(io))
end

function docview(documents, split, texts, out; dropped = nothing)
    split in ("valid", "test") || error("docview reads valid or test")
    split == "test" && !isnothing(dropped) && error("the filter never reads the test split: no --dropped")
    split == "valid" && isnothing(dropped) && error("valid needs --dropped (the filter's dropped-valid.txt)")
    m = JSON.parsefile(joinpath(documents, "manifest.json"))
    m["kind"] == "documents" || error("$documents is not an inksynth documents corpus")
    index = joinpath(documents, split, "index.jsonl")
    index_sha256 = digest(index)
    index_sha256 == m["splits"][split]["index_sha256"] || error("$documents: $split index differs from its manifest")
    drop = isnothing(dropped) ? Set{String}() : Set(filter(!isempty, strip.(readlines(dropped))))
    ispath(out) && error("$out exists")
    counts = Dict{String,Int}("lines" => 0, "filter_dropped" => 0, "empty" => 0)
    groups = Dict{String,Vector{String}}()
    hands = Dict{String,String}()
    seen = Set{String}()
    n = 0
    for line in eachline(index)
        doc = JSON.parse(line)
        id = doc["id"]
        startswith(id, split * "-") || error("a document of another split in the $split index: $id")
        for (key, sha) in (("truth", "truth_sha256"), ("inkml", "inkml_sha256"))
            digest(joinpath(documents, doc[key])) == doc[sha] || error("$(doc[key]) differs from its index")
        end
        truth = JSON.parsefile(joinpath(documents, doc["truth"]))
        truth["version"] == 1 && truth["id"] == id && truth["split"] == split ||
            error("$(doc["truth"]): not the DocumentTruth v1 of $id")
        xml = read(joinpath(documents, doc["inkml"]), String)
        context = match(r"<context>.*?</context>"s, xml)
        isnothing(context) && error("$(doc["inkml"]): no trace format")
        traces = [t.match for t in eachmatch(r"<trace\b[^>]*>[^<]*</trace>", xml)]
        language, hand = truth["language"], doc["hand"]
        language in ("fr", "en") || error("$id: language $language")
        get!(hands, hand, split)
        for i in 0:length(truth["lines"])-1
            counts["lines"] += 1
            lid = string(id, "-", lpad(i, 2, '0'))
            push!(seen, lid)
            if lid in drop
                counts["filter_dropped"] += 1
                continue
            end
            reading = truth_reading(truth, i)
            if isempty(reading)
                counts["empty"] += 1
                continue
            end
            strokes = truth_line_strokes(truth, i)
            (isempty(strokes) || last(strokes) >= length(traces)) && error("$lid: strokes outside the page")
            path = "$split/$language/$lid.inkml"
            mkpath(joinpath(out, split, language))
            write(joinpath(out, path), line_inkml(context.match, traces, strokes, reading, hand, language))
            n += 1
            push!(get!(groups, language, String[]),
                  JSON.json((; hand, id = n, path, reference_version = 1, unit = "line", writer = doc["writer"])))
        end
    end
    isempty(setdiff(drop, seen)) || error("--dropped lists lines that are not in the $split split")
    sort(collect(keys(groups))) == ["en", "fr"] || error("$split: expected French and English lines")
    for (language, rows) in groups
        open(joinpath(out, split, language, "index.jsonl"), "w") do io
            foreach(r -> println(io, r), rows)
        end
    end
    info = (; version = 1, format = DOC_VIEW_FORMAT, split,
            counts = Dict("$split/$l" => length(r) for (l, r) in groups), hands,
            # The decoder resources bind to the synthetic training register, as for PluColl.
            texts_sha256 = digest(texts),
            documents = abspath(documents), documents_manifest_sha256 = digest(joinpath(documents, "manifest.json")),
            index_sha256, dropped_sha256 = isnothing(dropped) ? nothing : digest(dropped),
            left_out = counts, lines = n, script_sha256 = digest(@__FILE__))
    write(joinpath(out, "manifest.json"), JSON.json(info))
    println("docview $split: $n lines ($(JSON.json(info.counts))); left out $(JSON.json(counts))")
    return info
end

function m2_13_main(args)
    isempty(args) && error("usage: see the header of ml/scripts/m2_13.jl")
    cmd, rest = args[1], args[2:end]
    if cmd == "doclines"
        length(rest) in (4, 6) || error("doclines DOCUMENTS NLUK.txt TEXTS.toml OUT [--dropped FILE]")
        dropped = length(rest) == 6 ? (rest[5] == "--dropped" ? rest[6] : error("unknown option $(rest[5])")) :
                  nothing
        return doclines(rest[1:4]...; dropped)
    end
    if cmd == "docview"
        length(rest) in (4, 6) || error("docview DOCUMENTS valid|test TEXTS.toml OUT [--dropped FILE]")
        dropped = length(rest) == 6 ? (rest[5] == "--dropped" ? rest[6] : error("unknown option $(rest[5])")) :
                  nothing
        return docview(rest[1:4]...; dropped)
    end
    cmd == "train" || error("commands: train, doclines, docview")
    length(rest) >= 18 || error("usage: see the header of ml/scripts/m2_13.jl")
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
    m2_13(pos[1:16]..., parse(Int, pos[17]), pos[18]; opts...)
end

if abspath(PROGRAM_FILE) == @__FILE__
    BLAS.set_num_threads(1)
    m2_13_main(ARGS)
end
