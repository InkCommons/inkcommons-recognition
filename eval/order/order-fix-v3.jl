# Private exploration: rewrite the recogniser input order (region "strokes")
# of every InkML file of a corpus copy. Modes, applied left to right:
#   norm          spatial order: bar blocks (bar, numerator, denominator),
#                 clusters of overlapping strokes kept in time order, items by left edge
#   rhs           (truth) symbols after the first "=" first, then the rest
#   bar           (truth) each fraction bar moved after its numerator
#   script        (truth) first Sup/Sub child subtree moved before its base
#   delay         (truth) last stroke of the first multi-stroke symbol moved to the end
# Usage: julia reorder.jl DIR MODE[,MODE...] APPLIED.tsv
using JSON, Statistics
struct B; x0::Float64; x1::Float64; y0::Float64; y1::Float64; end
w(b) = b.x1 - b.x0; h(b) = b.y1 - b.y0; cx(b) = (b.x0 + b.x1) / 2; cy(b) = (b.y0 + b.y1) / 2
function boxes(text)
    out = B[]
    for m in eachmatch(r"<trace[^>]*>([^<]*)</trace>", text)
        pts = [parse.(Float64, split(strip(p))[1:2]) for p in split(m.captures[1], ',') if !isempty(strip(p))]
        push!(out, B(minimum(first.(pts)), maximum(first.(pts)), minimum(last.(pts)), maximum(last.(pts))))
    end
    out
end
function normalize(ids::Vector{Int}, bx)
    length(ids) <= 1 && return ids
    sc = median([max(w(bx[i+1]), h(bx[i+1])) for i in ids]); sc = sc > 0 ? sc : 1.0
    m = 0.3sc
    # 1. clusters: runs of time-consecutive strokes touching the box of the run
    cl = Vector{Vector{Int}}(); box = B[]
    for i in ids
        c = bx[i+1]
        if !isempty(cl) && c.x0 <= box[end].x1 + m && c.x1 >= box[end].x0 - m && c.y0 <= box[end].y1 + m && c.y1 >= box[end].y0 - m
            push!(cl[end], i); u = box[end]; box[end] = B(min(u.x0,c.x0), max(u.x1,c.x1), min(u.y0,c.y0), max(u.y1,c.y1))
        else
            push!(cl, [i]); push!(box, c)
        end
    end
    n = length(cl)
    isbar(k) = length(cl[k]) == 1 && w(box[k]) >= 0.8sc && h(box[k]) <= 0.2w(box[k])
    # 2. host of each cluster: the widest cluster above or below it covering half of it
    host = zeros(Int, n)
    for a in 1:n, hh in 1:n
        a == hh && continue
        A, H = box[a], box[hh]
        disjoint = A.y1 <= H.y0 + 0.1sc || A.y0 >= H.y1 - 0.1sc
        ov = min(A.x1, H.x1) - max(A.x0, H.x0)
        if disjoint && ov >= 0.5max(w(A), 0.05sc) && w(H) >= 1.3w(A) && (host[a] == 0 || w(H) > w(box[host[a]]))
            host[a] = hh
        end
    end
    for a in 1:n
        seen = Set([a]); x = host[a]
        while x != 0
            x in seen && (host[a] = 0; break); push!(seen, x); x = host[x]
        end
    end
    kids(hh) = sort([a for a in 1:n if host[a] == hh]; by = a -> (box[a].x0, minimum(cl[a])))
    function emit(k)
        ks = kids(k)
        if isbar(k)
            up = [a for a in ks if box[a].y1 <= box[k].y0 + 0.1sc]; dn = [a for a in ks if !(a in up)]
            return vcat(Int[], [emit(a) for a in up]..., cl[k], [emit(a) for a in dn]...)
        end
        return vcat(Int[], cl[k], [emit(a) for a in ks]...)
    end
    top = sort([k for k in 1:n if host[k] == 0]; by = k -> (box[k].x0, minimum(cl[k])))
    out = vcat(Int[], [emit(k) for k in top]...)
    @assert sort(out) == sort(ids)
    out
