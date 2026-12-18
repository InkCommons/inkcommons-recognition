# M2.7b report tables from scripts/m27b-score.sh output.
# Usage: julia ml/scripts/m27b_tables.jl SCORES_DIR
# Rows: each arm pooled over seeds 7, 17, 27, then the preview (baseline/27)
# and the chosen checkpoint (numeric-special/27). Strict CER in percent.
using Printf

const ROWS = [("M2.4d french (3 seeds)", "baseline", ["7", "17", "27"]),
              ("(a) numeric (3 seeds)", "numeric", ["7", "17", "27"]),
              ("(b) numeric + special (3 seeds)", "numeric-special", ["7", "17", "27"]),
              ("Preview (M2.4d seed 27)", "baseline", ["27"]),
              ("Chosen (b) seed 27", "numeric-special", ["27"])]

function read_rows(dir)
    prose = Dict{NTuple{5,String},NTuple{2,Int}}()
    for line in Iterators.drop(eachline(joinpath(dir, "prose", "summary.tsv")), 1)
        f = split(line, '\t')
        prose[Tuple(String.(f[1:5]))] = (parse(Int, f[6]), parse(Int, f[7]))
    end
    numeric = Dict{NTuple{3,String},NTuple{2,Int}}()
    for line in Iterators.drop(eachline(joinpath(dir, "numeric.tsv")), 1)
        f = split(line, '\t')
        numeric[Tuple(String.(f[1:3]))] = (parse(Int, f[4]), parse(Int, f[5]))
    end
    return prose, numeric
end

pool(rows, keys) = reduce((a, b) -> a .+ b, (rows[k] for k in keys))
pct(c) = @sprintf("%.2f", 100 * c[1] / c[2])

function tables(dir)
    prose, numeric = read_rows(dir)
    println("Numeric evaluation set, outputType auto + LM, strokes, French and English")
    println("| Model | Digits | Letters | Spaces | Symbols | All | Exact |")
    println("| --- | ---: | ---: | ---: | ---: | ---: | ---: |")
    for (label, arm, seeds) in ROWS
        cell(class) = pool(numeric, [("$arm/$s", "all", class) for s in seeds])
        exact = cell("exact") # matches, samples
        cells = [pct(cell(c)) for c in ("digits", "letters", "spaces", "symbols", "all")]
        println("| $label | ", join(cells, " | "), " | $(exact[1])/$(exact[2]) |")
    end
    views = [("tablet", "native", "fr"), ("tablet", "native", "en"), ("tablet", "letter", "fr"),
             ("tablet", "letter", "en"), ("tablet", "school", "fr"), ("tablet", "school", "en"),
             ("special", "native", "fr"), ("special", "native", "en"), ("plucoll", "native", "en")]
    for mode in ("strokes", "off")
        println("\nProse, beam 4 + LM, markOrder $mode")
        println("| Model | ", join(("$c $o $l" for (c, o, l) in views), " | "), " |")
        println("| --- |", repeat(" ---: |", length(views)))
        for (label, arm, seeds) in ROWS
            cells = map(views) do (c, o, l)
                wanted = [("$arm/$s", c, o, mode, l) for s in seeds]
                all(k -> haskey(prose, k), wanted) ? pct(pool(prose, wanted)) : "–"
            end
            println("| $label | ", join(cells, " | "), " |")
        end
    end
    println("\nAfter-the-letter character edits (gate 4)")
    for (label, arm, seeds) in ROWS[1:3], mode in ("strokes", "off")
        e = [pool(prose, [("$arm/$s", "tablet", "letter", mode, l) for s in seeds])[1] for l in ("fr", "en")]
        println("$label  $mode  fr $(e[1])  en $(e[2])")
    end
end

if abspath(PROGRAM_FILE) == @__FILE__
    length(ARGS) == 1 || error("m27b_tables.jl SCORES_DIR")
    tables(ARGS[1])
end
