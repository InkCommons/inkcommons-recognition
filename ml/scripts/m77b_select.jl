# M7.7b · Frozen gates for the offline pilot. Committed before any
# validation score of the pilot model existed.
#
#   julia --project=ml ml/scripts/m77b_select.jl VALID_DIR OUT.json
#
# VALID_DIR is the output of `scripts/m77-fusion.sh valid VALID_DIR` run
# with the pilot offline model and the M2.7b candidate as the online model.
# It holds grid-4.tsv (the frozen M7.7 λ rule, whose last line is the
# selection) and 4/<view>/score.tsv (`inkrec fuse-score` at that selection)
# for the views plucoll, tablet, letter and special. Only N = 4, the demo
# decoder (beam 4, LM order 4, 0.35 / 1.5 / 1.0), enters the gates.
#
# Gates, from eval/reports/m7.7-online-offline-fusion.md, "Go / no-go
# criterion for phase 2". All numbers are strict CER or exact-match shares on
# validation splits; "online" is the M2.7b candidate measured in the same run
# (not the preview figures quoted in M7.7).
#
#   G1, competence: offline alone (its own beam on the clean render) has
#       strict CER <= 35% on PluColl valid/en, and <= 10% on tablet native
#       valid/fr and valid/en, each.
#   G2, complementarity: on PluColl valid/en at N = 4, EITHER
#       (a) union oracle >= online oracle + 2.0 points, OR
#       (b) fused CER (frozen λ rule) <= online CER - 0.5 point, and on each
#           of the six synthetic views (tablet, letter, special; fr and en)
#           fused CER <= online CER + 0.1 point.
#
# Decision:
#   - G1 fails: "stop-g1". Offline from clean renders is not competitive at
#     this size. No test decoding.
#   - G1 passes, G2 fails: "stop-g2". The readers make correlated errors.
#     No test decoding.
#   - both pass: "test". Decode test once with the selected λ (offline alone,
#     union oracle at N = 4 and 16, fusion), run the private check, and
#     recommend the three-seed version.
import JSON, SHA

const SYNTHETIC = ["tablet:valid/fr", "tablet:valid/en", "letter:valid/fr", "letter:valid/en",
                   "special:valid/fr", "special:valid/en"]

# First table of `inkrec fuse-score`: (group, system) => named row.
function score_rows(path)
    lines = readlines(path)
    header = split(lines[1], '\t')
    rows = Dict{Tuple{String,String},Dict{String,String}}()
    for line in lines[2:end]
        isempty(line) && break
        f = split(line, '\t')
        length(f) == length(header) || error("bad row in $path")
        rows[(f[1], f[2])] = Dict(String(h) => String(v) for (h, v) in zip(header, f))
    end
    return rows
end

function view_stats(valid, view, group)
    rows = score_rows(joinpath(valid, "4", view, "score.tsv"))
    get(system) = rows[(group, system)]
    n = parse(Int, get("online")["samples"])
    cer(system) = 100 * parse(Float64, get(system)["char_errors"]) / parse(Float64, get(system)["chars"])
    oracle(system) = 100 * parse(Int, get(system)["oracle"]) / n
    return (; samples = n, online_cer = cer("online"), offline_cer = cer("offline"),
            fused_cer = cer("fused"), online_oracle = oracle("online"),
            offline_oracle = oracle("offline"), union_oracle = oracle("fused"))
end

function selection(valid)
    last_line = readlines(joinpath(valid, "grid-4.tsv"))[end]
    m = match(r"^selected\tlambda=([0-9.]+)\tlm_weight=([0-9.]+)\tweighted_cer=([0-9.]+)$", last_line)
    m === nothing && error("no selection in grid-4.tsv")
    return (; lambda = parse(Float64, m[1]), lm_weight = parse(Float64, m[2]),
            weighted_cer = parse(Float64, m[3]))
end

function gates(valid)
    sel = selection(valid)
    stats = Dict("plucoll:valid/en" => view_stats(valid, "plucoll", "valid/en"))
    for key in ["tablet:valid/fr", "tablet:valid/en", "letter:valid/fr", "letter:valid/en",
                "special:valid/fr", "special:valid/en"]
        view, group = split(key, ':')
        stats[key] = view_stats(valid, view, group)
    end
    p = stats["plucoll:valid/en"]
    g1 = (; plucoll = p.offline_cer <= 35, tablet_fr = stats["tablet:valid/fr"].offline_cer <= 10,
          tablet_en = stats["tablet:valid/en"].offline_cer <= 10)
    g2a = p.union_oracle >= p.online_oracle + 2.0
    worse = Dict(k => stats[k].fused_cer - stats[k].online_cer for k in SYNTHETIC)
    g2b = p.fused_cer <= p.online_cer - 0.5 && all(<=(0.1 + 1e-9), values(worse))
    G1, G2 = all(values(g1)), g2a || g2b
    decision = !G1 ? "stop-g1" : !G2 ? "stop-g2" : "test"
    return (; selection = sel, stats, g1, G1, g2a, g2b, synthetic_cer_change = worse, G2, decision,
            rule_sha256 = bytes2hex(open(SHA.sha256, @__FILE__)))
end

if abspath(PROGRAM_FILE) == @__FILE__
    length(ARGS) == 2 || error("usage: m77b_select.jl VALID_DIR OUT.json")
    result = gates(ARGS[1])
    isfile(ARGS[2]) && error("refusing to overwrite $(ARGS[2])")
    write(ARGS[2], JSON.json(result, 2))
    println("G1=", result.G1, " ", result.g1)
    println("G2=", result.G2, " (a: ", result.g2a, ", b: ", result.g2b, ")")
    println("decision=", result.decision)
end