end
function fixorder(ids::Vector{Int}, bx)
    length(ids) <= 1 && return ids
    sc = median([max(w(bx[i+1]), h(bx[i+1])) for i in ids]); sc = sc > 0 ? sc : 1.0
    m = 0.3sc
    cl = Vector{Vector{Int}}(); box = B[]
    for i in ids
        c = bx[i+1]
        if !isempty(cl) && c.x0 <= box[end].x1 + m && c.x1 >= box[end].x0 - m && c.y0 <= box[end].y1 + m && c.y1 >= box[end].y0 - m
            push!(cl[end], i); u = box[end]; box[end] = B(min(u.x0,c.x0), max(u.x1,c.x1), min(u.y0,c.y0), max(u.y1,c.y1))
        else
            push!(cl, [i]); push!(box, c)
        end
    end
    out = Int[]   # cluster indices in output order
    for k in eachindex(cl)
        C = box[k]
        right(j) = cx(box[j]) > C.x1 && box[j].x0 >= cx(C)
        back = any(j -> right(j) && min(box[j].y1, C.y1) - max(box[j].y0, C.y0) > -0.5sc, out)
        at = back ? findfirst(right, out) : nothing
        at === nothing ? push!(out, k) : insert!(out, at, k)
    end
    r = vcat(Int[], [cl[k] for k in out]...)
    @assert sort(r) == sort(ids)
    r
end
symstrokes(s) = unique([DOC[][k["stroke"]+1] for k in s["ink"]])
const DOC = Ref(Int[])
function subtree(rel, root)
    out = [root]; k = 1
    while k <= length(out)
        append!(out, [r["child"] for r in rel if r["parent"] == out[k]]); k += 1
    end
    out
end
function permute(mode, order, truth)
    truth === nothing && return nothing
    syms = truth["symbols"]; rel = get(truth, "relations", [])
    st(js) = [s for j in js for s in symstrokes(syms[j+1])]
    if mode == "rhs"
        eq = findfirst(s -> s["label"] == "=", syms); eq === nothing && return nothing
        right = Set(st(eq:length(syms)-1)); left = [s for s in order if !(s in right)]
        return [[s for s in order if s in right]; left]
    elseif mode == "bar"
        changed = false; o = copy(order)
        for r in rel
            r["relation"] == "Above" || continue
            bars = symstrokes(syms[r["parent"]+1]); num = Set(st(subtree(rel, r["child"])))
            last_num = maximum(findfirst(==(s), o) for s in num)
            first_bar = minimum(findfirst(==(s), o) for s in bars)
            first_bar < last_num || continue
            o = [s for s in o if !(s in bars)]
            at = maximum(findfirst(==(s), o) for s in num)
            o = [o[1:at]; bars; o[at+1:end]]; changed = true
        end
        return changed ? o : nothing
    elseif mode == "script"
        r = findfirst(r -> r["relation"] in ("Sup", "Sub"), rel); r === nothing && return nothing
        sc = Set(st(subtree(rel, rel[r]["child"]))); base = Set(symstrokes(syms[rel[r]["parent"]+1]))
        at = minimum(findfirst(==(s), order) for s in base)
        rest = [s for s in order if !(s in sc)]
        at = minimum(findfirst(==(s), rest) for s in base)
        return [rest[1:at-1]; [s for s in order if s in sc]; rest[at:end]]
    elseif mode == "delay"
        k = findfirst(s -> length(symstrokes(s)) >= 2, syms); k === nothing && return nothing
        last_s = symstrokes(syms[k])[end]
        last_s == order[end] && return nothing
        return [[s for s in order if s != last_s]; last_s]
    end
    error("mode $mode")
end
dir, modes, applied = ARGS
modes = split(modes, ',')
open(applied, "w") do io
    for (root, _, files) in walkdir(dir), f in files
        endswith(f, ".inkml") || continue
        p = joinpath(root, f); text = read(p, String)
        m = match(r"(<annotation type=\"inkcommons-math\" encoding=\"application/json\">)(.*?)(</annotation>)"s, text)
        m === nothing && continue
        ann = JSON.parse(m.captures[2]); bx = boxes(text)
        for (k, reg) in enumerate(ann["regions"])
            order = Int.(reg["strokes"]); ok = true; orig = copy(order); DOC[] = orig
            for mode in modes
                new = mode == "norm" ? normalize(order, bx) : mode == "fix" ? fixorder(order, bx) : permute(mode, order, reg["truth"])
                new === nothing && (ok = false; break)
                order = new
            end
            if ok
                reg["strokes"] = order
                if reg["truth"] !== nothing
                    for s in reg["truth"]["symbols"], r in s["ink"]
                        r["stroke"] = findfirst(==(orig[r["stroke"]+1]), order) - 1
                    end
                end
            end
            println(io, f, "\t", k - 1, "\t", ok, "\t", ok && order != Int.(sort(reg["strokes"])))
        end
        text = replace(text, m.match => m.captures[1] * JSON.json(ann) * m.captures[3])
        write(p, text)
    end
end
