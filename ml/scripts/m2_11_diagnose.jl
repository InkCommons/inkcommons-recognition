# M2.11 diagnosis: aggregate error analysis of isolated-word readings.
#
#   julia --project=ml ml/scripts/m2_11_diagnose.jl LEXICON INDEX OUT.tsv NAME=DIR...
#
# LEXICON is a word list (one word per line, the M2.4c `en.lex`), INDEX the
# `index.jsonl` of the split that was read (for writer ids), and each DIR
# holds `refs.tsv` and `hyps.tsv` written by `inkrec batch`. Use it on
# validation splits only: the script prints and writes aggregates, never a
# reference or a reading, so its output can go in a report.
#
# Columns (counts over all samples of a run):
#   samples, chars       number of words and reference characters
#   cer                  strict CER, percent
#   exact                readings equal to the reference
#   wer                  strict WER (whitespace tokens), percent
#   sub, del, ins        edit operations of the strict alignment
#   fold_cer, fold_exact the reading lowercased, then compared
#   norm_cer, norm_exact the reading lowercased and stripped of everything
#                        but a-z (case, digits, punctuation and spaces
#                        removed): what is left is letter errors
#   d1, d2, d3plus       wrong readings at edit distance 1, 2, 3 or more
#   short, long          wrong readings shorter or longer than the reference
#   first, last          edits touching the first or last reference letter
#   ref_in_lex           references in the lexicon (closed-lexicon ceiling)
#   wrong_in_lex         wrong readings that are themselves lexicon words
#   snap_fix             wrong readings whose unique nearest lexicon word
#                        (normalised reading, edit distance) is the reference
#   snap_break           right readings whose normalised form is not in the
#                        lexicon (a closed-lexicon decoder would risk them)
#   writer_cer_min/max   strict CER of the best and worst writer
using Printf

function levenshtein_ops(a::AbstractVector, b::AbstractVector)
    n, m = length(a), length(b)
    d = zeros(Int, n + 1, m + 1)
    for i in 0:n
        d[i+1, 1] = i
    end
    for j in 0:m
        d[1, j+1] = j
    end
    for i in 1:n, j in 1:m
        d[i+1, j+1] = min(d[i, j] + (a[i] != b[j]), d[i, j+1] + 1, d[i+1, j] + 1)
    end
    # Backtrace: diagonal, then deletion, then insertion on ties, as
    # plucoll_scores.jl. Records which reference positions an edit touches.
    s = del = ins = 0
    touched = falses(max(n, 1))
    i, j = n, m
    while i > 0 || j > 0
        if i > 0 && j > 0 && d[i+1, j+1] == d[i, j] + (a[i] != b[j])
            if a[i] != b[j]
                s += 1
                touched[i] = true
            end
            i -= 1
            j -= 1
        elseif i > 0 && d[i+1, j+1] == d[i, j+1] + 1
            del += 1
            touched[i] = true
            i -= 1
        else
            ins += 1
            touched[clamp(i, 1, max(n, 1))] = true
            j -= 1
        end
    end
    return d[n+1, m+1], s, del, ins, touched
end

distance(a::AbstractString, b::AbstractString) =
    levenshtein_ops(collect(a), collect(b))[1]

function bounded_distance(a::Vector{Char}, b::Vector{Char}, limit::Int)
    abs(length(a) - length(b)) > limit && return limit + 1
    return levenshtein_ops(a, b)[1]
end

read_tsv(path) = Dict(
    parse(Int, first(split(l, '\t'; limit = 2))) => String(last(split(l, '\t'; limit = 2)))
    for l in eachline(path) if !isempty(l)
)

normalise(s) = filter(c -> 'a' <= c <= 'z', lowercase(s))

function writers(index)
    out = Dict{Int,String}()
    for line in eachline(index)
        id = parse(Int, match(r"\"id\":(\d+)", line)[1])
        out[id] = match(r"\"writer\":\"([0-9a-f]+)\"", line)[1]
    end
    return out
end

function nearest(word::String, lexicon::Vector{Vector{Char}}, lexset)
    w = collect(word)
    best = typemax(Int)
    hits = String[]
    for entry in lexicon
        d = bounded_distance(w, entry, best == typemax(Int) ? 4 : best)
        if d < best
            best = d
            empty!(hits)
            push!(hits, String(entry))
        elseif d == best
            push!(hits, String(entry))
        end
    end
    return best, unique(hits)
