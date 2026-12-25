# M2.13: the training driver's arms and draws, the document-line pool
# rules, and the decision rule, on synthetic fixtures only.
module M213Tests
using Test
include("../scripts/m2_13.jl")

@testset "M2.13 arms, starts and draws" begin
    rule = TOML.parsefile(M213_RULE)
    @test rule["status"]["state"] == "accepted"
    # The driver follows the rule.
    t = rule["training"]
    @test t["seeds"] == [7, 17, 27] && t["epochs"] == 6 && t["samples_per_epoch"] == 9003
    @test t["plucoll_per_epoch"] == M211_REAL && t["extra_per_epoch"] == M213_EXTRA
    @test t["real_epoch_offset"] == M213_REAL_EPOCH_OFFSET
    @test rule["documents"]["min_lines"] == MIN_DOC_LINES && rule["documents"]["max_language_share"] == MAX_LANGUAGE_SHARE
    @test sort(collect(keys(rule["arms"]))) == sort(["C", "SA", "I", "conditional"])
    @test sort([["C", "SA", "I"]; collect(keys(rule["arms"]["conditional"]))]) == sort(M213_ARMS)
    @test [m213_recipe(a) for a in M213_ARMS] == ["C", "SA", "SA", "C", "C", "SA", "SA"]
    @test [m213_start(a) for a in M213_ARMS] == ["m29", "m29", "isa", "m29", "m29", "m29", "isa"]
    @test [m213_pool(a) for a in M213_ARMS] == ["control", "control", "control", "docs_u", "docs", "docs", "docs"]
    @test m213_rule_start("C", 27) == "a9fca0f86f48871a" && m213_rule_start("I", 7) == "4230559d76b9bf59"
    @test m213_rule_start("I-D", 17) == m213_rule_start("I", 17) != m213_rule_start("D", 17)
    # The same ids for every arm of a pool, fresh per epoch and seed, and not M2.12's draws.
    ids = collect(1:3000)
    e = m213_extra_ids(ids, 7, 1, "control")
    @test length(e) == M213_EXTRA && allunique(e) && e == m213_extra_ids(ids, 7, 1, "control")
    @test e != m213_extra_ids(ids, 7, 2, "control") && e != m213_extra_ids(ids, 17, 1, "control")
    @test e != extra_ids(ids, 7, 1)
    @test M211_REAL + 4383 + M213_EXTRA == 9003
end

@testset "M2.13 document lines" begin
    classes = Dict(c => i for (i, c) in enumerate("abcdefghijklmnopqrstuvwxyz é'."))
    excluded = Set(["ox"])
    held = Set(["a held line"])
    @test line_verdict("une idée.", classes, excluded, held) == :kept
    @test line_verdict("", classes, excluded, held) == :empty
    @test line_verdict("x = 3", classes, excluded, held) == :alphabet
    @test line_verdict("the ox is here", classes, excluded, held) == :nluk
    @test line_verdict("a  held line", classes, excluded, held) == :held_out
    # Either language at most 80 %: 90 French and 10 English keep 40 French.
    rows = [[(; id = "f$i", language = "fr") for i in 1:90]; [(; id = "e$i", language = "en") for i in 1:10]]
    kept, dropped = cap_languages(rows, 0.8)
    @test dropped == 50 && count(r -> r.language == "fr", kept) == 40 && count(r -> r.language == "en", kept) == 10
    @test cap_languages(kept, 0.8)[2] == 0
    @test cap_languages(rows, 0.8)[1] == kept
    @test cap_languages([r for r in rows if r.language == "fr"], 0.8)[1] == []
    # Plain line InkML: points and offsets as read_inkml returns them.
    ink = line_ink("<ink><trace xml:id=\"t0\">1 2 0 0.1, 3 4 8 0.1</trace><trace>5 6 9 0</trace></ink>")
    @test ink.xy == Float32[1 3 5; 2 4 6] && ink.offsets == UInt32[0, 2, 3]
    @test_throws ErrorException line_ink("<ink></ink>")
end
end

module M213SelectTests
using Test
include("../scripts/m2_13_select.jl")

const IDS = string.(1:40)
reading(k) = (; ce = [i <= k ? 1 : 0 for i in 1:40], cn = fill(5, 40), we = [i <= k ? 1 : 0 for i in 1:40],
              wn = fill(1, 40))
dev(errs) = Dict((l, s) => reading(get(errs, "$l/$s", errs[l])) for l in keys(errs) if !occursin('/', l)
                 for s in M213_SEEDS)
function rows(labels; worse = Dict{String,Int}())
    r = Dict{Tuple,Tuple{Int,Int}}()
    for l in labels, s in M213_SEEDS
        m = "$l/$s"
        bump = get(worse, l, 0)
        for lang in ("fr", "en")
            for (set, order) in NEW_VIEWS
                r[(m, "m29", set, order, lang)] = (100 + bump, 1000)
            end
            for v in M28_VARIANTS
                r[(m, "robust", v, MODE, lang)] = (150, 1000)
            end
            r[(m, "tablet", "native", MODE, lang)] = (20, 1000)
            r[(m, "special", "native", MODE, lang)] = (50, 1000)
        end
        r[(m, "numeric", "all", "all")] = (30, 1000)
    end
    return r
