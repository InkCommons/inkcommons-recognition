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
    # Amendment 1 dropped U: the arms of the rule without it.
    a1 = only(a for a in rule["amendments"]["list"] if a["id"] == 1)
    @test a1["drops_arms"] == ["U"]
    @test sort(setdiff([["C", "SA", "I"]; collect(keys(rule["arms"]["conditional"]))], a1["drops_arms"])) == sort(M213_ARMS)
    @test [m213_recipe(a) for a in M213_ARMS] == ["C", "SA", "SA", "C", "SA", "SA"]
    @test [m213_start(a) for a in M213_ARMS] == ["m29", "m29", "isa", "m29", "m29", "isa"]
    @test [m213_pool(a) for a in M213_ARMS] == ["control", "control", "control", "docs", "docs", "docs"]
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

# A three-document split (fr, en, en), four strokes per page: line 0 has
# words of strokes [0] and [1, 2]; stroke 3 crosses out its second word on
# the French page and underlines its first on the English ones; line 1 is
# empty.
function documents_fixture(root)
    manifest = Dict{String,Any}("kind" => "documents", "splits" => Dict{String,Any}())
    for split in ("valid", "test")
        rows = String[]
        for (k, language) in enumerate(("fr", "en", "en"))
            id = "$split-0000$k"
            traces = join(("<trace xml:id=\"t$s\">$s 0 $(10s) 0.5, $s.5 1 $(10s+5) 0.5</trace>" for s in 0:3), "\n")
            ink = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<ink xmlns=\"http://www.w3.org/2003/InkML\"><context><traceFormat><channel name=\"X\" type=\"decimal\"/><channel name=\"Y\" type=\"decimal\"/><channel name=\"T\" type=\"decimal\" units=\"ms\"/><channel name=\"F\" type=\"decimal\"/></traceFormat></context>\n$traces\n</ink>\n"
            drawings = language == "fr" ? [Dict("kind" => "crossing-out", "targets" => [[0, 1]], "strokes" => [3])] :
                       [Dict("kind" => "underline", "targets" => [[0, 0]], "strokes" => [3])]
            truth = Dict("version" => 1, "id" => id, "split" => split, "language" => language, "drawings" => drawings,
                         "lines" => [Dict("text" => "un &a", "words" => [[0], [1, 2]]),
                                     Dict("text" => "", "words" => [])])
            mkpath(joinpath(root, split))
            write(joinpath(root, split, "$id.inkml"), ink)
            write(joinpath(root, split, "$id.truth.json"), JSON.json(truth))
            push!(rows, JSON.json(Dict("id" => id, "hand" => "h-$split", "writer" => "w$k", "language" => language,
                                       "inkml" => "$split/$id.inkml", "inkml_sha256" => digest(joinpath(root, split, "$id.inkml")),
                                       "truth" => "$split/$id.truth.json",
                                       "truth_sha256" => digest(joinpath(root, split, "$id.truth.json")))))
        end
        write(joinpath(root, split, "index.jsonl"), join(rows .* "\n"))
        manifest["splits"][split] = Dict("index_sha256" => digest(joinpath(root, split, "index.jsonl")))
    end
    write(joinpath(root, "manifest.json"), JSON.json(manifest))
    return root
end

@testset "M2.13 documents views (amendment 1)" begin
    mktempdir() do dir
        docs = documents_fixture(joinpath(dir, "docs"))
        fr = JSON.parsefile(joinpath(docs, "valid", "valid-00001.truth.json"))
        en = JSON.parsefile(joinpath(docs, "valid", "valid-00002.truth.json"))
        # The reading drops the crossed-out word; the ink keeps its strokes and the mark's.
        @test truth_reading(fr, 0) == "un" && truth_reading(en, 0) == "un &a"
        @test truth_line_strokes(fr, 0) == [0, 1, 2, 3] && truth_line_strokes(en, 0) == [0, 1, 2, 3]
        @test truth_line_strokes(fr, 1) == Int[]
        texts = joinpath(ROOT, "data", "texts.toml")
        dropped = joinpath(dir, "dropped.txt")
        write(dropped, "valid-00003-00\n")
        v = joinpath(dir, "v")
        info = docview(docs, "valid", texts, v; dropped)
        @test info.lines == 2 && info.counts == Dict("valid/fr" => 1, "valid/en" => 1)
        @test info.left_out == Dict("lines" => 6, "filter_dropped" => 1, "empty" => 3)
        @test info.hands == Dict("h-valid" => "valid") && info.texts_sha256 == digest(texts)
        rows = [JSON.parse(l) for l in eachline(joinpath(v, "valid", "en", "index.jsonl"))]
        @test only(rows)["path"] == "valid/en/valid-00002-00.inkml" && only(rows)["unit"] == "line"
        xml = read(joinpath(v, "valid", "fr", "valid-00001-00.inkml"), String)
        @test occursin("<annotation type=\"truth\">un</annotation>", xml) && length(line_ink(xml).offsets) == 5
        @test occursin("un &amp;a", read(joinpath(v, "valid", "en", "valid-00002-00.inkml"), String))
        @test JSON.parsefile(joinpath(v, "manifest.json"))["counts"]["valid/fr"] == 1
        # Test: every line, never filtered; valid: only with the filter's dropped lines.
        @test docview(docs, "test", texts, joinpath(dir, "t")).lines == 3
        @test_throws ErrorException docview(docs, "test", texts, joinpath(dir, "t2"); dropped)
        @test_throws ErrorException docview(docs, "valid", texts, joinpath(dir, "v2"))
        @test_throws ErrorException docview(docs, "valid", texts, v; dropped)
        write(dropped, "valid-00009-00\n")
        @test_throws ErrorException docview(docs, "valid", texts, joinpath(dir, "v3"); dropped)
        write(joinpath(docs, "valid", "valid-00001.truth.json"), "{}")
        @test_throws ErrorException docview(docs, "valid", texts, joinpath(dir, "v4"); dropped)
    end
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
const ALL = ["C", "SA", "I", "D", "D-SA", "I-D"]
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
    # Without documents: arms C, SA, I only.
    nd = pick(Dict("base" => 20, "C" => 14, "SA" => 8, "I" => 8); arms = ["C", "SA", "I"])
    @test nd.winner == "SA" && length(nd.arms) == 2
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

@testset "M2.13 documents CER (amendment 1, reported only)" begin
    mktempdir() do dir
        for (label, hyp) in (("base", "abcx"), ("D", "abcd")), lang in ("fr", "en")
            d = mkpath(joinpath(dir, label, "7", lang))
            write(joinpath(d, "refs.tsv"), "1\tabcd\n")
            write(joinpath(d, "hyps.tsv"), "1\t$hyp\n")
        end
        @test documents_cer(dir, ["base", "D", "SA"], ["7"]) == Dict("base" => 25.0, "D" => 0.0)
        @test isnothing(documents_cer(joinpath(dir, "none"), ["base"], ["7"]))
    end
end

@testset "M2.13 grade waits for the latency budget" begin
    ok = Dict("1_cer" => true, "2_writers" => true, "3_dutch" => true, "4_sessions" => true, "5_guards" => true)
    rel = Dict("cer" => true, "wer" => false)
    @test m213_grade(ok, rel, nothing) == "latency pending"
    @test m213_grade(ok, rel, true) == "improvement" && m213_grade(ok, rel, false) == "none"
    @test m213_grade(ok, Dict("cer" => true, "wer" => true), true) == "release"
    # A reading that misses a condition is "none" whatever the budget.
    @test m213_grade(merge(ok, Dict("3_dutch" => false)), rel, nothing) == "none"
end
end
