# Teacher filter of #388 phase 2 (ADR 0051): read the rendered lines of a
# synthetic documents corpus (`inksynth documents --render train,valid`) with
# the M2.9 read-back and the teacher, and drop a line only when both fail
# against its truth. Synthetic ink only. The test split is refused.
#   julia --project=ml ml/scripts/teacher_filter.jl read-m29 INKREC MODEL.safetensors CORPUS SPLIT OUT.jsonl
#   julia --project=ml ml/scripts/teacher_filter.jl plan CORPUS SPLIT m29.jsonl [AUDIT_FRACTION AUDIT_SEED]
#   julia --project=ml ml/scripts/teacher_filter.jl teacher URL CORPUS SPLIT OUT.jsonl [m29.jsonl AUDIT_FRACTION AUDIT_SEED]
#   julia --project=ml ml/scripts/teacher_filter.jl filter CORPUS SPLIT m29.jsonl teacher.jsonl OUT_DIR [AUDIT_FRACTION AUDIT_SEED]
# With an audit fraction below 1, the teacher reads only the lines M2.9 fails
# and a seeded audit sample of the others: the decisions are the same as with
# every line read (ADR 0051, Amendment 1).
# Readers resume an interrupted OUT file.
include("teacher_pilot.jl")  # JSON, lev, norm, fold, PROMPT
import SHA

# A line fails when its folded CER against the truth is above this.
const FAIL_CER = 0.2

# --- corpus -----------------------------------------------------------------

# Index rows of a rendered train or valid split. Never the test split.
function split_rows(corpus, split)
    split in ("train", "valid") || error("the teacher filter reads train or valid only, not $split")
    manifest = JSON.parse(read(joinpath(corpus, "manifest.json"), String))
    manifest["kind"] == "documents" || error("$corpus is not a documents corpus")
    manifest["splits"][split]["rendered"] == true || error("split $split of $corpus has no images")
    rows = [JSON.parse(l) for l in eachline(joinpath(corpus, split, "index.jsonl")) if !isempty(strip(l))]
    for r in rows, l in r["images"]["lines"]
        startswith(l["image"], "$split/") || error("line image outside split $split: $(l["image"])")
    end
    rows
end

# Every line of a split with its document fields.
function split_lines(corpus, split)
    [(doc = r, line = l, key = "$(r["id"])/$(l["line"])") for r in split_rows(corpus, split)
     for l in r["images"]["lines"]]
end

# --- readers ------------------------------------------------------------------

# Top-1 of `inkrec recognize` (no language model) on the line's own InkML.
function read_m29(inkrec, model, corpus, part, out)
    done = Set(r["key"] for r in jsonl(out))
    open(out, "a") do w
        for x in split_lines(corpus, part)
            x.key in done && continue
            t = time()
            lines = readlines(`$inkrec recognize $model $(joinpath(corpus, x.line["inkml"])) $(x.doc["language"])`)
            best = first(filter(l -> !startswith(l, "order"), lines))
            println(w, JSON.json(Dict("key" => x.key, "text" => split(best, '\t'; limit = 2)[2],
                                      "seconds" => round(time() - t; digits = 2))))
            flush(w)
        end
    end
end

# Token budget of a line: generous for its truth length (a token holds one
# or more characters), small enough to stop a loop early.
max_tokens(truth) = 16 + 2 * length(truth)

# A reading that loops: it hit its token budget, is much longer than the
# truth, or repeats a 2–12 character unit 4 times or more where the truth
# does not.
const REPEAT = r"(.{2,12}?)\1{3,}"s
function runaway(text, truth; finish = "stop")
    finish == "length" && return true
    length(text) > 2 * length(truth) + 10 && return true
    occursin(REPEAT, text) && !occursin(REPEAT, truth)
end

# --- which lines the teacher reads --------------------------------------------------

