# Markdown tables for eval/reports/m2.6b-retrain.md from scripts/m26b-score.sh
# summaries. Usage: julia ml/scripts/m26b_tables.jl SUMMARY.tsv [MODEL...]
# Without MODEL, pools the three seeds of each arm.
using Printf

const ARMS = ["baseline", "marks", "special", "both"]
const LABELS = Dict("baseline" => "(a) baseline", "marks" => "(b) mark orders",
                    "special" => "(c) special words", "both" => "(d) both")
const SEEDS = ["7", "17", "27"]

function load(path)
    header = split(readline(path), '\t')
    rows = Dict{NTuple{5,String},Vector{Int}}()
    for line in Iterators.drop(eachline(path), 1)
        f = split(line, '\t')
        rows[Tuple(String.(f[1:5]))] = parse.(Int, f[6:end])
    end
    return header[6:end], rows
end

col(header, name) = findfirst(==(name), header)

function pooled(rows, models, key)
    vals = [get(rows, (m, key...), nothing) for m in models]
    any(isnothing, vals) && return nothing
    return sum(vals)
end

pct(a, b) = b == 0 ? "–" : @sprintf("%.2f", 100a / b)

function rates(header, rows, models, key)
    v = pooled(rows, models, key)
    isnothing(v) && return "–"
    return pct(v[1], v[2]) * " / " * pct(v[3], v[4])
end

# Per-seed spread of strict CER (sample standard deviation, percent).
function spread(rows, arm, key)
    c = [get(rows, ("$arm/$s", key...), nothing) for s in SEEDS]
    any(isnothing, c) && return ""
    x = [100v[1] / v[2] for v in c]
    m = sum(x) / 3
    return @sprintf(" ± %.2f", sqrt(sum((x .- m) .^ 2) / 2))
end

function main(path, models...)
    header, rows = load(path)
    groups = isempty(models) ? [(LABELS[a], ["$a/$s" for s in SEEDS], a) for a in ARMS] :
             [(m, [m], nothing) for m in models]
    views = [("tablet", "native"), ("tablet", "school"), ("tablet", "letter"),
             ("special", "native"), ("special", "school"), ("special", "letter")]
    for mode in ("strokes", "off")
        println("\n#### markOrder `$mode`: strict CER / WER (%)\n")
        println("| Arm | PluColl en | PluColl nl | ",
                join(["$(c == "tablet" ? "Tablet" : "Special") $o $l" for (c, o) in views for l in ("fr", "en")], " | "), " |")
        println("| --- |", repeat(" ---: |", 2 + 2length(views)))
        for (label, ms, _) in groups
            cells = [rates(header, rows, ms, ("plucoll", "native", mode, l)) for l in ("en", "nl")]
            append!(cells, [rates(header, rows, ms, (c, o, mode, l)) for (c, o) in views for l in ("fr", "en")])
            all(==("–"), cells) && continue
            println("| $label | ", join(cells, " | "), " |")
        end
    end
    if isempty(models)
        println("\n#### Strict CER mean ± seed spread (%), markOrder `strokes`\n")
        keys = [("plucoll", "native", "strokes", "en"); [("tablet", o, "strokes", l) for o in ("native", "school", "letter") for l in ("fr", "en")];
                [("special", "native", "strokes", l) for l in ("fr", "en")]]
        println("| Arm | ", join(["$(k[1]) $(k[2]) $(k[4])" for k in keys], " | "), " |")
        println("| --- |", repeat(" ---: |", length(keys)))
        for (label, ms, arm) in groups
            cells = map(keys) do k
                v = pooled(rows, ms, k)
                isnothing(v) ? "–" : pct(v[1], v[2]) * spread(rows, arm, k)
            end
            println("| $label | ", join(cells, " | "), " |")
        end
    end
    println("\n#### Letters read exactly, markOrder `strokes` (correct / total, pooled)\n")
    letters = ["accented", "capitals", "accented_capitals", "ligatures", "cedilla", "dotted"]
    for (corpus, order) in (("special", "native"), ("tablet", "native"), ("tablet", "school"), ("tablet", "letter"))
        println("\n$corpus $order, French\n")
        println("| Arm | ", join(letters, " | "), " |")
        println("| --- |", repeat(" ---: |", length(letters)))
        for (label, ms, _) in groups
            v = pooled(rows, ms, (corpus, order, "strokes", "fr"))
            isnothing(v) && continue
            cells = [let i = col(header, "$(l)_ok")
                         "$(v[i])/$(v[i+1])"
                     end for l in letters]
            println("| $label | ", join(cells, " | "), " |")
        end
    end
    println("\nSpecial native, English capitals: ",
            join(["$label $(let v = pooled(rows, ms, ("special", "native", "strokes", "en")); isnothing(v) ? "–" : "$(v[col(header, "capitals_ok")])/$(v[col(header, "capitals")])" end)"
                  for (label, ms, _) in groups], ", "))
end

main(ARGS...)
