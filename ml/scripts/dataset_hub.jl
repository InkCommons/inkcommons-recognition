# Pack, verify and (after the maintainer's go only) upload a synthetic
# documents corpus as a Hugging Face dataset (ADR 0054). Synthetic data only.
#   julia --project=ml ml/scripts/dataset_hub.jl pack CORPUS FILTER_DIR OUT
#   julia --project=ml ml/scripts/dataset_hub.jl verify OUT
#   julia --project=ml ml/scripts/dataset_hub.jl upload OUT REPO --maintainer-go
# CORPUS is an `inksynth documents` directory with train and valid rendered,
# FILTER_DIR the output of `teacher_filter.jl filter` for train and valid.
# `pack` checks every source file against the corpus hashes, writes sharded
# files, the dataset card, the datasheet, REUSE information and SHA256SUMS.
# `verify` checks every file and every shard member against them. `upload`
# verifies, then calls the `hf` CLI: run it only after the maintainer's go.
import JSON
import SHA

const REPO_ROOT = normpath(joinpath(@__DIR__, "..", ".."))
const SHARD = Dict("lines" => 2000, "pages" => 250, "documents" => 250)
const HUB_SPLIT = Dict("train" => "train", "valid" => "validation", "test" => "test")
const PLUCOLL_CREDIT = "PluColl, L. Schomaker et al., NICI/HP 1994, Zenodo 7894283 (https://zenodo.org/records/7894283), CC BY 4.0"

# Known limits of an ink engine commit, stated in the datasheet of every
# corpus drawn with it.
const ENGINE_LIMITS = Dict(
    "a250a51c3d2514a5a795ee46d71414568ce1aa97" =>
        "the ink engine commit predates the word-gap fix of InkCommons Cursive (issues 56 and 57, commit ef369fc): " *
        "in four hands (anglaise, manuscript, anglaise-1900, connected) the ink of some words can " *
        "touch or overlap the next word. The word truth stays exact;")

sha(bytes::Vector{UInt8}) = bytes2hex(SHA.sha256(bytes))
sha_file(path) = open(io -> bytes2hex(SHA.sha256(io)), path)
jsonl(path) = [JSON.parse(l) for l in eachline(path) if !isempty(strip(l))]

# A source file, checked against the hash the corpus recorded for it.
function checked(corpus, rel, expected)
    bytes = read(joinpath(corpus, rel))
    sha(bytes) == expected || error("$rel: SHA-256 differs from the corpus index")
    bytes
end

# A reproducible tar of `files` (archive name => bytes): sorted, fixed times
# and owners. Written with the `tar` command, as the ml project has no Tar.
function write_tar(path, files)
    stage = mktempdir()
    for (name, bytes) in files
        mkpath(dirname(joinpath(stage, name)))
        write(joinpath(stage, name), bytes)
    end
    names = sort(collect(keys(files)))
    list = joinpath(stage, ".list")
    write(list, join(names, "\n") * "\n")
    run(`tar --sort=name --mtime=@0 --owner=0 --group=0 --numeric-owner --format=gnu -C $stage -cf $path -T $list`)
    rm(stage; recursive = true)
end

shard_names(prefix, n, ext) = ["$prefix-$(lpad(k - 1, 5, '0'))-of-$(lpad(n, 5, '0')).$ext" for k in 1:n]
chunks(xs, size) = [xs[i:min(i + size - 1, end)] for i in 1:size:max(length(xs), 1)]

# --- pack -------------------------------------------------------------------