# The teacher changes a decision only where M2.9 fails: a line M2.9 reads is
# kept whatever the teacher says. So the teacher reads (a) every line M2.9
# fails and (b) a seeded audit sample of the others, which estimates the
# teacher's own failure rates and feeds the visual audit. The sample depends
# only on the seed and the line key, so it is stable when a split grows.
# A fraction of 1 reads every line.
function audited(key, fraction, seed)
    fraction >= 1 && return true
    h = SHA.sha256("teacher-audit/$seed/$key")
    u = foldl((a, b) -> (a << 8) | b, UInt64.(h[1:8]))
    u / 2.0^64 < fraction
end

m29_fails(m29_reading, line) = folded_cer(m29_reading, line) > FAIL_CER

function needs_teacher(x, m29, fraction, seed)
    m29_fails(m29[x.key]["text"], x.line) || audited(x.key, fraction, seed)
end

parse_fraction(s) = (f = parse(Float64, s); 0 < f <= 1 || error("audit fraction must be in (0, 1]"); f)

# The teacher reads each line image only: no truth, no ink. The truth length
# sets the token budget alone. With M29.jsonl, an audit fraction and a seed,
# it reads only the lines `needs_teacher` selects.
function teacher(url, corpus, part, out, m29_file = nothing, fraction = "1", seed = "0")
    fraction = parse_fraction(fraction)
    m29 = m29_file === nothing ? nothing : Dict(r["key"] => r for r in jsonl(m29_file))
    fraction < 1 && m29 === nothing && error("an audit fraction below 1 needs the M2.9 readings")
    done = Set(r["key"] for r in jsonl(out))
    body = tempname()
    open(out, "a") do w
        for x in split_lines(corpus, part)
            x.key in done && continue
            m29 === nothing || needs_teacher(x, m29, fraction, seed) || continue
            png = read(`base64 -w0 $(joinpath(corpus, x.line["image"]))`, String)
            write(body, JSON.json(Dict(
                "messages" => [Dict("role" => "user", "content" => [
                    Dict("type" => "image_url", "image_url" => Dict("url" => "data:image/png;base64,$png")),
                    Dict("type" => "text", "text" => PROMPT)])],
                "temperature" => 0, "max_tokens" => max_tokens(x.line["text"]))))
            t = time()
            reply = JSON.parse(read(`curl -sS --fail --max-time 600 -H "Content-Type: application/json" --data-binary @$body $url/v1/chat/completions`, String))
            choice = reply["choices"][1]
            println(w, JSON.json(Dict("key" => x.key, "text" => strip(choice["message"]["content"]),
                                      "finish" => get(choice, "finish_reason", nothing),
                                      "seconds" => round(time() - t; digits = 2),
                                      "usage" => get(reply, "usage", nothing))))
            flush(w)
        end
    end
    rm(body; force = true)
end

# Number of lines the teacher will read, and the M2.9 failures among them.
function plan(corpus, part, m29_file, fraction = "1", seed = "0")
    fraction = parse_fraction(fraction)
    m29 = Dict(r["key"] => r for r in jsonl(m29_file))
    xs = split_lines(corpus, part)
    fails = count(x -> m29_fails(m29[x.key]["text"], x.line), xs)
    reads = count(x -> needs_teacher(x, m29, fraction, seed), xs)
    println("$part: $(length(xs)) lines, M2.9 fails $fails, teacher reads $reads")
end

# --- filter -----------------------------------------------------------------------

# Folding of the filter: the pilot's `fold`, with the ligatures spelled out
# first, so that "Coeur" reads "Cœur" (stripping marks keeps œ and æ).
fold_text(s) = fold(replace(String(s), 'œ' => "oe", 'Œ' => "OE", 'æ' => "ae", 'Æ' => "AE"))

# Folded CER of a reading against the line: the better of its text and its
# reading without crossed-out words (a reader may or may not skip them).
function folded_cer(hyp, line)
    h = collect(fold_text(hyp))
    minimum(t -> lev(collect(fold_text(t)), h) / max(length(fold_text(t)), 1), (line["text"], line["reading"]))
end

