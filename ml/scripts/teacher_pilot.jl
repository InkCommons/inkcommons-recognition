# Teacher pilot (eval/reports/teacher-pilot.md, proposed ADR 0051): synthetic
# ink only. Subcommands:
#   julia --project=ml ml/scripts/teacher_pilot.jl layout OUT.json
#   julia --project=ml ml/scripts/teacher_pilot.jl read-m29 INKREC MODEL.safetensors DATA OUT.jsonl
#   julia --project=ml ml/scripts/teacher_pilot.jl teacher URL DATA OUT.jsonl
#   julia --project=ml ml/scripts/teacher_pilot.jl score DATA m29.jsonl teacher.jsonl OUT.json
# DATA holds `inksynth images` corpora: DATA/<set>/<split>/<language>/index.jsonl.
import JSON
# Only JSON and Base: the ml project lists no Base64 or Unicode dependency.
const normalize = Base.Unicode.normalize

# --- layout -----------------------------------------------------------------

# A hand-made synthetic page-layout population. No writer was measured: every
# value is a documented guess in x-heights, wide enough to vary pages.
# Format as in crates/synth/tests/images.rs.
function summary(between_mean, between_sd; within_sd = 0.0, n_of = "line_pairs")
    Dict("kind" => "continuous", "unit" => "x_height", "n" => 40, "n_of" => n_of,
         "status" => "ok", "within" => Dict("mean" => between_mean, "sd" => within_sd),
         "between" => Dict("mean" => between_mean, "sd" => between_sd))
end

function layout(out)
    profile = Dict(
        "format" => "inkcommons-style-profile", "version" => 1, "scope" => "population",
        "layout" => Dict(
            "line" => Dict(
                "spacing" => summary(3.4, 0.5; within_sd = 0.25),
                "margin_drift" => summary(0.1, 0.35),
                "left_margin" => summary(0.0, 0.0; within_sd = 0.4, n_of = "lines"),
                "baseline_bow" => summary(0.0, 0.15; n_of = "lines"),
                "word_offset_sd" => summary(0.08, 0.04; n_of = "lines")),
            "size_drift" => Dict(
                "along_line" => summary(0.0, 0.008; n_of = "lines"),
                "down_page" => summary(0.0, 0.05; n_of = "pages"))),
        "privacy" => Dict("classification" => "aggregate", "publishable" => true),
        "note" => "teacher pilot: hand-made synthetic layout, no writer measured")
    write(out, JSON.json(profile))
end

# --- corpora ------------------------------------------------------------------

indexes(data) = sort([joinpath(data, s, sp, l, "index.jsonl")
                      for s in readdir(data) if isdir(joinpath(data, s))
                      for sp in readdir(joinpath(data, s)) if isdir(joinpath(data, s, sp))
                      for l in readdir(joinpath(data, s, sp))
                      if isfile(joinpath(data, s, sp, l, "index.jsonl"))])
corpus_of(index) = dirname(dirname(dirname(index)))
rows(index) = [JSON.parse(l) for l in eachline(index) if !isempty(strip(l))]
jsonl(path) = isfile(path) ? [JSON.parse(l) for l in eachline(path) if !isempty(strip(l))] : []

# --- M2.9 read-back -------------------------------------------------------------

# Top-1 of `inkrec recognize` (no language model) on each line's source InkML.
# Pages are read line by line with the true segmentation: an upper bound on
# what M2.9 does on a page.
function read_m29(inkrec, model, data, out)
    open(out, "w") do w
        for index in indexes(data)
            corpus, language = corpus_of(index), basename(dirname(index))
            for row in rows(index)
                reads = map(row["lines"]) do line
                    lines = readlines(`$inkrec recognize $model $(joinpath(corpus, line["inkml"])) $language`)
                    best = first(filter(l -> !startswith(l, "order"), lines))
                    split(best, '\t'; limit = 2)[2]
                end
                println(w, JSON.json(Dict("set" => basename(corpus), "path" => row["path"],
                                          "text" => join(reads, "\n"))))
            end
        end
    end
end

# --- teacher ----------------------------------------------------------------------

const PROMPT = "Transcribe the handwritten text in this image exactly, character by character, " *
               "keeping accents, capitals and punctuation. The text is French or English. " *
               "Write one output line per handwritten line. Output only the transcription."