function pack(corpus, filter_dir, out)
    ispath(out) && error("$out exists")
    manifest_bytes = read(joinpath(corpus, "manifest.json"))
    manifest = JSON.parse(String(copy(manifest_bytes)))
    manifest["kind"] == "documents" || error("$corpus is not a documents corpus")
    manifest["source_commit"] === nothing && error("the manifest has no source commit: generate with --source-commit")
    version = "documents-v$(manifest["generator_version"])"
    root = joinpath(out, version)
    mkpath(root)
    members = Dict{String,Dict{String,String}}()  # shard => member => SHA-256
    stats = Dict{String,Any}()
    for part in ("train", "valid", "test")
        index_bytes = read(joinpath(corpus, part, "index.jsonl"))
        sha(index_bytes) == manifest["splits"][part]["index_sha256"] || error("$part index differs from the manifest")
        rows = [JSON.parse(l) for l in split(String(index_bytes), '\n') if !isempty(strip(l))]
        rendered = manifest["splits"][part]["rendered"] == true
        filtered = rendered ? Dict("$(r["id"])/$(r["line"])" => r for r in jsonl(joinpath(filter_dir, "filtered-$part.jsonl"))) : Dict()
        # Documents: one JSON row per document with its InkML and truth.
        docs = map(rows) do r
            inkml = String(checked(corpus, r["inkml"], r["inkml_sha256"]))
            truth = JSON.parse(String(checked(corpus, r["truth"], r["truth_sha256"])))
            Dict("id" => r["id"], "language" => r["language"], "template" => r["template"], "ruling" => r["ruling"],
                 "writer" => r["writer"], "source" => r["source"], "hand" => r["hand"], "seed" => r["seed"],
                 "texts" => r["texts"], "formulas" => r["formulas"], "inkml" => inkml, "truth" => truth)
        end
        parts = chunks(docs, SHARD["documents"])
        mkpath(joinpath(root, "documents"))
        for (name, chunk) in zip(shard_names(part, length(parts), "jsonl"), parts)
            write(joinpath(root, "documents", name), join(JSON.json.(chunk), "\n") * "\n")
        end
        stats[part] = Dict{String,Any}("documents" => length(rows))
        rendered || continue
        # Pages and lines: WebDataset shards (key.png, key.json, key.inkml).
        for unit in ("pages", "lines")
            items = Tuple{String,Dict{String,Vector{UInt8}}}[]
            for r in rows
                meta = Dict("document" => r["id"], "language" => r["language"], "template" => r["template"],
                            "ruling" => r["ruling"], "source" => r["source"], "hand" => r["hand"], "writer" => r["writer"])
                if unit == "pages"
                    files = Dict(".png" => checked(corpus, r["images"]["page"], r["images"]["page_sha256"]),
                                 ".inkml" => checked(corpus, r["inkml"], r["inkml_sha256"]),
                                 ".json" => Vector{UInt8}(JSON.json(merge(meta, Dict("texts" => r["texts"], "formulas" => r["formulas"])))))
                    push!(items, (r["id"], files))
                else
                    for l in r["images"]["lines"]
                        f = filtered["$(r["id"])/$(l["line"])"]
                        f["image_sha256"] == l["image_sha256"] || error("filter of $(r["id"])/$(l["line"]) read another image")
                        info = merge(meta, Dict("line" => l["line"], "text" => l["text"], "reading" => l["reading"],
                                                "role" => l["role"], "kept" => f["kept"], "filter_reason" => f["reason"]))
                        push!(items, ("$(r["id"])-$(lpad(l["line"], 2, '0'))", Dict(
                            ".png" => checked(corpus, l["image"], l["image_sha256"]),
                            ".inkml" => checked(corpus, l["inkml"], l["inkml_sha256"]),
                            ".json" => Vector{UInt8}(JSON.json(info)))))
                    end
                end
            end
            parts = chunks(items, SHARD[unit])
            mkpath(joinpath(root, unit))
            for (name, chunk) in zip(shard_names(part, length(parts), "tar"), parts)
                files = Dict(key * ext => bytes for (key, fs) in chunk for (ext, bytes) in fs)
                write_tar(joinpath(root, unit, name), files)
                members["$version/$unit/$name"] = Dict(k => sha(v) for (k, v) in files)
            end
            stats[part][unit] = length(items)
            if unit == "lines"
                stats[part]["lines_kept"] = count(x -> JSON.parse(String(copy(x[2][".json"])))["kept"], items)
            end
        end
    end
    write(joinpath(root, "manifest.json"), manifest_bytes)
    summaries = Dict()
    for split in ("train", "valid")
        cp(joinpath(filter_dir, "filtered-$split.jsonl"), joinpath(root, "filtered-$split.jsonl"))
        cp(joinpath(filter_dir, "filter-$split.json"), joinpath(root, "filter-$split.json"))
        summaries[split] = JSON.parse(read(joinpath(filter_dir, "filter-$split.json"), String))
    end
    write(joinpath(root, "shards.json"), JSON.json(members))
    mkpath(joinpath(out, "LICENSES"))
    cp(joinpath(REPO_ROOT, "data", "licences", "CC-BY-4.0.txt"), joinpath(out, "LICENSES", "CC-BY-4.0.txt"))
    cp(joinpath(REPO_ROOT, "LICENSE"), joinpath(out, "LICENSES", "MIT.txt"))
    write(joinpath(out, "REUSE.toml"), reuse_toml())
    write(joinpath(out, "README.md"), card(manifest, version, stats, summaries))
    write(joinpath(out, "DATASHEET.md"), datasheet(manifest, version, stats, summaries))
    write_sums(out)
    println("packed $version into $out")