# The ADR 0051 rule for one line. `teacher` is `nothing` when the teacher was
# not asked: then M2.9 read the line and it is kept.
function decide(line, m29, teacher)
    m_cer = folded_cer(m29["text"], line)
    m_ok = m_cer <= FAIL_CER
    if teacher === nothing
        m_ok || error("a line M2.9 fails needs a teacher reading")
        return (kept = true, teacher_ok = nothing, m29_ok = true, reason = "m29-read", teacher_cer = nothing,
                m29_cer = m_cer, runaway = false)
    end
    finish = something(get(teacher, "finish", nothing), "stop")
    loop = runaway(teacher["text"], line["text"]; finish = finish)
    t_cer = folded_cer(teacher["text"], line)
    t_ok = !loop && t_cer <= FAIL_CER
    reason = t_ok && m_ok ? "both-read" : t_ok ? "teacher-read" : m_ok ? "m29-read" :
             loop ? "both-fail-teacher-runaway" : "both-fail"
    (kept = t_ok || m_ok, teacher_ok = t_ok, m29_ok = m_ok, reason = reason, teacher_cer = t_cer, m29_cer = m_cer,
     runaway = loop)
end

# Groups of a line for the bias tables.
function groups(x)
    d, l = x.doc, x.line
    crossed = l["reading"] != l["text"]
    ["all", "style=$(d["source"])", "style=$(d["source"])|hand=$(d["hand"])", "language=$(d["language"])",
     "content=$(l["role"])", "content=$(crossed ? "with-crossing-out" : "no-crossing-out")",
     "template=$(d["template"])", "ruling=$(d["ruling"])"]
end