end
const ALL = ["C", "SA", "I", "U", "D", "D-SA", "I-D"]
function pick(errs; arms = ALL, worse = Dict{String,Int}(), sch = Dict{String,Int}())
    labels = ["base"; arms]
    school = Dict(l => (20 + get(sch, l, 0)) // 1000 for l in labels)
    return m213_select(dev(errs), rows(labels; worse), IDS, school, arms)
end
errs(base, c; kw...) = merge(Dict("base" => base, (a => c for a in ALL)...), Dict(string(k) => v for (k, v) in kw))

@testset "M2.13 selection rule" begin
    # Five comparisons with documents, two without; Bonferroni accordingly.
    @test m213_comparisons(ALL)[2] ≈ 0.99 && length(m213_comparisons(ALL)[1]) == 5
    @test m213_comparisons(["C", "SA", "I"])[1] == ["SA" => "C", "I" => "SA"] && m213_comparisons(["C", "SA", "I"])[2] ≈ 0.975
    # Nothing beats base: no candidate.
    @test pick(errs(14, 14)).winner == "none"
    # C beats base by 3 points, no arm beats its control: the fallback C.
    fb = pick(errs(20, 14))
    @test fb.winner == "C" && occursin("fallback", fb.note)
    # SA: 3 points over C and 6 over base.
    sa = pick(errs(20, 14; SA = 8, I = 8, var"D-SA" = 8, var"I-D" = 8))
    @test sa.winner == "SA" && only(r for r in sa.arms if r.arm == "SA").qualifies
    # I is compared with SA, not with C: equal to SA, it does not qualify.
    @test !only(r for r in sa.arms if r.arm == "I").qualifies
    # I better than SA by 6 points: I wins (a narrow gain would not clear the 99 % interval).
    @test pick(errs(30, 24; SA = 16, I = 4, var"D-SA" = 16, var"I-D" = 4)).winner == "I"
    # D alone beats its control: D wins.
    @test pick(errs(30, 20; D = 10, SA = 20, I = 20, var"D-SA" = 20, var"I-D" = 20)).winner == "D"
    # SA and D tie: fewer changes first, SA before D.
    t = pick(errs(30, 20; D = 10, SA = 10, I = 10, var"D-SA" = 10, var"I-D" = 10))
    @test t.winner == "SA"
    # U is the control of the filter only: never a candidate, D vs U reported.
    u = pick(errs(30, 20; U = 2, D = 10))
    @test u.winner == "D" && u.filter_effect.gain == -4
    # Without documents: arms C, SA, I only.
    nd = pick(Dict("base" => 20, "C" => 14, "SA" => 8, "I" => 8); arms = ["C", "SA", "I"])
    @test nd.winner == "SA" && length(nd.arms) == 2 && isnothing(nd.filter_effect)
    # Guards against base: 0.6 point worse on the six views disqualifies.
    @test pick(errs(20, 14; SA = 8); worse = Dict("SA" => 5)).winner == "SA"
    @test pick(errs(20, 14; SA = 8); worse = Dict("SA" => 6)).winner == "C"
    @test pick(errs(20, 14; SA = 8); sch = Dict("SA" => 6)).winner == "C"
end

function cross(dir, wrong_ref, wrong_cand)
    ids, hand, session, truth = String[], String[], String[], String[]
    for w in 1:3, s in 1:5, k in 1:4
        push!(ids, "$(length(ids))"); push!(hand, "h$w"); push!(session, "$s"); push!(truth, "word$k")
    end
    write(joinpath(dir, "writers.tsv"), join(("$i\t$h\n" for (i, h) in zip(ids, hand))))
    write(joinpath(dir, "sessions.tsv"), join(("$i\t$s\n" for (i, s) in zip(ids, session))))
    write(joinpath(dir, "strata.tsv"), "word1\ttrain\nword2\ttrain\nword3\tvalid\nword4\tvalid\n")
    for (label, wrong) in (("m2.9", wrong_ref), ("candidate", wrong_cand))
        d = mkpath(joinpath(dir, label, "en"))
        write(joinpath(d, "refs.tsv"), join(("$i\t$t\n" for (i, t) in zip(ids, truth))))
        hyp(j) = wrong(parse(Int, session[j]), parse(Int, truth[j][5:end])) ? "x" * truth[j][2:end] : truth[j]
        write(joinpath(d, "hyps.tsv"), join(("$(ids[j])\t$(hyp(j))\n" for j in eachindex(ids))))
    end
end

@testset "M2.13 test-cross against M2.9" begin
    mktempdir() do dir
        # M2.9 misreads words 1 and 3 everywhere, the candidate none.
        cross(dir, (s, k) -> k in (1, 3), (s, k) -> false)
        t = test_cross(dir)
        @test t.words == 60 && t.cer_gain == 10 && t.cer_interval[1] > 0
        @test t.stratum_gain == Dict("train" => 10.0, "valid" => 10.0)
        @test sort(collect(keys(t.session_gain))) == string.(1:5)
    end
    mktempdir() do dir
        # Known words only improve: the valid stratum has no gain.
        cross(dir, (s, k) -> k in (1, 3), (s, k) -> k == 3)
        t = test_cross(dir)
        @test t.stratum_gain["valid"] == 0 && t.stratum_gain["train"] == 10
    end
    @test M213_IMPROVEMENT.cer == 3 // 2 && M213_IMPROVEMENT.dutch == 3 // 2
end
end