end

function reuse_toml()
    """
    version = 1

    [[annotations]]
    path = "**"
    precedence = "aggregate"
    SPDX-FileCopyrightText = "InkCommons contributors; writer statistics derived from $PLUCOLL_CREDIT"
    SPDX-License-Identifier = "CC-BY-4.0"
    """
end

# Every file but SHA256SUMS, sorted.
function write_sums(out)
    files = sort([relpath(joinpath(d, f), out) for (d, _, fs) in walkdir(out) for f in fs])
    filter!(!=("SHA256SUMS"), files)
    write(joinpath(out, "SHA256SUMS"), join(["$(sha_file(joinpath(out, f)))  $f" for f in files], "\n") * "\n")
end

# --- card and datasheet ---------------------------------------------------------------

size_category(n) = n < 1_000 ? "n<1K" : n < 10_000 ? "1K<n<10K" : n < 100_000 ? "10K<n<100K" : "100K<n<1M"

function card(m, version, stats, summaries)
    lines_total = sum(get(stats[s], "lines", 0) for s in keys(stats))
    config(name, splits, ext) = "- config_name: $name\n  data_files:\n" *
        join(["  - split: $(HUB_SPLIT[s])\n    path: $version/$name/$s-*.$ext" for s in splits], "\n")
    yaml = """
    ---
    license: cc-by-4.0
    language:
    - fr
    - en
    pretty_name: InkCommons synthetic handwritten documents ($version)
    size_categories:
    - $(size_category(lines_total))
    task_categories:
    - image-to-text
    tags:
    - handwriting
    - online-handwriting
    - inkml
    - synthetic
    - document-layout
    - mathematics
    configs:
    $(config("lines", ("train", "valid"), "tar"))
      default: true
    $(config("pages", ("train", "valid"), "tar"))
    $(config("documents", ("train", "valid", "test"), "jsonl"))
    ---
    """
    yaml * "\n" * datasheet(m, version, stats, summaries)
end

pct(x) = string(round(100x; digits = 1), " %")
engine_limit(m) = haskey(ENGINE_LIMITS, m["engine_commit"]) ? "\n  - " * ENGINE_LIMITS[m["engine_commit"]] : ""
group_rate(summaries, g) = haskey(summaries["train"]["groups"], g) ? pct(summaries["train"]["groups"][g]["drop_rate"]) : "—"