end

function analyse(name, dir, lexset, lexicon, writer_of)
    refs = read_tsv(joinpath(dir, "refs.tsv"))
    hyps = read_tsv(joinpath(dir, "hyps.tsv"))
    keys(refs) == keys(hyps) || error("$name: refs and hyps ids differ")
    c = Dict{String,Int}()
    add(k, v = 1) = (c[k] = get(c, k, 0) + v)
    per_writer = Dict{String,Vector{Int}}()
    for id in sort(collect(keys(refs)))
        r, h = refs[id], hyps[id]
        dist, s, del, ins, touched = levenshtein_ops(collect(r), collect(h))
        add("samples")
        add("chars", length(r))
        add("edits", dist)
        add("sub", s)
        add("del", del)
        add("ins", ins)
        rt, ht = split(r), split(h)
        add("words", length(rt))
        add("word_edits", levenshtein_ops(String.(rt), String.(ht))[1])
        fold = lowercase(h)
        add("fold_edits", distance(r, fold))
        add("fold_exact", fold == r)
        n = normalise(h)
        add("norm_edits", distance(r, n))
        add("norm_exact", n == r)
        w = writer_of[id]
        acc = get!(per_writer, w, [0, 0])
        acc[1] += dist
        acc[2] += length(r)
        ref_in = r in lexset
        add("ref_in_lex", ref_in)
        if dist == 0
            add("exact")
            add("snap_break", !(n in lexset))
            continue
        end
        add(dist == 1 ? "d1" : dist == 2 ? "d2" : "d3plus")
        add("short", length(h) < length(r))
        add("long", length(h) > length(r))
        add("first", touched[1])
        add("last", touched[end])
        add("wrong_in_lex", n in lexset)
        if !(n in lexset)
            _, hits = nearest(n, lexicon, lexset)
            add("snap_fix", hits == [r])
            add("snap_tie_has_ref", length(hits) > 1 && r in hits)
        end
    end
    rates = [100 * e / ch for (e, ch) in values(per_writer)]
    row = Dict{String,Any}(
        "run" => name,
        "samples" => c["samples"],
        "chars" => c["chars"],
        "cer" => 100 * c["edits"] / c["chars"],
        "exact" => get(c, "exact", 0),
        "wer" => 100 * c["word_edits"] / c["words"],
        "sub" => c["sub"],
        "del" => c["del"],
        "ins" => c["ins"],
        "fold_cer" => 100 * c["fold_edits"] / c["chars"],
        "fold_exact" => c["fold_exact"],
        "norm_cer" => 100 * c["norm_edits"] / c["chars"],
        "norm_exact" => c["norm_exact"],
        "writer_cer_min" => minimum(rates),
        "writer_cer_max" => maximum(rates),
    )
    for k in ("d1", "d2", "d3plus", "short", "long", "first", "last", "ref_in_lex",
        "wrong_in_lex", "snap_fix", "snap_tie_has_ref", "snap_break")
        row[k] = get(c, k, 0)
    end
    return row
end

const COLUMNS = ["run", "samples", "chars", "cer", "exact", "wer", "sub", "del", "ins",
    "fold_cer", "fold_exact", "norm_cer", "norm_exact", "d1", "d2", "d3plus", "short",
    "long", "first", "last", "ref_in_lex", "wrong_in_lex", "snap_fix", "snap_tie_has_ref",
    "snap_break", "writer_cer_min", "writer_cer_max"]

cell(x::AbstractFloat) = @sprintf("%.2f", x)
cell(x) = string(x)

function main(args)
    length(args) >= 4 || error("usage: m2_11_diagnose.jl LEXICON INDEX OUT.tsv NAME=DIR...")
    lexwords = unique(normalise.(filter(!isempty, readlines(args[1]))))
    filter!(!isempty, lexwords)
    lexset = Set(lexwords)
    lexicon = collect.(lexwords)
    writer_of = writers(args[2])
    open(args[3], "w") do io
        println(io, join(COLUMNS, '\t'))
        for spec in args[4:end]
            name, dir = split(spec, '='; limit = 2)
            row = analyse(String(name), String(dir), lexset, lexicon, writer_of)
            line = join((cell(row[k]) for k in COLUMNS), '\t')
            println(io, line)
            println(line)
        end
    end
end

main(ARGS)