# Ask a teacher served by llama-server (OpenAI-compatible API) to read every
# rendered image. Images only: no truth, no ink, no mask. Resumes OUT.
function teacher(url, data, out)
    done = Set((r["set"], r["path"]) for r in jsonl(out))
    body = tempname()
    open(out, "a") do w
        for index in indexes(data)
            corpus = corpus_of(index)
            for row in rows(index)
                (basename(corpus), row["path"]) in done && continue
                png = read(`base64 -w0 $(joinpath(corpus, row["path"]))`, String)
                write(body, JSON.json(Dict(
                    "messages" => [Dict("role" => "user", "content" => [
                        Dict("type" => "image_url", "image_url" => Dict("url" => "data:image/png;base64,$png")),
                        Dict("type" => "text", "text" => PROMPT)])],
                    "temperature" => 0, "max_tokens" => 400)))
                t = time()
                reply = JSON.parse(read(`curl -sS --fail --max-time 1800 -H "Content-Type: application/json" --data-binary @$body $url/v1/chat/completions`, String))
                text = strip(reply["choices"][1]["message"]["content"])
                println(w, JSON.json(Dict("set" => basename(corpus), "path" => row["path"], "text" => text,
                                          "seconds" => round(time() - t; digits = 1),
                                          "usage" => get(reply, "usage", nothing))))
                flush(w)
            end
        end
    end
    rm(body; force = true)
end

# --- score --------------------------------------------------------------------------

# Edit distance over two vectors (characters or words).
function lev(a, b)
    prev = collect(0:length(b))
    for (i, x) in enumerate(a)
        cur = [i; zeros(Int, length(b))]
        for (j, y) in enumerate(b)
            cur[j+1] = min(prev[j+1] + 1, cur[j] + 1, prev[j] + (x != y))
        end
        prev = cur
    end
    prev[end]
end

# NFC, typographic apostrophe, spaces squeezed, empty lines dropped.
function norm(s)
    s = replace(normalize(String(s), :NFC), '\u2019' => '\'')
    join([join(split(l), " ") for l in split(strip(s), '\n') if !isempty(strip(l))], "\n")
end

# Lowercase, no accents or punctuation, spaces squeezed.
function fold(s)
    s = normalize(lowercase(norm(s)); stripmark = true)
    s = map(c -> (isletter(c) || isnumeric(c) || c == '_') ? c : ' ', s)
    join(split(s), " ")
end

function errors(truth, hyp)
    t, h = norm(truth), norm(hyp)
    ft, fh = fold(t), fold(h)
    Dict("c" => lev(collect(t), collect(h)), "n" => length(t),
         "w" => lev(split(t), split(h)), "nw" => length(split(t)),
         "f" => lev(collect(ft), collect(fh)), "nf" => length(ft))
end