function datasheet(m, version, stats, summaries)
    inputs = m["inputs"]
    pop = inputs["population"]
    counts = join(["| $(HUB_SPLIT[s]) | $(stats[s]["documents"]) | $(get(stats[s], "pages", "—")) | $(get(stats[s], "lines", "—")) | $(get(stats[s], "lines_kept", "—")) |"
                   for s in ("train", "valid", "test")], "\n")
    bias = join(["| $(HUB_SPLIT[s]) | $g | $(t["lines"]) | $(pct(t["drop_rate"])) | $(pct(t["teacher_fail_rate"])) | $(pct(t["m29_fail_rate"])) |"
                 for s in ("train", "valid") for (g, t) in sort(collect(summaries[s]["groups"]); by = first)
                 if g == "all" || startswith(g, "style=") && !occursin('|', g) || startswith(g, "language=") || startswith(g, "content=")], "\n")
    """
    # InkCommons synthetic handwritten documents ($version)

    **Synthetic, not real handwriting.** Every stroke was drawn by a program.
    No person wrote these documents and no capture of real ink is included.

    ## Purpose

    Training and validation data for online and offline handwriting
    recognition and page analysis of school-style documents in French and
    English: text lines, formulas, braced systems, tables, diagrams, margin
    notes, underlines and crossings-out, with exact truth for every stroke.
    The test split is a frozen synthetic benchmark of the InkCommons project:
    do not train on it.

    ## Composition

    | Split | Documents | Page images | Line images | Lines kept by the filter |
    | --- | ---: | ---: | ---: | ---: |
    $counts

    - **`documents`**: one JSON row per document, with the whole InkML and the
      truth (regions, lines, words, roles, formulas in LaTeX, drawings and
      their targets, delayed marks and their host, a class and kind for every
      stroke). Truth format: `DocumentTruth` version $(m["truth_version"]).
    - **`pages`**: WebDataset shards with `<id>.png` (grey page image with
      the ruling), `<id>.inkml` and `<id>.json`.
    - **`lines`**: WebDataset shards with `<id>-<line>.png`,
      `<id>-<line>.inkml` (the line's strokes, including its crossings-out
      and underlines) and `<id>-<line>.json`: text, reading without
      crossed-out words, role, writer fields, and the filter decision
      (`kept`, `filter_reason`).
    - **Test split: frozen benchmark, do not train on it.** Documents only,
      no images. Index SHA-256
      `$(m["splits"]["test"]["index_sha256"])`. InkCommons training excludes it
      by this hash and by the held-out text filters, and reads it once per
      milestone.

    The splits share no writer, population group, template, seed or text
    line. $(m["split_rule"])

    ## How it was made

    - **Generator:** `$(m["generator"])` version $(m["generator_version"]),
      InkCommons recognition commit `$(m["source_commit"])`
      (https://github.com/InkCommons/inkcommons-recognition).
    - **Ink engine:** InkCommons Cursive (MIT), commit `$(m["engine_commit"])`.
    - **Seed:** $(m["seed"]). Counts: $(m["counts"]["train"]) train,
      $(m["counts"]["valid"]) validation and $(m["counts"]["test"]) test documents.
    - **Text lines:** the `inkcommons-fr` and `inkcommons-en` sources of
      `data/texts.toml` (MIT compilation of public-domain books), SHA-256
      `$(inputs["texts_sha256"])`.
    - **Formulas:** the `$(inputs["grammar"])` grammar, with linear systems
      drawn by the generator. Maths configuration SHA-256
      `$(inputs["math_config_sha256"])`.
    - **Writers:** engine school hands, and population writers drawn from
      `$(pop === nothing ? "none" : pop["file"])`
      (SHA-256 `$(pop === nothing ? "—" : pop["sha256"])`,
      $(pop === nothing ? 0 : pop["writers"]) writers in
      $(pop === nothing ? 0 : pop["groups"]) groups). That file holds only
      statistics pooled over groups of at least five training writers of
      PluColl. No writer's own values are kept.
    - **Realism:** slope, slant drift, pressure, sampling rate
      ($(join(inputs["sampling_rates_hz"], ", ")) Hz) and line layout,
      recorded in each truth.
    - **Reproducing it:** check out the generator commit and run
      `inksynth documents` with the seed, counts and inputs of
      `$version/manifest.json`. The same inputs give byte-identical files.

    ## Held-out filters

    No text or formula of the InkCommons held-out evaluation prompts is in
    this corpus:

    - **Training lines:** held-out prompt texts are
      $(inputs["held_out_texts"]).
    - **Formulas and systems:** they are drawn again when they match a
      held-out formula ($(inputs["held_out_formulas"])).

    ## Teacher filter

    Two readers checked each train and validation line:

    - the InkCommons M2.9 recogniser read every line from its ink:
      $(summaries["train"]["m29"]);
    - a vision-language teacher read the line image:
      $(summaries["train"]["teacher"]).
      Train: $(summaries["train"]["teacher_reads"]). Validation:
      $(summaries["valid"]["teacher_reads"]). A line M2.9 reads is kept
      whatever the teacher says, so the decisions are those of a full read
      (ADR 0051, Amendment 1).

    Rule: $(summaries["train"]["rule"]). Dropped lines stay in the `lines`
    config with `kept = false`. The filter never read the test split.

    Known biases, as drop rates and reader failure rates by group. Drop
    and M2.9 rates are exact. Teacher rates are exact where every line was
    read, and otherwise estimated from the audit sample
    ($(summaries["train"]["teacher_fail_rate"])):

    | Split | Group | Lines | Dropped | Teacher fails | M2.9 fails |
    | --- | --- | ---: | ---: | ---: | ---: |
    $bias

    The full tables are in `$version/filter-train.json` and
    `$version/filter-valid.json`, and each decision is in
    `$version/filtered-<split>.jsonl`.

    ## Intended use and limits

    - **Intended use:** training and validating recognisers and page
      analysers. Select and test models on real handwriting as well.
      Scores on synthetic ink say nothing about real pages.
    - **Limits:**
      - paragraphs are independent register lines, not running prose;
      - systems are random linear systems;
      - population writers come from English writers but also write French;
      - engine hands follow school models;$(engine_limit(m))
      - some ornate capitals are ambiguous: P drawn close to R, F close
        to E, I close to J. Most dropped lines are such short words;
      - both readers tend to transcribe crossed-out words, so lines with a
        crossing-out are dropped more often
        ($(group_rate(summaries, "content=with-crossing-out")) against
        $(group_rate(summaries, "all")) of train lines).
    - **Not for:** identifying or imitating a person. No real writer is
      represented.

    ## Licence and attribution

    - **Data:** CC BY 4.0 (`LICENSES/CC-BY-4.0.txt`, `REUSE.toml`). The
      generator code and the engine are MIT (`LICENSES/MIT.txt`).
    - **Attribution:** the population writers are derived from
      $PLUCOLL_CREDIT. The change: only group-pooled statistics of its
      training writers were used, to draw new synthetic writers.
    - **Text sources:** public-domain books, through the MIT InkCommons
      text sources.

    ## Integrity

    - `SHA256SUMS` lists every file.
    - `$version/shards.json` lists the SHA-256 of every member of every
      shard.
    - `$version/manifest.json` is the generator's manifest, with the
      SHA-256 of each split index and of every input.
    """
