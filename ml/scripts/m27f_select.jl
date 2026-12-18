# M2.7f decision rule, frozen before any score of scripts/m27f-tune.sh.
# Usage: julia ml/scripts/m27f_select.jl VALID_OUT OUT.json
#
# One model, the published M2.7b preview, read with beam 16 and markOrder
# strokes. Which LM, if any, should output types without words use?
#   a  no LM (current); b  prose LM with the numeric class of ADR 0026;
#   c  a maths character LM; d  c with a word or character bonus.
# Views (see the script): expr and math read as inline-math, alnum as
# alphanumeric, number as number. All on the validation split (held-out
# anglaise hand).
import JSON, SHA

const CONFIGS = ["a"; "b";
                 ["$f-o$o-$s" for o in 4:6
                  for (f, s) in (("c", "w0.2"), ("c", "w0.35"), ("c", "w0.5"),
                                 ("d", "wb0.5"), ("d", "cb0.5"))]]
const VIEWS = ["expr", "math", "alnum"]

function read_views(dir)
    rows = Dict{NTuple{3,String},NTuple{2,Int}}()
    for line in Iterators.drop(eachline(joinpath(dir, "views.tsv")), 1)
        f = split(line, '\t')
        rows[(f[1], f[2], f[3])] = (parse(Int, f[4]), parse(Int, f[5]))
    end
    return rows
end

cer(c) = c[1] / c[2]

# 1. Score: the mean strict CER over the expr, math and alnum views.
# 2. Guard: no more character edits than (a) on number-only prompts read as
#    number.
# 3. The eligible configuration with the lowest score wins, ties in the
#    order of CONFIGS: no LM, prose LM, then smaller maths LMs first and
#    without bonus first. (a) is always eligible.
function choose(rows)
    score(c) = sum(cer(rows[(c, v, "all")]) for v in VIEWS) / length(VIEWS)
    guard(c) = rows[(c, "number", "all")][1] <= rows[("a", "number", "all")][1]
    ok = filter(guard, CONFIGS)
    choice = ok[argmin([(score(c), i) for (i, c) in enumerate(CONFIGS) if c in ok])]
    return (; choice, eligible = ok, scores = Dict(c => score(c) for c in CONFIGS),
            number_edits = Dict(c => rows[(c, "number", "all")][1] for c in CONFIGS))
end

if abspath(PROGRAM_FILE) == @__FILE__
    length(ARGS) == 2 || error("m27f_select.jl VALID_OUT OUT.json")
    result = choose(read_views(ARGS[1]))
    digest(path) = bytes2hex(open(SHA.sha256, path))
    inputs = (; views_sha256 = digest(joinpath(ARGS[1], "views.tsv")), rule_sha256 = digest(@__FILE__))
    write(ARGS[2], JSON.json((; result..., inputs)))
    println("Frozen $(result.choice); eligible $(length(result.eligible)) of $(length(CONFIGS))")
end