# CER and WER are edit distances over the pooled truth length of a group.
# "Folded" shows how much of an error is only case, punctuation or accents.
# "Capped" limits each image's character errors to its truth length, so that
# one runaway reading (a repetition loop) cannot dominate a group. Agreement
# is the share of images where both readings are identical, and the CER of
# the truth on those images. A flag is a teacher CER above 0.2.
function score(data, m29, teacher_file, out)
    truth = Dict()
    for index in indexes(data), row in rows(index)
        style = startswith(row["writer"], "population") ? "population" : "engine"
        truth[(basename(corpus_of(index)), row["path"])] = Dict(
            "text" => row["text"], "hand" => row["hand"], "language" => basename(dirname(index)),
            "style" => style, "unit" => row["unit"])
    end
    reads = Dict(name => Dict((r["set"], r["path"]) => r for r in jsonl(f))
                 for (name, f) in (("m2.9", m29), ("teacher", teacher_file)))
    keys_ = sort([k for k in keys(truth) if all(haskey(r, k) for r in values(reads))])
    count(G, n, f) = get(get(G, n, Dict()), f, 0)
    add!(G, n, f, v) = (g = get!(G, n, Dict{String,Int}()); g[f] = get(g, f, 0) + v)
    groups = Dict{String,Dict{String,Dict{String,Int}}}()
    out_rows = []
    for k in keys_
        t = truth[k]
        e = Dict(n => errors(t["text"], reads[n][k]["text"]) for n in keys(reads))
        agree = norm(reads["m2.9"][k]["text"]) == norm(reads["teacher"][k]["text"])
        push!(out_rows, Dict("set" => k[1], "path" => k[2], "agree" => agree,
                             "m2.9_cer" => e["m2.9"]["c"] / max(e["m2.9"]["n"], 1),
                             "teacher_cer" => e["teacher"]["c"] / max(e["teacher"]["n"], 1),
                             "teacher_seconds" => get(reads["teacher"][k], "seconds", nothing)))
        labels = ["all", "set=$(k[1])", "set=$(k[1])|hand=$(t["hand"])", "language=$(t["language"])",
                  "unit=$(t["unit"])|style=$(t["style"])"]
        for g in labels
            G = get!(groups, g, Dict{String,Dict{String,Int}}())
            add!(G, "_", "images", 1)
            add!(G, "_", "agree", agree)
            for n in keys(e)
                for (f, v) in e[n]
                    add!(G, n, f, v)
                end
                add!(G, n, "exact", e[n]["c"] == 0)
                add!(G, n, "cap", min(e[n]["c"], e[n]["n"]))
                add!(G, n, "runaway", length(norm(reads[n][k]["text"])) > 2 * length(norm(t["text"])))
            end
            if agree
                add!(G, "_", "agree_c", e["teacher"]["c"])
                add!(G, "_", "agree_n", e["teacher"]["n"])
            else
                add!(G, "_", "dis", 1)
                add!(G, "_", "dis_teacher_right", e["teacher"]["c"] == 0)
                add!(G, "_", "dis_m29_right", e["m2.9"]["c"] == 0)
            end
            add!(G, "_", "teacher_flag", e["teacher"]["c"] / max(e["teacher"]["n"], 1) > 0.2)
            add!(G, "_", "m29_flag", e["m2.9"]["c"] / max(e["m2.9"]["n"], 1) > 0.2)
        end
    end
    summaries = Dict()
    for (g, G) in groups
        n = count(G, "_", "images")
        s = Dict{String,Any}("images" => n, "agree" => count(G, "_", "agree") / n,
                 "cer_when_agree" => count(G, "_", "agree_n") > 0 ? count(G, "_", "agree_c") / count(G, "_", "agree_n") : nothing,
                 "teacher_flag_rate" => count(G, "_", "teacher_flag") / n,
                 "m29_flag_rate" => count(G, "_", "m29_flag") / n,
                 "disagree" => count(G, "_", "dis"),
                 "disagree_teacher_exact" => count(G, "_", "dis_teacher_right"),
                 "disagree_m29_exact" => count(G, "_", "dis_m29_right"))
        for r in keys(reads)
            s[r] = Dict("cer" => count(G, r, "c") / count(G, r, "n"), "wer" => count(G, r, "w") / count(G, r, "nw"),
                        "cer_folded" => count(G, r, "f") / count(G, r, "nf"),
                        "cer_capped" => count(G, r, "cap") / count(G, r, "n"),
                        "runaway" => count(G, r, "runaway"), "exact" => count(G, r, "exact") / n)
        end
        summaries[g] = s
    end
    write(out, JSON.json(Dict("summary" => summaries, "rows" => out_rows)))
    f3(x) = rpad(string(round(x; digits = 3)), 6)
    println(rpad("group", 52), " images | m2.9 cer cap wer fold | teacher cer cap wer fold runaway flag | agree cer|agree disagree T/M")
    for g in sort(collect(keys(summaries)))
        s = summaries[g]; a, b = s["m2.9"], s["teacher"]
        ca = s["cer_when_agree"] === nothing ? "-" : f3(s["cer_when_agree"])
        println(rpad(g, 52), " ", lpad(s["images"], 4), " | ", f3(a["cer"]), f3(a["cer_capped"]), f3(a["wer"]), f3(a["cer_folded"]),
                "| ", f3(b["cer"]), f3(b["cer_capped"]), f3(b["wer"]), f3(b["cer_folded"]), lpad(b["runaway"], 3), " ",
                f3(s["teacher_flag_rate"]), "| ", f3(s["agree"]), ca, " ", s["disagree_teacher_exact"], "/", s["disagree_m29_exact"])
    end
end

if abspath(PROGRAM_FILE) == @__FILE__
    cmd, args = ARGS[1], ARGS[2:end]
    cmd == "layout" ? layout(args...) :
    cmd == "read-m29" ? read_m29(args...) :
    cmd == "teacher" ? teacher(args...) :
    cmd == "score" ? score(args...) :
    error("unknown subcommand $cmd")
end
