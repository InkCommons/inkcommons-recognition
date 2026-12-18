# M7.7d · Gate revision and three-seed acceptance rule for online + offline
# fusion. Committed before any M7.7d run; see eval/reports/m7.7d-offline-fusion-seeds.md.
#
#   julia --project=ml ml/scripts/m77d_select.jl VALID_ROOT OUT.json
#
# VALID_ROOT holds one directory per seed (7, 17, 27), each the output of
# `scripts/m77-fusion.sh valid DIR` with that seed's offline model and the
# M2.7b candidate online: grid-4.tsv (the frozen M7.7 λ rule) and
# 4/<view>/score.tsv at the selected λ. The per-seed measures come from the
# M7.7b gate code, included unchanged (ml/scripts/m77b_select.jl, SHA-256
# 51aa57040f6f394a59a622a82779aa644b569125d6c6d30c91dd028f9cc6af1d).
#
# Revision, approved by the maintainer after M7.7b and M7.7c:
#
#   G1 (offline alone <= 35% CER on PluColl valid, <= 10% on tablet) is
#   REPORTED ONLY. It no longer gates. Fusion is what ships, and G2 measures
#   fusion directly; G1 was a proxy meant to stop early on a reader too weak
#   to help. Two pilots with different recipes both read real words at
#   38.4-38.6% alone and both improved fused real-word CER by 1.7-2.7 points,
#   so G1 does not move with 2,310 real words at this model size and does
#   not predict the fusion gain. It is kept as a reported measure rather than
#   dropped, so that a later regression of the offline reader stays visible.
#
#   Acceptance: G2a AND G2b must BOTH hold on EACH of the three seeds (not on
#   their mean). Before, either sufficed on one seed. Per seed, at N = 4 on
#   PluColl valid/en, with that seed's λ from the frozen M7.7 grid:
#     G2a  union oracle >= online oracle + 2.0 points;
#     G2b  fused CER <= online CER - 0.5 point, and on each of the six
#          synthetic views fused CER <= online CER + 0.1 point.
#   Each seed rather than the mean: what ships is one checkpoint, so every
#   seed the recipe produces must help, and a mean can hide a bad seed.
#
# Decision: "test" if every seed passes G2a and G2b; then decode the test
# split once per seed with its validation λ and run the private check
# locally (aggregates only). Otherwise "stop": no test decoding, no private
# check.
include("m77b_select.jl")

const SEEDS = ["7", "17", "27"]

function seed_result(dir)
    r = gates(dir)
    p = r.stats["plucoll:valid/en"]
    return (; r.selection, plucoll = p, g1_reported = r.g1, G1_reported = r.G1,
            g2a = r.g2a, g2b = r.g2b, synthetic_cer_change = r.synthetic_cer_change,
            accept = r.g2a && r.g2b)
end

function decide(root; seeds = SEEDS)
    per_seed = Dict(s => seed_result(joinpath(root, s)) for s in seeds)
    accept = all(per_seed[s].accept for s in seeds)
    mean(f) = sum(f(per_seed[s]) for s in seeds) / length(seeds)
    summary = (; offline_cer = mean(r -> r.plucoll.offline_cer),
               online_cer = mean(r -> r.plucoll.online_cer),
               fused_cer = mean(r -> r.plucoll.fused_cer),
               oracle_gain = mean(r -> r.plucoll.union_oracle - r.plucoll.online_oracle))
    return (; seeds, per_seed, mean_plucoll = summary, accept,
            decision = accept ? "test" : "stop",
            rule_sha256 = bytes2hex(open(SHA.sha256, @__FILE__)),
            base_rule_sha256 = bytes2hex(open(SHA.sha256, joinpath(@__DIR__, "m77b_select.jl"))))
end

if abspath(PROGRAM_FILE) == @__FILE__
    length(ARGS) == 2 || error("usage: m77d_select.jl VALID_ROOT OUT.json")
    isfile(ARGS[2]) && error("refusing to overwrite $(ARGS[2])")
    result = decide(ARGS[1])
    write(ARGS[2], JSON.json(result, 2))
    for s in result.seeds
        r = result.per_seed[s]
        println("seed $s: G2a=$(r.g2a) G2b=$(r.g2b) accept=$(r.accept) (G1 reported: $(r.G1_reported))")
    end
    println("decision=", result.decision)
end