# Drop and M2.9 failure rates are exact. The teacher's failure rate is exact
# on the lines M2.9 fails and estimated on the others from the audit sample
# (failures there count 1 / fraction). A group whose teacher flag rate is
# more than twice the overall rate goes to the visual audit (ADR 0051).
function filter_split(corpus, split, m29_file, teacher_file, outdir, fraction = "1", seed = "0")
    fraction = parse_fraction(fraction)
    m29 = Dict(r["key"] => r for r in jsonl(m29_file))
    teacher_reads = Dict(r["key"] => r for r in jsonl(teacher_file))
    lines = split_lines(corpus, split)
    for x in lines
        haskey(m29, x.key) || error("line $(x.key) has no M2.9 reading")
        needs_teacher(x, m29, fraction, seed) && !haskey(teacher_reads, x.key) &&
            error("line $(x.key) needs a teacher reading")
    end
    mkpath(outdir)
    stats = Dict{String,Dict{String,Float64}}()
    dropped = String[]  # line ids: the basename of each line's InkML
    open(joinpath(outdir, "filtered-$split.jsonl"), "w") do w
        open(joinpath(outdir, "audit-$split.jsonl"), "w") do audit
            for x in lines
                m = m29[x.key]
                asked = needs_teacher(x, m29, fraction, seed)
                t = asked ? teacher_reads[x.key] : nothing
                d = decide(x.line, m, t)
                sampled = asked && d.m29_ok  # in the audit sample, not read because M2.9 failed
                row = Dict("id" => x.doc["id"], "line" => x.line["line"], "image" => x.line["image"],
                           "image_sha256" => x.line["image_sha256"], "kept" => d.kept, "reason" => d.reason,
                           "teacher_asked" => asked, "audit_sample" => sampled,
                           "m29_cer" => round(d.m29_cer; digits = 4), "m29" => m["text"])
                if asked
                    row["teacher_cer"] = round(d.teacher_cer; digits = 4)
                    row["teacher_runaway"] = d.runaway
                    row["teacher"] = t["text"]
                end
                println(w, JSON.json(row))
                d.kept || push!(dropped, splitext(basename(x.line["inkml"]))[1])
                # A line only the teacher fails goes to the visual audit.
                sampled && !d.teacher_ok && println(audit, JSON.json(row))
                for g in groups(x)
                    s = get!(stats, g, Dict{String,Float64}())
                    weight = !asked ? 0.0 : d.m29_ok ? 1 / fraction : 1.0
                    for (k, v) in ("lines" => 1, "dropped" => !d.kept, "m29_fail" => !d.m29_ok,
                                   "teacher_reads" => asked, "audit" => sampled,
                                   "teacher_fail_est" => asked && !d.teacher_ok ? weight : 0.0,
                                   "runaway" => d.runaway,
                                   "teacher_seconds" => asked ? something(get(t, "seconds", nothing), 0.0) : 0.0,
                                   "m29_seconds" => something(get(m, "seconds", nothing), 0.0))
                        s[k] = get(s, k, 0.0) + v
                    end
                end
            end
        end
    end
    table = Dict(g => Dict("lines" => Int(s["lines"]), "dropped" => Int(s["dropped"]),
                           "drop_rate" => s["dropped"] / s["lines"],
                           "teacher_fail_rate" => s["teacher_fail_est"] / s["lines"],
                           "m29_fail_rate" => s["m29_fail"] / s["lines"],
                           "teacher_reads" => Int(s["teacher_reads"]), "audit_lines" => Int(s["audit"]),
                           "teacher_runaways" => Int(s["runaway"]),
                           "teacher_seconds" => s["teacher_seconds"], "m29_seconds" => s["m29_seconds"])
                 for (g, s) in stats)
    overall = table["all"]["teacher_fail_rate"]
    flagged = sort([g for (g, s) in table if g != "all" && s["teacher_fail_rate"] > 2 * overall])
    manifest = JSON.parse(read(joinpath(corpus, "manifest.json"), String))
    summary = Dict("corpus_index_sha256" => manifest["splits"][split]["index_sha256"], "split" => split,
                   "rule" => "drop a line only when both readers fail: folded CER (ligatures spelled out) above $FAIL_CER against the line text or its reading without crossed-out words; a teacher runaway is a failure",
                   "teacher" => "Qwen3-VL-4B-Instruct Q4_K_M (ADR 0051), temperature 0, max_tokens 16 + 2 × truth length",
                   "m29" => "M2.9 preview, inkrec recognize top-1, no language model",
                   "teacher_reads" => fraction >= 1 ? "every line" :
                       "every line M2.9 fails, and a seeded audit sample of the others (fraction $fraction, seed $seed, SHA-256 of \"teacher-audit/<seed>/<document>/<line>\")",
                   "audit_fraction" => fraction, "audit_seed" => seed,
                   "teacher_fail_rate" => fraction >= 1 ? "exact" : "exact on lines M2.9 fails, estimated from the audit sample on the others",
                   "visual_audit_groups" => flagged, "groups" => table)
    write(joinpath(outdir, "filter-$split.json"), JSON.json(summary))
    write(joinpath(outdir, "dropped-$split.txt"), join(dropped, "\n") * (isempty(dropped) ? "" : "\n"))
    f3(x) = string(round(x; digits = 3))
    println("| Group | Lines | Dropped | Drop rate | Teacher fails | M2.9 fails | Teacher reads | Audit lines | Runaways |")
    println("| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |")
    for g in sort(collect(keys(table)))
        s = table[g]
        println("| $g | $(s["lines"]) | $(s["dropped"]) | $(f3(s["drop_rate"])) | $(f3(s["teacher_fail_rate"])) | $(f3(s["m29_fail_rate"])) | $(s["teacher_reads"]) | $(s["audit_lines"]) | $(s["teacher_runaways"]) |")
    end
    isempty(flagged) || println("\nVisual audit groups: ", join(flagged, ", "))
end

if abspath(PROGRAM_FILE) == @__FILE__
    cmd, args = ARGS[1], ARGS[2:end]
    cmd == "read-m29" ? read_m29(args...) :
    cmd == "teacher" ? teacher(args...) :
    cmd == "plan" ? plan(args...) :
    cmd == "filter" ? filter_split(args...) :
    error("unknown subcommand $cmd")
end
