# M2.7g decision rule, frozen before any score of scripts/m27g-tune.sh.
# Usage: julia ml/scripts/m27g_select.jl VALID_OUT OUT.json
#
# One model, the published M2.7b preview, read with beam 16 and markOrder
# strokes on a fresh evaluation corpus (new seed). M2.7f showed that a maths
# character LM helps inline-math but hurts number. Which LM, if any, should
# each output type without words use?
#   a  no LM (current);
#   c  maths LM at weight 0.2; d  maths LM at weight 0.35, character bonus 0.5.
# Views (see the script): expr and math read as inline-math, alnum as
# alphanumeric, number as number. All on the validation split (held-out
# anglaise hand).
import JSON, SHA

# Ties go to the earlier entry: no LM, then the smaller file, then no bonus.
const CONFIGS = ["a", "c-o4-w0.2", "d-o4-cb0.5", "c-o5-w0.2", "d-o5-cb0.5"]

function read_views(dir)
    rows = Dict{NTuple{3,String},NTuple{2,Int}}()
    for line in Iterators.drop(eachline(joinpath(dir, "views.tsv")), 1)
        f = split(line, '\t')
        rows[(f[1], f[2], f[3])] = (parse(Int, f[4]), parse(Int, f[5]))
    end
    return rows
end

cer(c) = c[1] / c[2]

# 1. inline-math: the configuration with the lowest mean strict CER over the
#    expr and math views, ties in the order of CONFIGS.
# 2. alphanumeric: the inline-math choice if it is an LM and its alnum CER is
#    strictly lower than (a)'s, else (a). One maths LM file serves both types.
# 3. number: (a), no LM, so its readings cannot change.
# The follow-up passes only if inline-math chooses an LM.
function choose(rows)
    math_score(c) = (cer(rows[(c, "expr", "all")]) + cer(rows[(c, "math", "all")])) / 2
    alnum(c) = cer(rows[(c, "alnum", "all")])
    inline = CONFIGS[argmin([(math_score(c), i) for (i, c) in enumerate(CONFIGS)])]
    alphanumeric = inline != "a" && alnum(inline) < alnum("a") ? inline : "a"
    return (; inline_math = inline, alphanumeric, number = "a", passes = inline != "a",
            math_scores = Dict(c => math_score(c) for c in CONFIGS),
            alnum_cer = Dict(c => alnum(c) for c in CONFIGS),
            number_edits = rows[("a", "number", "all")][1])
end

if abspath(PROGRAM_FILE) == @__FILE__
    length(ARGS) == 2 || error("m27g_select.jl VALID_OUT OUT.json")
    result = choose(read_views(ARGS[1]))
    digest(path) = bytes2hex(open(SHA.sha256, path))
    inputs = (; views_sha256 = digest(joinpath(ARGS[1], "views.tsv")), rule_sha256 = digest(@__FILE__))
    write(ARGS[2], JSON.json((; result..., inputs)))
    println("Frozen inline-math $(result.inline_math), alphanumeric $(result.alphanumeric), number a")
end