end

# --- verify and upload ----------------------------------------------------------------

function verify(out)
    n = 0
    for l in eachline(joinpath(out, "SHA256SUMS"))
        h, f = split(l, "  "; limit = 2)
        sha_file(joinpath(out, f)) == h || error("$f: SHA-256 differs from SHA256SUMS")
        n += 1
    end
    listed = Set(split(l, "  "; limit = 2)[2] for l in eachline(joinpath(out, "SHA256SUMS")))
    present = Set(relpath(joinpath(d, f), out) for (d, _, fs) in walkdir(out) for f in fs)
    extra = setdiff(present, listed, Set(["SHA256SUMS"]))
    isempty(extra) || error("files not in SHA256SUMS: $(join(sort(collect(extra)), ", "))")
    m = 0
    for v in filter(d -> startswith(d, "documents-v"), readdir(out))
        for (shard, expected) in JSON.parse(read(joinpath(out, v, "shards.json"), String))
            names = readlines(`tar -tf $(joinpath(out, shard))`)
            Set(names) == Set(keys(expected)) || error("$shard: members differ from shards.json")
            # One extraction per shard, then a hash per member.
            tmp = mktempdir()
            run(`tar -xf $(joinpath(out, shard)) -C $tmp`)
            for name in names
                sha_file(joinpath(tmp, name)) == expected[name] || error("$shard/$name: SHA-256 differs")
                m += 1
            end
            rm(tmp; recursive = true)
        end
    end
    println("verified $n files and $m shard members in $out")
end

function upload(out, repo, go = "")
    go == "--maintainer-go" || error("upload needs --maintainer-go: the maintainer approves the datasheet, repository name, layout and licence first")
    verify(out)
    # A public dataset repository; large folders are split into several
    # commits, and an interrupted upload resumes when run again.
    version = only(filter(d -> startswith(d, "documents-v"), readdir(out)))
    run(`hf upload $repo $out . --repo-type dataset --no-private --commit-message "Upload $version, verified against its manifest"`)
end

if abspath(PROGRAM_FILE) == @__FILE__
    cmd, args = ARGS[1], ARGS[2:end]
    cmd == "pack" ? pack(args...) :
    cmd == "verify" ? verify(args...) :
    cmd == "upload" ? upload(args...) :
    error("unknown subcommand $cmd")
end
