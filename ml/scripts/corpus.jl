using InkCommonsML
import JSON, SHA, TOML

const ROOT = normpath(joinpath(@__DIR__, "..", ".."))
const INKREC = joinpath(ROOT, "target", "release", Sys.iswindows() ? "inkrec.exe" : "inkrec")
const LANGUAGES = ["fr", "en"]

digest(path) = bytes2hex(open(SHA.sha256, path))

# Held-out prompt texts, as listed by Rust (`inkrec held-out-texts`, the one
# source: crates/eval/src/heldout.rs). Compare with held_out_key: NFC,
# whitespace runs collapsed. inksynth already leaves them out of the training
# pools it draws from; training scripts check again on the loaded truths.
held_out_key(text) = join(split(Base.Unicode.normalize(text, :NFC)), " ")
held_out_texts(inkrec = INKREC) = Set(readlines(`$inkrec held-out-texts`))

# Reserve the survey repertoire independently of the held-out prompts.
function repertoire(texts)
    chars = Set(" ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789" *
                "àâæçéèêëîïôœùûüÿÀÂÆÇÉÈÊËÎÏÔŒÙÛÜŸ" *
                ".,;:!?-–—…’‘ʼ'\"«»“”()&€+/%")
    # Rust verifies the prompt files and resolves both inline and file lists.
    union!(chars, readchomp(`$INKREC check-texts $texts --training-chars`))
    return sort!(collect(chars))
end

struct Entry
    id::Int
    path::String
    language::String
    hand::String
end

# The dataset register gates every training input. Mirror of
# manifest::training_refusal in crates/eval/src/manifest.rs: the reason why
# dataset `id` may not feed a training pool, or nothing.
const REGISTER = joinpath(ROOT, "data", "datasets.toml")
const WORDS_DATASET = "inkcommons-volunteer-words-v1"

function training_refusal(id; register = REGISTER)
    entries = filter(e -> get(e, "id", nothing) == id, TOML.parsefile(register)["dataset"])
    length(entries) == 1 || return "$id is not in the dataset register"
    entry = only(entries)
    get(entry, "status", "") == "rejected" && return "$id is rejected in the dataset register"
    uses = get(entry, "uses", nothing)
    isnothing(uses) && return "$id: the dataset register records no uses"
    training = get(uses, "training", "unknown")
    if training == "prohibited"
        d = get(entry, "training_decision", nothing)
        why = isnothing(d) ? "" : " (decided $(d["decided"]): $(strip(d["reason"])))"
        return "$id: training is prohibited by the dataset register$why"
    end
    training == "unknown" && return "$id: no verified training grant in the dataset register"
    return nothing
end

function require_training(id; register = REGISTER)
    why = training_refusal(id; register)
    isnothing(why) || error(why)
    return nothing
end

# Volunteer maths ink trains only under a per-session condition (its register
# entry): eval-extra sessions whose contributor ticked training, never a test or
# dev list. A corpus manifest cannot show that, so a whole corpus listing it as
# a source is refused here even though training_refusal passes the id.
const MATH_DATASET = "inkcommons-volunteer-math"

# Every registered source of a corpus converted by inkcorpus (its "sources").
# inksynth corpora list their prompt sources, not datasets; bundled converter
# fixtures are synthetic.
function require_training_sources(manifest; register = REGISTER)
    get(manifest, "converter", nothing) == "inkcorpus" || return nothing
    for source in get(manifest, "sources", [])
        get(source, "synthetic", false) === true && startswith(source["id"], "fixture-") && continue
        require_training(source["id"]; register)
        source["id"] == MATH_DATASET &&
            error("$MATH_DATASET trains per session only (eval-extra with training ticked, " *
                  "never test or dev lists): a whole corpus is not a training source")
    end
    return nothing
end

# Inspect index metadata before reading labels. Development runs can omit test indexes.
# Corpora loaded here feed training: their sources must pass the register.
function indexes(corpus, manifest; nluk = false, include_test = true)
    manifest["version"] == 1 || error("expected an inksynth v1 manifest")
    require_training_sources(manifest)
    groups = Dict{String,Vector{Entry}}()
    ids = Set{Int}()
    writers = Dict{String,String}()
    hashes = Dict{String,String}()
    for split in (include_test ? ("train", "valid", "test") : ("train", "valid"))
        entries = groups[split] = Entry[]
        for language in (nluk ? (split == "test" ? ["en", "nl"] : ["en"]) : LANGUAGES)
            group = "$split/$language"
            path = joinpath(corpus, group, "index.jsonl")
            hashes[group] = digest(path)
            before = length(entries)
            for line in eachline(path)
                row = JSON.parse(line)
                id, hand, writer = row["id"], row["hand"], row["writer"]
                id in ids && error("duplicate sample $id")
                push!(ids, id)
                manifest["hands"][hand] == split || error("wrong split for $hand")
                get!(writers, writer, split) == split || error("writer overlap for $writer")
                row["reference_version"] == 1 || error("unknown reference version")
                rel = row["path"]
                startswith(rel, "$group/") && occursin(r"^\w+/(fr|en|nl)/\d+/\d+\.inkml$", rel) ||
                    error("invalid index path $rel")
                push!(entries, Entry(id, joinpath(corpus, rel), language, hand))
            end
            length(entries) - before == manifest["counts"][group] > 0 ||
                error("incomplete index for $group")
        end
    end
    expected = manifest["samples"]
    if !include_test
        expected -= sum(manifest["counts"]["test/$lang"] for lang in (nluk ? ["en", "nl"] : LANGUAGES))
    end
    length(ids) == expected || error("incomplete corpus")
    return groups, hashes
end

struct Sample
    id::Int
    truth::String
    features::Matrix{Float32}
    labels::Vector{Int}
end

# `reorder(entry, xy, offsets)` may return a new stroke order of the ink
# (after the Y flip), for example school order or the delayed-mark order
# that recognition reads.
function load_samples(entries, config, classes; y_up = false, reorder = nothing)
    samples = Vector{Sample}(undef, length(entries))
    Threads.@threads for i in eachindex(entries)
        e = entries[i]
        try
            doc = read_inkml(read(e.path, String))
            doc.hand == e.hand && doc.language == e.language || error("profile/index mismatch")
            isempty(doc.truth) && error("empty prompt")
            y_up && (doc.xy[2, :] .*= -1)
            xy, offsets = isnothing(reorder) ? (doc.xy, doc.offsets) : reorder(e, doc.xy, doc.offsets)
            features = preprocess(xy, offsets; config).features
            labels = [classes[c] for c in doc.truth]
            repeats = count(j -> labels[j] == labels[j-1], 2:length(labels))
            length(labels) + repeats <= size(features, 2) || error("infeasible CTC target")
            samples[i] = Sample(e.id, doc.truth, features, labels)
        catch err
            error("$(e.path): $(sprint(showerror, err))")
        end
    end
    return samples
end
