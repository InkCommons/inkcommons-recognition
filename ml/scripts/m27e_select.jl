# M2.7e numeric decoding rule, frozen before any score of scripts/m27e-tune.sh.
# Usage: julia ml/scripts/m27e_select.jl VALID_OUT OUT.json
#
# One model, the M2.7b candidate (numeric + special words, seed 27), read
# with outputType auto, markOrder strokes and beam 4. Configurations:
# "lm:VALUE" is the preview LM with NUMERIC_LOG_PROB = VALUE, "nolm" reads
# without the LM. The current setting is lm:-ln 10.
import JSON, SHA

const CONFIGS = ["lm:-0.5", "lm:-1", "lm:-1.5", "lm:-2.302585092994046", "lm:-3", "lm:-4",
                 "lm:-6", "nolm"]
const CURRENT = "lm:-2.302585092994046"
# Prose views on validation (held-out anglaise hand, PluColl dev).
const GUARDS = [("tablet", "fr"), ("tablet", "en"), ("special", "fr"), ("special", "en"),
                ("plucoll", "en")]
const GUARD_MARGIN = 0.001  # 0.1 point of strict CER per view

function read_scores(dir)
    numeric = Dict{String,NTuple{2,Int}}()
    for line in Iterators.drop(eachline(joinpath(dir, "numeric.tsv")), 1)
        f = split(line, '\t')
        f[2] == "all" && f[3] == "all" && (numeric[f[1]] = (parse(Int, f[4]), parse(Int, f[5])))
    end
    prose = Dict{NTuple{3,String},NTuple{2,Int}}()
    for line in Iterators.drop(eachline(joinpath(dir, "prose.tsv")), 1)
        f = split(line, '\t')
        prose[(f[1], f[2], f[3])] = (parse(Int, f[4]), parse(Int, f[5]))
    end
    return numeric, prose
end

cer(c) = c[1] / c[2]

# 1. Guard: every prose view at most 0.1 point above the current setting.
# 2. The eligible configuration with the lowest strict CER over the whole
#    numeric validation split (all classes, French and English) wins.
# 3. Ties keep the current setting, then the earlier configuration above.
function choose(numeric, prose)
    guard(c) = Dict("$k/$l" => cer(prose[(c, k, l)]) <= cer(prose[(CURRENT, k, l)]) + GUARD_MARGIN
                    for (k, l) in GUARDS)
    guards = Dict(c => guard(c) for c in CONFIGS)
    ok = filter(c -> all(values(guards[c])), CONFIGS)
    key(c) = (cer(numeric[c]), c == CURRENT ? 0 : 1, findfirst(==(c), CONFIGS))
    choice = ok[argmin(map(key, ok))]
    return (; choice, eligible = ok, current = CURRENT, guards,
            numeric_cer = Dict(c => cer(numeric[c]) for c in CONFIGS))
end

if abspath(PROGRAM_FILE) == @__FILE__
    length(ARGS) == 2 || error("m27e_select.jl VALID_OUT OUT.json")
    result = choose(read_scores(ARGS[1])...)
    digest(path) = bytes2hex(open(SHA.sha256, path))
    inputs = (; numeric_sha256 = digest(joinpath(ARGS[1], "numeric.tsv")),
              prose_sha256 = digest(joinpath(ARGS[1], "prose.tsv")),
              rule_sha256 = digest(@__FILE__))
    write(ARGS[2], JSON.json((; result..., inputs)))
    println("Frozen $(result.choice); eligible $(join(result.eligible, ", "))")
end
