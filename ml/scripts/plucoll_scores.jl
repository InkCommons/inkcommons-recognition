# Aggregate only. Use inkrec's per-sample counts for both scoring variants.
import JSON, SHA
using Printf

# NLUK references are lowercase ASCII. Quote mapping cannot change equality
# with these letters. Check the edit total against the strict Rust score.
function edits(reference, hypothesis)
    r, h = collect(reference), collect(join(split(hypothesis), " "))
    m, n = length(r), length(h)
    d = zeros(Int, m + 1, n + 1)
    d[:, 1] = 0:m
    d[1, :] = 0:n
    for j in 1:n, i in 1:m
        d[i+1, j+1] = min(d[i, j] + (r[i] != h[j]), 1 + min(d[i+1, j], d[i, j+1]))
    end
    # Prefer a diagonal step on ties, then deletion, then insertion.
    sub = del = ins = 0
    while m + n > 0
        cost = d[m+1, n+1]
        if m > 0 && n > 0 && cost == d[m, n] + (r[m] != h[n])
            sub += r[m] != h[n]
            m -= 1
            n -= 1
        elseif m > 0 && cost == d[m, n+1] + 1
            del += 1
            m -= 1
        else
            ins += 1
            n -= 1
        end
    end
    return [sub, del, ins]
end

function summarize(inkrec, corpus, folder, lang, labels)
    dir = joinpath(folder, lang)
    index = joinpath(corpus, "test", lang, "index.jsonl")
    batch = JSON.parsefile(joinpath(folder, "run.json"))
    digest_file(path) = bytes2hex(open(SHA.sha256, path))
    batch["split"] == "test" && batch["index_sha256"][lang] == digest_file(index) &&
        batch["manifest_sha256"] == digest_file(joinpath(corpus, "manifest.json")) &&
        batch["alphabet_sha256"] == digest_file(labels) || error("unexpected test inputs")
    alphabet = Set(only.(readlines(labels)[1:end-1]))
    writers = Dict(string(row["id"]) => row["writer"] for row in JSON.parse.(readlines(index)))
    refs, hyps = joinpath(dir, "refs.tsv"), joinpath(dir, "hyps.tsv")
    table(path) = Dict(Tuple(split(s, '\t'; limit = 2)) for s in eachline(path))
    r, h = table(refs), table(hyps)
    keys(r) == keys(h) == keys(writers) || error("inconsistent prediction IDs")
    outside = sum(count(c -> c ∉ alphabet, text) for text in values(r))
    counts = sum(edits(r[id], h[id]) for id in keys(r))
    println(lang, "  OOV=", outside, "  sub/del/ins=", counts,
            "  multi-token=", count(s -> length(split(s)) > 1, values(h)),
            "  capitals=", count(s -> any(isuppercase, s), values(h)),
            "  digits=", count(s -> any(isdigit, s), values(h)))
    rows = readlines(`$inkrec score $refs $hyps --per-sample`)
    totals = Dict{String,Vector{Int}}()
    for line in rows[2:end]
        fields = split(line, '\t')
        id, variant = fields[1:2]
        fields[4] == "0" || error("missing hypothesis")
        tally = parse.(Int, fields[[5, 6, 8, 9]])
        if !isempty(id)
            get!(totals, writers[id], zeros(Int, 4)) .+= tally
            continue
        end
        variant == "strict" && tally[1] != sum(counts) && error("alignment mismatch")
        print(variant)
        for i in (1, 3)
            rates = sort([100 * v[i] / v[i+1] for v in values(totals)])
            @printf(" %d/%d (%.2f%%) [", tally[i], tally[i+1], 100 * tally[i] / tally[i+1])
            print(join(round.(rates; digits = 2), ", "), "]")
        end
        println()
        empty!(totals)
    end
end

if abspath(PROGRAM_FILE) == @__FILE__
    length(ARGS) == 4 || error("plucoll_scores.jl INKREC CORPUS MODEL.alphabet.txt RUN_DIR")
    inkrec, corpus, labels, out = ARGS
    for decoder in ("greedy", "beam", "lm"), lang in ("en", "nl")
        println(decoder)
        summarize(inkrec, corpus, joinpath(out, decoder), lang, labels)
    end
end
