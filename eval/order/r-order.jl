# Private diagnostic: writing-order events of a maths formula from its trace order.
# Usage: julia order.jl OUT.tsv LABEL CORPUS_DIR PERFILE.tsv  (appends rows)
using Statistics
struct S; x0::Float64; x1::Float64; y0::Float64; y1::Float64; end
w(s) = s.x1 - s.x0; h(s) = s.y1 - s.y0; cx(s) = (s.x0 + s.x1) / 2; cy(s) = (s.y0 + s.y1) / 2
function strokes(path)
    out = S[]
    for m in eachmatch(r"<trace[^>]*>([^<]*)</trace>", read(path, String))
        pts = [parse.(Float64, split(strip(p))[1:2]) for p in split(m.captures[1], ',') if !isempty(strip(p))]
        xs = first.(pts); ys = last.(pts)
        push!(out, S(minimum(xs), maximum(xs), minimum(ys), maximum(ys)))
    end
    out
end
function bars(st, sc)
    [j for (j, s) in enumerate(st) if w(s) >= 0.8sc && h(s) <= 0.2w(s) &&
        any(k != j && s.x0 <= cx(t) <= s.x1 && cy(t) < s.y0 for (k, t) in enumerate(st)) &&
        any(k != j && s.x0 <= cx(t) <= s.x1 && cy(t) > s.y1 for (k, t) in enumerate(st))]
end
function events(st)
    n = length(st); n < 2 && return String[]
    sc = median([max(w(s), h(s)) for s in st])
    bs = bars(st, sc)
    ev = String[]
    for b in bs
        any(i < b && st[b].x0 <= cx(st[i]) <= st[b].x1 && cy(st[i]) < st[b].y0 for i in 1:n) && push!(ev, "late-bar")
    end
    instack(i, b) = st[b].x0 - 0.2sc <= cx(st[i]) <= st[b].x1 + 0.2sc
    back(j) = !(j in bs) && any(i < j && st[i].x0 > st[j].x1 + 0.1sc &&
                                !any(instack(i, b) && instack(j, b) for b in bs) for i in 1:j-1)
    isback = [back(j) for j in 1:n]
    for j in 1:n
        isback[j] && (j == 1 || !isback[j-1]) || continue
        right = [i for i in 1:j-1 if st[i].x0 > st[j].x1 + 0.1sc]
        near = right[argmin([st[i].x0 - st[j].x1 for i in right])]
        s, t = st[j], st[near]
        if st[near].x0 - s.x1 < 1.0sc && max(w(t), h(t)) < 0.8max(w(s), h(s)) &&
           (cy(t) < s.y0 + 0.3h(s) || cy(t) > s.y1 - 0.3h(s))
            push!(ev, "script-before-base")
        else
            r = 0; k = j
            while k <= n && isback[k]; r += 1; k += 1; end
            push!(ev, r >= 3 ? "left-part-later" : "delayed-stroke")
        end
    end
    ev
end
# r-order: PREFIX CORPUS SPLIT OUT.tsv -> sample<TAB>in|out<TAB>events (one row per region)
prefix, corpus, split_, outp = ARGS
open(outp, "a") do io
    for l in eachline(joinpath(corpus, split_, "index.jsonl"))
        p = split(split(l, "\"path\":\"")[2], "\"")[1]
        page = splitext(basename(p))[1]
        ev = events(strokes(joinpath(corpus, p)))
        out = any(e -> e != "late-bar", ev)
        println(io, prefix, "-", page, "-0\t", out ? "out" : "in", "\t", join(sort(unique(ev)), ","))
    end
end
