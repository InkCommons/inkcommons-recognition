using InkCommonsML
using Test

@testset "CTC greedy decoding" begin
    alphabet = ['_', 'é', 't']
    # Frames: é é _ t t _ é  →  "été"
    best = [2, 2, 1, 3, 3, 1, 2]
    scores = zeros(3, length(best))
    for (frame, class) in enumerate(best)
        scores[class, frame] = 1.0
    end
    @test ctc_greedy_decode(scores, alphabet) == "été"
    @test ctc_greedy_decode(zeros(3, 0), alphabet) == ""
    @test_throws DimensionMismatch ctc_greedy_decode(zeros(2, 1), alphabet)
end

@testset "Recognition result v1" begin
    span = InkCommonsML.Span(InkCommonsML.character, (start = 3, stop = 4), [InkCommonsML.InkRange(1, 0, 5)])
    candidate = InkCommonsML.Candidate("hi 𝓐", 0.75, [span])
    model = InkCommonsML.Model("example/cursive", "1.2.0")
    result = InkCommonsML.Recognition(InkCommonsML.RESULT_VERSION, true, "en", model, [candidate])
    @test result.version == 1
    chars = only(only(result.candidates).spans).chars
    @test collect(candidate.text)[(chars.start + 1):chars.stop] == ['𝓐']
end

include("result_v2.jl")
include("math_result.jl")

@testset "InkML annotation profile v1" begin
    span = InkCommonsML.Span(InkCommonsML.character, (start = 0, stop = 1), [InkCommonsML.InkRange(1, 0, 1)])
    payload = InkCommonsML.InkMLPayload(InkCommonsML.INKML_PROFILE_VERSION, [nothing, "dot"], [span], nothing)
    profile = InkCommonsML.InkMLProfile("i", "synthetic", nothing, typemax(UInt64), "fr", payload)
    @test profile.payload.version == 1
    @test isnothing(profile.payload.recognition)
    stroke = only(only(payload.truth_spans).ink).stroke
    @test profile.payload.trace_ids[stroke + 1] == "dot"
    @test isnothing(profile.direction)
    for token in InkCommonsML.INKML_DIRECTIONS
        directed = InkCommonsML.InkMLProfile("i", "synthetic", nothing, nothing, "ar", token, payload)
        @test directed.direction == token
        @test directed.payload === payload
    end
    @test InkCommonsML.INKML_DIRECTIONS == ("ltr", "rtl", "vertical-rl", "vertical-lr")
    for bad in ("", " ltr", "LTR", "ttb", "vertical")
        @test_throws ArgumentError InkCommonsML.InkMLProfile("i", nothing, nothing, nothing, "fr", bad, payload)
    end
    @test profile.groups == InkCommonsML.InkMLGroup[]
end

@testset "InkML annotation profile v2 groups" begin
    Group = InkCommonsML.InkMLGroup
    value = InkCommonsML.inkml_group_value
    v1 = InkCommonsML.InkMLPayload(InkCommonsML.INKML_PROFILE_VERSION, [], [], nothing)
    v2 = InkCommonsML.InkMLPayload(InkCommonsML.INKML_GROUP_VERSION, [], [], nothing)
    @test InkCommonsML.INKML_PROFILE_VERSIONS == (1, 2)
    outer = Group("outer", (start = 1, stop = 4), "bc", "fa", "rtl", nothing)
    inner = Group(nothing, (start = 2, stop = 3), nothing, nothing, "vertical-lr", "second")
    groups = [outer, inner]
    profile = InkCommonsML.InkMLProfile("abcd", "first", nothing, nothing, "en", "ltr", v2, groups)
    @test profile.groups == groups
    effective(s) = (value(groups, :truth, s, profile.truth), value(groups, :language, s, profile.language),
                    value(groups, :direction, s, profile.direction), value(groups, :source, s, profile.source))
    @test effective(0) == ("abcd", "en", "ltr", "first")
    @test effective(1) == ("bc", "fa", "rtl", "first")
    @test effective(2) == ("bc", "fa", "vertical-lr", "second")
    @test effective(3) == effective(1)
    @test effective(4) == effective(0)
    @test_throws ArgumentError value(groups, :hand, 0, nothing)
    # Groups need v2, a trace, a value and valid tokens.
    @test_throws ArgumentError InkCommonsML.InkMLProfile("a", nothing, nothing, nothing, "en", nothing, v1, groups)
    bad_version = InkCommonsML.InkMLPayload(UInt32(3), [], [], nothing)
    @test_throws ArgumentError InkCommonsML.InkMLProfile("a", nothing, nothing, nothing, "en", nothing, bad_version)
    @test_throws ArgumentError Group(nothing, (start = 2, stop = 2), "a", nothing, nothing, nothing)
    @test_throws ArgumentError Group("g", (start = 0, stop = 1), nothing, nothing, nothing, nothing)
    @test_throws ArgumentError Group(nothing, (start = 0, stop = 1), nothing, nothing, "RTL", nothing)
end

@testset "Rust preprocessing via ccall" begin
    library = InkCommonsML.preprocess_library()
    if !isfile(library) && get(ENV, "INKCOMMONS_REQUIRE_PREPROCESS", "0") != "1"
        @info "Skipping ccall tests. Build with cargo build -p inkcommons-preprocess-ffi --release" library
        @test_skip isfile(library)
    else
        xy = [1 1 4; 1 3 2]
        config = FeatureConfig(step = 0.5)
        line = preprocess(xy, [0, 0, 2, 2, 3]; config)
        @test line.features == Float32[0 0   0    1.5
                                      0 0.5 0.5 -0.5
                                      1 0   0    1]
        @test line.index_map == UInt32[1 1 1 3; 0 0 1 0]
        @test xy == [1 1 4; 1 3 2]

        flat = preprocess(Float32[1 10; 7 7], UInt32[0, 2])
        @test size(flat.features) == (3, 21)
        @test flat.features[:, 2:end] ≈ repeat(Float32[0.05, 0, 0], 1, 20)
        @test flat.index_map[2, :] == [zeros(Int, 11); ones(Int, 10)]

        corrected = preprocess([0 1 5; 0 2.25 3.25], [0, 3];
            config = FeatureConfig(step = 1, baseline = 0.25, slant = 0.5))
        @test corrected.features == Float32[0 0 1 1; 0 1 0 0; 1 0 0 0]
        @test corrected.index_map == UInt32[0 0 0 0; 0 1 1 2]

        empty = preprocess(zeros(2, 0), [0])
        @test size(empty.features) == (3, 0)
        @test size(empty.index_map) == (2, 0)
        @test_throws DimensionMismatch preprocess(zeros(3, 1), [0, 1])
        for offsets in (Int[], [1, 3], [0, 2], [0, 4], [0, 2, 1, 3])
            @test_throws ArgumentError preprocess(xy, offsets)
        end
        for invalid in (FeatureConfig(version = 0), FeatureConfig(step = 0),
                        FeatureConfig(step = 1f-20), FeatureConfig(slant = NaN))
            @test_throws ArgumentError preprocess(xy, [0, 3]; config = invalid)
        end
        @test_throws ArgumentError preprocess([0 Inf; 0 1], [0, 2])

        # Two bodies, then a late accent over the first one.
        late = Float32[0 0.5 1 2 2.5 3 0.6 0.4; 1 0 1 1 0 1 -0.5 -0.2]
        pieces = mark_order(late, [0, 3, 6, 8])
        @test pieces == UInt32[0 2 1; 0 0 0; 3 2 3]
        @test mark_order(late, [0, 3, 6, 8]; mode = :off) == UInt32[0 1 2; 0 0 0; 3 3 2]
        moved, starts = reorder_ink(late, [0, 3, 6, 8], pieces)
        @test starts == [0, 3, 5, 8]
        @test moved == late[:, [1, 2, 3, 7, 8, 4, 5, 6]]
        @test_throws ArgumentError mark_order(late, [0, 3, 6, 8]; mode = :on)
    end
end

include("model.jl")
include("export.jl")
include("offline.jl")
include("m77b.jl")
include("teacher_pilot.jl")
include("teacher_filter.jl")
include("dataset_hub.jl")
include("training.jl")
include("writer_finetune.jl")
include("symbols.jl")
include("stroke_model.jl")
include("latex_lm.jl")

module GapTests
using Test
include("../scripts/retention.jl")

@testset "Retention replay" begin
    groups = Dict(i => (isodd(i) ? "fr" : "en", i <= 2400 ? "line" : "word")
                  for i in 1:3600)
    draw = shuffle!(Xoshiro(7), [(; id=i) for i in 1:3600])
    grid = Dict(RETENTION_GRID)
    subset(name) = replay_subset(draw, groups, grid[name])
    @test subset("lighter") == draw[1:1155]
    @test issubset(subset("lines"), subset("half"))
    @test issubset(subset("half"), subset("twothirds"))
    @test isempty(intersect(subset("words"), subset("lines")))
    for (name, n, fr, unit) in [("words",1155,578,"word"), ("lines",1155,578,"line"),
                                ("half",1732,866,"line"), ("twothirds",2310,1155,"line"),
                                ("french",1155,770,"line")]
        replay = subset(name)
        @test allunique(replay) && length(replay) == n
        @test count(s -> groups[s.id] == ("fr",unit), replay) == fr
        @test count(s -> groups[s.id] == ("en",unit), replay) == n-fr
    end
end

@testset "Full model spelling audit" begin
    excluded = Set(["hold"])
    @test audit_text(["holder", "éhold", "holdé"], excluded) == 0
    @test_throws ErrorException audit_text(["A HOLD-up!"], excluded)
    mktempdir() do dir
        languages = Dict()
        for lang in LANGUAGES
            lex = joinpath(dir, "$lang.lex")
            lm = joinpath(dir, "$lang-4.lm")
            write(lex, "holder\n")
            write(lm, "fixture")
            languages[lang] = Dict("lexicon_sha256" => digest(lex),
                                   "lm_sha256" => Dict("4" => digest(lm)))
        end
        manifest = joinpath(dir, "run.json")
        record() = write(manifest, JSON.json((; split="train", texts_sha256="fixture",
                                             filter=(; sha256=NLUK_SHA), languages)))
        record()
        @test check_lm(dir, excluded, "fixture") == digest(manifest)
        @test_throws ErrorException check_lm(dir, excluded, "other")
        write(joinpath(dir, "en-4.lm"), "changed")
        @test_throws ErrorException check_lm(dir, excluded, "fixture")
        write(joinpath(dir, "en-4.lm"), "fixture")
        lex = joinpath(dir, "fr.lex")
        write(lex, "HOLD-up\n")
        languages["fr"]["lexicon_sha256"] = digest(lex)
        record()
        @test_throws ErrorException check_lm(dir, excluded, "fixture")
    end
end

@testset "Isolated word eligibility and nested adaptation" begin
    excluded = Set(["hold"])
    @test eligible("ok", excluded)
    @test !any(w -> eligible(w, excluded), ["hold", "Hold", "hold!", "a hold", "", "é"])
    @test_throws ErrorException exclusions(@__FILE__)
    samples = [(; id=i, truth=word) for (i,word) in enumerate(repeat(["a", "b", "c"], 2))]
    writers = repeat(["left", "right"]; inner=3)
    order = balanced_order(samples, writers, 7)
    @test order == balanced_order(samples, writers, 7)
    @test sort(getfield.(order, :id)) == 1:6
    @test Set(s.truth for s in order[1:3]) == Set(["a", "b", "c"])
    @test length(unique(writers[s.id] for s in order[1:3])) == 2
    @test_throws ErrorException balanced_order(samples[1:5], writers[1:5], 7)
    words = Set(string(i) for i in 1:210)
    ranked = [(; truth=w) for w in sort!(collect(words); by=w -> SHA.sha256("1729:$w"))]
    @test check_pools(ranked[1:70], ranked[71:105], words)
    @test_throws ErrorException check_pools(ranked[1:70], ranked[72:106], words)
end

@testset "Contact and lift statistics" begin
    xml = """<trace xml:id="t0">0 0 0 0, 0 1 10 1</trace><trace>1 1 120, 1 0 130</trace>"""
    @test ticks(xml) == [0, 10, 120, 130]
    if isfile(InkCommonsML.preprocess_library())
        doc = (; truth="ab", offsets=[0,2,4], xy=Float32[0 0 1 1; 0 1 1 0])
        m = measures(doc, ticks(xml), FeatureConfig(step=0.5f0), true)
        @test m.strokes == 2 && m.frames == 3 && m.width == 0.5
        @test m.interval == 10 && m.speed == 100 && m.gap == 110
        @test m.spacing == 0.5 && m.jump == 1 && m.lifts == 0.5 && m.backward == 0
        @test doc.xy[2,2] == 1
    end
end
end

module WriterTests
using Test
include("../scripts/writer.jl")

@testset "Writer adaptation uses disjoint prompts and resets the preview" begin
    words = [Sample(i, string(i), Float32[0 1 1; 0 0 0; 1 0 0], [1]) for i in 1:10]
    folds = writer_folds(words, 7)
    @test folds == writer_folds(words, 7)
    @test all(isempty(intersect(train, query)) for (train, query) in folds)
    @test sort([s.id for (_,query) in folds for s in query]) == 1:10
    @test_throws ErrorException writer_folds(fill(words[1], 10), 7)
    base = CtcModel(3; hidden=2, seed=7)
    initial = deepcopy(Flux.trainables(base))
    rows = writer_curve(base, words, ['a','b','_'], 7, [1,2]; other=reverse(words))
    @test length(rows) == 10 * (1 + 2 * (length(ARMS) + 4))
    @test allunique((r.arm,r.n,r.id) for r in rows)
    @test initial == Flux.trainables(base)
end
end

module M26bTests
using Test
include("../scripts/m26b.jl")

@testset "M2.6b mark orders and special-word audit" begin
    entries = [(; id) for id in 1:9]
    shares = order_shares(entries, (1 / 3, 1 / 3), 7, 0)
    @test shares == order_shares(entries, (1 / 3, 1 / 3), 7, 0)
    @test count(==(:school), values(shares)) == 3 && count(==(:letter), values(shares)) == 3
    @test isempty(order_shares(entries, (0.0, 0.0), 7, 0))
    if isfile(InkCommonsML.preprocess_library())
        # Body « ab » cut after a, the accent of a (stroke 1) inserted there.
        xy = Float32[0 1 2 3 0.5 0.6; 1 0 1 0 -0.5 -0.3]
        offsets = [0, 4, 6]
        letter = UInt32[0 1 0; 0 0 2; 2 2 4]
        orders = Dict(:letter => Dict(5 => letter))
        moved, starts = arranger(orders, Dict(5 => :letter), :off)((; id = 5), xy, offsets)
        @test starts == [0, 2, 4, 6] && moved == xy[:, [1, 2, 5, 6, 3, 4]]
        same, _ = arranger(orders, Dict{Int,Symbol}(), :off)((; id = 5), xy, offsets)
        @test same == xy
    end
    @test close_forms("Écoles") == ["ecoles", "ecol", "ecole"]
    @test close_forms("CŒUR") == ["coeur"]
    labels = [(; truth = t) for t in ("Forêt", "GARÇON", "Ève Arbre")]
    @test audit_special(labels, ["Le chêne."], ["hold"]) == 0
    @test_throws ErrorException audit_special(labels, ["Les forêts."], String[])
    @test_throws ErrorException audit_special(labels, ["arbres"], String[])
    @test_throws ErrorException audit_special([(; truth = "D'Holder")], String[], ["holder"])
end
end

module M27bTests
using Test
include("../scripts/m27b.jl")

@testset "M2.7b alphabet extension and silent warm start" begin
    old = ['a', 'c', 'é']
    new = extended_alphabet(old, ['b', '×'])
    @test new == ['a', 'b', 'c', '×', 'é'] # × is U+00D7, é U+00E9
    @test_throws ErrorException extended_alphabet(old, ['c'])
    @test_throws ErrorException extended_alphabet(['c', 'a'], ['b'])
    base = CtcModel(length(old) + 1; layers = 2, hidden = 4, seed = 7)
    base.head.bias .= Float32[0.5, -0.25, 0.1, 2]
    model = widen(base, old, new)
    W, b = model.head.weight, model.head.bias
    @test size(W) == (6, 8) && length(b) == 6
    # Rows move by scalar: c was row 2, is row 3; the blank stays last.
    for (i, j) in ((1, 1), (2, 3), (3, 5), (4, 6))
        @test W[j, :] == base.head.weight[i, :] && b[j] == base.head.bias[i]
    end
    for j in (2, 4)
        @test all(iszero, W[j, :]) && b[j] == -1.25f0
    end
    @test Flux.trainables(model.encoder) == Flux.trainables(base.encoder)
    @test model.encoder !== base.encoder
    @test_throws ErrorException widen(base, old, ['a', 'b'])
    @test_throws ErrorException widen(base, ['a', 'c'], new)
    rng = Xoshiro(3)
    samples = [Sample(i, "", randn(rng, Float32, 3, 12), Int[]) for i in 1:8]
    @test identity_changes(base, model, samples, old, new) == 0
    @test readings(model, samples, new) == readings(base, samples, old)
    # A new class that wins somewhere is a change.
    loud = widen(base, old, new)
    loud.head.bias[2] = 100
    @test identity_changes(base, loud, samples, old, new) == length(samples)
end

@testset "M2.7b numeric share, draws and audit" begin
    @test numeric_counts(3465, 1 / 4) == (578, 577)
    @test numeric_counts(3765, 1 / 4) == (628, 627)
    pool = [(; id, truth = string(id)) for id in 1:40]
    language(s) = isodd(s.id) ? "fr" : "en"
    picked = draw(pool, language, (3, 2), Xoshiro(9))
    @test picked == draw(pool, language, (3, 2), Xoshiro(9))
    @test count(s -> language(s) == "fr", picked) == 3 && length(picked) == 5
    @test allunique(picked)
    labels = [(; truth = t) for t in ("x = 12", "7*10", "9 %")]
    @test without_heldout(labels, ["x = 13", "12 kg"]) == labels
    @test without_heldout(labels, ["7 * 10", "9%"]) == labels[1:1]
    @test length(register_prompts(joinpath(ROOT, "data", "texts-numeric-eval.toml"))) == 1800
end
end

module M27bSelectTests
using Test
include("../scripts/m27b_select.jl")

# Synthetic validation rows: per model, prose (edits, chars) and numeric
# digit and overall (edits, chars).
function fixture(; digits = Dict(), special = Dict(), letter = Dict(), real = Dict())
    rows = Dict{Tuple,Tuple{Int,Int}}()
    for arm in [ARMS; "baseline"], s in SEEDS
        m = "$arm/$s"
        for lang in ("fr", "en"), mode in ("strokes", "off")
            rows[(m, "tablet", "native", mode, lang)] = (10, 1000)
            rows[(m, "tablet", "letter", mode, lang)] = (get(letter, m, 10), 1000)
            rows[(m, "special", "native", mode, lang)] = (get(special, arm, 50), 1000)
        end
        for mode in ("strokes", "off")
            rows[(m, "plucoll", "native", mode, "en")] = (get(real, m, 200), 1000)
        end
        d = get(digits, arm, 98)
        for lang in ("all", "fr", "en")
            rows[(m, "numeric", lang, "digits")] = (d, 100)
            rows[(m, "numeric", lang, "all")] = (d + 20, 200)
        end
    end
    return rows
end

@testset "M2.7b decision rule" begin
    none = choose(fixture())
    @test isnothing(none.arm) && isempty(none.eligible) && !none.arm_gates["numeric"]["digits"]
    good = Dict("numeric" => 5, "numeric-special" => 5)
    both = choose(fixture(digits = good, special = Dict("numeric-special" => 20)))
    @test both.eligible == ARMS && both.arm == "numeric-special" && both.seed == "7"
    # Seed 7 adds after-the-letter edits: the pooled arm fails, (a) wins.
    seven = choose(fixture(digits = good, special = Dict("numeric-special" => 20),
                           letter = Dict("numeric-special/7" => 12)))
    @test seven.eligible == ["numeric"] && seven.arm == "numeric"
    @test !seven.arm_gates["numeric-special"]["letter_fr_off"]
    # Seed 17 makes up for it: the arm passes, seed 7 alone does not.
    offset = choose(fixture(digits = good, special = Dict("numeric-special" => 20),
                            letter = Dict("numeric-special/7" => 12, "numeric-special/17" => 8)))
    @test offset.arm == "numeric-special" && offset.seed == "17"
    @test !offset.seed_gates["numeric-special"]["7"]["letter_fr_strokes"]
    # Real English: 1 point is allowed, more is not.
    edge = choose(fixture(digits = Dict("numeric" => 9), real = Dict("numeric/$s" => 210 for s in SEEDS)))
    @test edge.eligible == ["numeric"]
    over = choose(fixture(digits = Dict("numeric" => 9), real = Dict("numeric/$s" => 211 for s in SEEDS)))
    @test isempty(over.eligible)
    @test !choose(fixture(digits = Dict("numeric" => 10))).arm_gates["numeric"]["digits"]
end
end

module M27eSelectTests
using Test
include("../scripts/m27e_select.jl")

@testset "M2.7e numeric decoding rule" begin
    function fixture(; numeric = Dict(), prose = Dict())
        n = Dict(c => (get(numeric, c, 80), 1000) for c in CONFIGS)
        p = Dict((c, k, l) => (get(prose, (c, k, l), 20), 1000) for c in CONFIGS for (k, l) in GUARDS)
        return n, p
    end
    # Nothing better: keep the current setting, even on a tie.
    @test choose(fixture()...).choice == CURRENT
    # A lower numeric CER wins within the guard (one more edit per 1000 is allowed).
    better = choose(fixture(numeric = Dict("lm:-1" => 70),
                            prose = Dict(("lm:-1", "tablet", "fr") => 21))...)
    @test better.choice == "lm:-1"
    # Beyond the guard it is not eligible, whatever its numeric gain.
    worse = choose(fixture(numeric = Dict("nolm" => 50, "lm:-3" => 75),
                           prose = Dict(("nolm", "plucoll", "en") => 22))...)
    @test worse.choice == "lm:-3" && !("nolm" in worse.eligible)
    @test !worse.guards["nolm"]["plucoll/en"]
    # Ties between two non-current settings go to the earlier one.
    @test choose(fixture(numeric = Dict("lm:-4" => 60, "lm:-1.5" => 60))...).choice == "lm:-1.5"
end
end

module M27fSelectTests
using Test
include("../scripts/m27f_select.jl")

@testset "M2.7f symbol LM rule" begin
    @test CONFIGS[1:3] == ["a", "b", "c-o4-w0.2"] && length(CONFIGS) == 17
    function fixture(; views = Dict(), number = Dict())
        rows = Dict{NTuple{3,String},NTuple{2,Int}}()
        for c in CONFIGS
            for v in VIEWS
                rows[(c, v, "all")] = (get(views, (c, v), 100), 1000)
            end
            rows[(c, "number", "all")] = (get(number, c, 10), 1000)
        end
        return rows
    end
    # All equal: keep the current setting.
    @test choose(fixture()).choice == "a"
    # The lowest mean wins.
    r = choose(fixture(views = Dict(("c-o5-w0.35", "expr") => 40, ("b", "math") => 70)))
    @test r.choice == "c-o5-w0.35" && r.scores["c-o5-w0.35"] ≈ 0.08
    # More edits on numbers make a configuration ineligible.
    r = choose(fixture(views = Dict(("c-o5-w0.35", "expr") => 40, ("b", "math") => 70),
                       number = Dict("c-o5-w0.35" => 11)))
    @test r.choice == "b" && !("c-o5-w0.35" in r.eligible)
    # Ties go to the smaller LM, then to no bonus.
    @test choose(fixture(views = Dict(("d-o4-wb0.5", "alnum") => 50, ("c-o6-w0.2", "alnum") => 50))).choice ==
          "d-o4-wb0.5"
    @test choose(fixture(views = Dict(("d-o4-wb0.5", "alnum") => 50, ("c-o4-w0.5", "alnum") => 50))).choice ==
          "c-o4-w0.5"
end
end

module M27gSelectTests
using Test
include("../scripts/m27g_select.jl")

@testset "M2.7g per-type LM rule" begin
    @test CONFIGS == ["a", "c-o4-w0.2", "d-o4-cb0.5", "c-o5-w0.2", "d-o5-cb0.5"]
    function fixture(; views = Dict())
        rows = Dict{NTuple{3,String},NTuple{2,Int}}()
        for c in CONFIGS, v in ("expr", "math", "alnum")
            rows[(c, v, "all")] = (get(views, (c, v), 100), 1000)
        end
        rows[("a", "number", "all")] = (7, 1000)
        return rows
    end
    # All equal: no LM anywhere, and the follow-up does not pass.
    r = choose(fixture())
    @test (r.inline_math, r.alphanumeric, r.number, r.passes) == ("a", "a", "a", false)
    @test r.number_edits == 7
    # The lowest mean of expr and math wins inline-math.
    r = choose(fixture(views = Dict(("d-o5-cb0.5", "expr") => 40, ("c-o4-w0.2", "math") => 80)))
    @test r.inline_math == "d-o5-cb0.5" && r.passes && r.math_scores["d-o5-cb0.5"] ≈ 0.07
    # alphanumeric takes it only if its alnum CER is strictly lower than (a)'s.
    @test r.alphanumeric == "a"
    r = choose(fixture(views = Dict(("d-o5-cb0.5", "expr") => 40, ("d-o5-cb0.5", "alnum") => 99)))
    @test r.alphanumeric == "d-o5-cb0.5"
    # An LM better on alnum alone does not change the inline-math choice.
    r = choose(fixture(views = Dict(("c-o5-w0.2", "alnum") => 10)))
    @test (r.inline_math, r.alphanumeric) == ("a", "a")
    # Ties go to no LM, then to the smaller file, then to no bonus.
    r = choose(fixture(views = Dict(("d-o4-cb0.5", "expr") => 40, ("c-o5-w0.2", "expr") => 40)))
    @test r.inline_math == "d-o4-cb0.5"
    r = choose(fixture(views = Dict(("d-o5-cb0.5", "expr") => 40, ("c-o5-w0.2", "expr") => 40)))
    @test r.inline_math == "c-o5-w0.2"
end
end

module M28Tests
using Test
include("../scripts/m28.jl")

@testset "M2.8 paired share, twins and pairing" begin
    entries = [(; id, language = isodd(id) ? "fr" : "en") for id in 1:40]
    used = Set(1:10)
    ids = share_ids(entries, used, (4, 3), Xoshiro(11))
    @test ids == share_ids(entries, used, (4, 3), Xoshiro(11))
    @test length(ids) == 7 && allunique(ids) && isempty(intersect(ids, used))
    @test count(isodd, ids) == 4
    @test numeric_counts(5020, 1 / 4) == (837, 836)
    plain = [Sample(i, t, zeros(Float32, 3, 4), Int[]) for (i, t) in ((5, "caravane"), (6, "été"))]
    twins = [Sample(5 + ROBUST_OFFSET, "Caravane", plain[1].features, Int[]),
             Sample(6 + ROBUST_OFFSET, "été", plain[2].features, Int[])]
    @test check_pairs(plain, twins) == 1
    @test_throws ErrorException check_pairs(plain, reverse(twins))
    @test_throws ErrorException check_pairs(plain, [twins[1], Sample(6 + ROBUST_OFFSET, "ete", plain[2].features, Int[])])
    entry(id, dir) = Entry(id, joinpath(dir, "train/fr/00000/$id.inkml"), "fr", "ronde")
    corpus(dir, config) = (; dir, manifest = Dict("config" => config, "texts_sha256" => "t",
        "hands" => Dict("ronde" => "train"), "counts" => 1, "samples" => 1, "exclude_nluk_tokens" => "x"),
        groups = Dict(s => (s == "train" ? [entry(1, dir)] : Entry[]) for s in ("train", "valid", "test")))
    tablet = corpus("/a", Dict("seed" => 42))
    @test check_twin(tablet, corpus("/b", Dict("seed" => 42, "robustness" => Dict())))
    @test_throws ErrorException check_twin(tablet, corpus("/b", Dict("seed" => 42)))
    @test_throws ErrorException check_twin(tablet, corpus("/b", Dict("seed" => 43, "robustness" => Dict())))
end
end

module M28SelectTests
using Test
include("../scripts/m28_select.jl")

# Synthetic validation rows, per model, in (edits, chars) out of 1000.
function fixture(; robust = Dict(), native = Dict(), real = Dict(), numeric = Dict())
    rows = Dict{Tuple,Tuple{Int,Int}}()
    for arm in [ARMS; "baseline"], s in SEEDS
        m = "$arm/$s"
        for lang in ("fr", "en"), mode in ("strokes", "off")
            rows[(m, "tablet", "native", mode, lang)] = (get(native, m, 15), 1000)
            rows[(m, "tablet", "letter", mode, lang)] = (8, 1000)
            rows[(m, "special", "native", mode, lang)] = (60, 1000)
            for v in VARIANTS
                rows[(m, "robust", v, mode, lang)] = (get(robust, m, get(robust, arm, 200)), 1000)
            end
        end
        for mode in ("strokes", "off")
            rows[(m, "plucoll", "native", mode, "en")] = (get(real, m, 190), 1000)
        end
        for lang in ("all", "fr", "en"), class in ("all", "digits")
            rows[(m, "numeric", lang, class)] = (get(numeric, m, 20), 1000)
        end
    end
    return rows
end

@testset "M2.8 decision rule" begin
    none = choose(fixture())
    @test isnothing(none.arm) && !none.arm_gates["robust_vs_baseline"]
    # 3 points better than the baseline and 1 point better than the control.
    good = choose(fixture(robust = Dict("robust" => 170, "control" => 180)))
    @test good.arm == "robust" && good.seed == "7"
    @test good.augmented_cer["robust"] == 0.17
    # Exactly at the thresholds (1.0 and 0.5 point) still passes; one edit short fails.
    edge = choose(fixture(robust = Dict("robust" => 190, "control" => 195)))
    @test edge.arm == "robust"
    @test isnothing(choose(fixture(robust = Dict("robust" => 191, "control" => 196))).arm)
    @test isnothing(choose(fixture(robust = Dict("robust" => 186, "control" => 190))).arm)
    # The control explains the gain: not chosen.
    @test isnothing(choose(fixture(robust = Dict("robust" => 185, "control" => 188))).arm)
    # A native regression above 0.2 point on every seed blocks the arm.
    bad = choose(fixture(robust = Dict("robust" => 170, "control" => 180),
                         native = Dict("robust/$s" => 18 for s in SEEDS)))
    @test isnothing(bad.arm) && !bad.arm_gates["prose_fr"]
    # One bad seed can be outweighed in the pool but is never the choice.
    one = choose(fixture(robust = Dict("robust" => 170, "control" => 180, "robust/7" => 150),
                         native = Dict("robust/7" => 20, "robust/17" => 13)))
    @test one.arm == "robust" && one.seed != "7" && !one.seed_gates["7"]["prose_fr"]
    # PluColl: 1 point allowed, not more; numeric: 0.2 point.
    @test choose(fixture(robust = Dict("robust" => 170, "control" => 180),
                         real = Dict("robust/$s" => 200 for s in SEEDS))).arm == "robust"
    @test isnothing(choose(fixture(robust = Dict("robust" => 170, "control" => 180),
                                   real = Dict("robust/$s" => 201 for s in SEEDS))).arm)
    @test isnothing(choose(fixture(robust = Dict("robust" => 170, "control" => 180),
                                   numeric = Dict("robust/$s" => 23 for s in SEEDS))).arm)
    @test sum(last, WEIGHTS) ≈ 1
end
end

module M29Tests
using Test
include("../scripts/m29.jl")

@testset "M2.9 twins of twins and unchanged prompts" begin
    entry(id, dir) = Entry(id, joinpath(dir, "train/fr/00000/$id.inkml"), "fr", "ronde")
    corpus(dir, config; counts = 1) = (; dir, manifest = Dict("config" => config, "texts_sha256" => "t",
        "hands" => Dict("ronde" => "train"), "counts" => counts, "samples" => 1),
        groups = Dict(s => (s == "train" ? [entry(1, dir)] : Entry[]) for s in ("train", "valid", "test")))
    plain = corpus("/a", Dict("seed" => 42, "robustness" => Dict()))
    @test check_twin_of(plain, corpus("/b", Dict("seed" => 42, "robustness" => Dict(), "delayed" => Dict())), "delayed")
    # No [delayed], another section changed, or another sample count.
    @test_throws ErrorException check_twin_of(plain, corpus("/b", Dict("seed" => 42, "robustness" => Dict())), "delayed")
    @test_throws ErrorException check_twin_of(plain, corpus("/b", Dict("seed" => 42, "delayed" => Dict())), "delayed")
    @test_throws ErrorException check_twin_of(plain, corpus("/b", Dict("seed" => 42, "robustness" => Dict(),
                                                                      "delayed" => Dict()); counts = 2), "delayed")
    features = zeros(Float32, 3, 4)
    a = [Sample(1, "forêt", features, Int[]), Sample(2, "45", features, Int[])]
    @test check_same_truth(a, [Sample(9, "forêt", features, Int[]), Sample(10, "45", features, Int[])])
    @test_throws ErrorException check_same_truth(a, [Sample(9, "foret", features, Int[]), Sample(10, "45", features, Int[])])
    @test_throws ErrorException check_same_truth(a, a[1:1])
    @test M29_ARMS == ["control", "delayed", "start"] && sum(M29_ORDERS) == 1 / 2
end
end

module M29SelectTests
using Test
include("../scripts/m29_select.jl")

# Synthetic validation rows, per model; values are char edits out of 1000
# (first: wrong leading characters out of 1000 samples; capitals: read out of 100).
function fixture(; new = Dict(), digits = Dict(), accents = Dict(), first = Dict(), capitals = Dict(),
                 robust = Dict(), native = Dict())
    rows = Dict{Tuple,Tuple{Int,Int}}()
    pick(d, m, arm, default) = get(d, m, get(d, arm, default))
    for arm in [ARMS; "baseline"], s in SEEDS
        m = "$arm/$s"
        n = pick(new, m, arm, 200)
        for lang in ("fr", "en"), mode in ("strokes", "off")
            rows[(m, "tablet", "native", mode, lang)] = (pick(native, m, arm, 15), 1000)
            rows[(m, "tablet", "letter", mode, lang)] = (8, 1000)
            rows[(m, "special", "native", mode, lang)] = (60, 1000)
            rows[(m, "capitals", "special", "native", mode, lang)] = (pick(capitals, m, arm, 90), 100)
            for v in M28_VARIANTS
                rows[(m, "robust", v, mode, lang)] = (pick(robust, m, arm, 150), 1000)
            end
        end
        for mode in ("strokes", "off")
            rows[(m, "plucoll", "native", mode, "en")] = (190, 1000)
        end
        rows[(m, "numeric", "all", "all")] = (20, 1000)
        for lang in ("fr", "en")
            for (set, order) in NEW_VIEWS
                value = set == "digits" ? pick(digits, m, arm, n) : set == "accents" ? pick(accents, m, arm, n) : n
                rows[(m, "m29", set, order, lang)] = (value, 1000)
            end
            rows[(m, "capitals", "accents", "native", MODE, lang)] = (pick(capitals, m, arm, 90), 100)
        end
        rows[(m, "first", "numeric")] = (pick(first, m, arm, 30), 1000)
        rows[(m, "first", "digits")] = (pick(first, m, arm, 30), 1000)
    end
    return rows
end

@testset "M2.9 decision rule" begin
    none = choose(fixture())
    @test isnothing(none.arm) && !none.arm_gates["delayed"]["new_vs_baseline"]
    # 2 points better than M2.8 and 1.5 points better than the control.
    good = choose(fixture(new = Dict("delayed" => 180, "control" => 195)))
    @test good.arm == "delayed" && good.seed == "7" && good.new_cer["delayed"] == 0.18
    # Exactly at the thresholds (1.0 and 0.5 point) still passes; one edit short fails.
    @test choose(fixture(new = Dict("delayed" => 190, "control" => 195))).arm == "delayed"
    @test isnothing(choose(fixture(new = Dict("delayed" => 191, "control" => 196))).arm)
    @test isnothing(choose(fixture(new = Dict("delayed" => 186, "control" => 190))).arm)
    # Both pass: the lower score wins.
    both = choose(fixture(new = Dict("delayed" => 180, "start" => 175, "control" => 195)))
    @test both.arm == "start" && both.eligible == ["delayed", "start"]
    # The digit bars must improve by themselves.
    flat = choose(fixture(new = Dict("delayed" => 170, "control" => 195), digits = Dict("delayed" => 192)))
    @test isnothing(flat.arm) && !flat.arm_gates["delayed"]["digits"]
    # Accents, accented capitals and the leading character must not get worse.
    @test !choose(fixture(new = Dict("delayed" => 180, "control" => 195),
                          accents = Dict("delayed" => 201))).arm_gates["delayed"]["accents"]
    @test !choose(fixture(new = Dict("delayed" => 180, "control" => 195),
                          capitals = Dict("delayed" => 88))).arm_gates["delayed"]["capitals"]
    @test choose(fixture(new = Dict("delayed" => 180, "control" => 195),
                         capitals = Dict("delayed" => 89), first = Dict("delayed" => 35))).arm == "delayed"
    lead = choose(fixture(new = Dict("delayed" => 180, "start" => 180, "control" => 195),
                          first = Dict("delayed" => 36, "start" => 10)))
    @test lead.arm == "start" && !lead.arm_gates["delayed"]["leading"] && lead.leading["start"] == 0.01
    # M2.8 sets: 0.2 point allowed, not more.
    @test choose(fixture(new = Dict("delayed" => 180, "control" => 195),
                         robust = Dict("delayed" => 152))).arm == "delayed"
    @test isnothing(choose(fixture(new = Dict("delayed" => 180, "control" => 195),
                                   robust = Dict("delayed" => 153))).arm)
    # One bad seed can be outweighed in the pool but is never the choice.
    one = choose(fixture(new = Dict("delayed" => 180, "control" => 195, "delayed/7" => 160),
                         native = Dict("delayed/7" => 20, "delayed/17" => 13)))
    @test one.arm == "delayed" && one.seed == "17" && !one.seed_gates["delayed"]["7"]["prose_fr"]
    # The control is never chosen.
    @test isnothing(choose(fixture(new = Dict("control" => 150))).arm)
    @test sum(last, WEIGHTS) ≈ 1
end
end

module M811fSelectTests
using Test, TOML
include("../scripts/m8_11f_select.jl")

const RULES = TOML.parse("""
[priors]
arms = ["none", "trigram", "p-text", "s-text", "p-lm", "s-lm"]
weights = [0.15, 0.25]
[selection]
gain_points = 1.0
tie_points = 1.0
""")

# S per arm and weight in points; within2 defaults to S.
function fixture(S; within2 = Dict())
    work = mktempdir()
    function write(dir, s, w2)
        mkpath(dir)
        open(joinpath(dir, "scores.tsv"), "w") do io
            println(io, "metric\tvalue")
            println(io, "expressions\t100")
            println(io, "expression_rate\t0.1")
            println(io, "within_2_errors\t", w2 / 100)
            println(io, "symbol_classes_recall\t", s / 100)
            println(io, "relation_classes_recall\t", (3s - s - w2) / 100)
        end
    end
    write(joinpath(work, "eval", "none"), 40, 40)
    mkpath(joinpath(work, "priors"))
    for arm in RULES["priors"]["arms"][2:end], w in RULES["priors"]["weights"]
        s = get(S, (arm, w), 40.0)
        write(joinpath(work, "eval", arm, string(w)), s, get(within2, (arm, w), s))
        arm == "trigram" || Base.write(joinpath(work, "priors", "$arm.tsv"), zeros(UInt8, 100))
    end
    return work
end

@testset "M8.11f selection rule" begin
    # A clear gain of the permissive text prior is adopted at its best weight.
    r = m811f_choose(RULES, fixture(Dict(("trigram", 0.15) => 50, ("p-text", 0.25) => 52)))
    @test r["pick"] == "p-text" && r["adopt"] && r["best_per_arm"]["p-text"]["weight"] == 0.25
    @test r["pick_S"] ≈ 52 && r["trigram_S"] ≈ 50
    # Exactly one point is enough; just under is not.
    @test m811f_choose(RULES, fixture(Dict(("trigram", 0.15) => 50, ("p-text", 0.15) => 51)))["adopt"]
    @test !m811f_choose(RULES, fixture(Dict(("trigram", 0.15) => 50, ("p-text", 0.15) => 50.9)))["adopt"]
    # Within the tie margin, permissive beats share-alike and text beats LM samples.
    tie = Dict(("trigram", 0.15) => 50, ("s-lm", 0.15) => 53, ("p-lm", 0.15) => 52.5, ("s-text", 0.15) => 52.8)
    @test m811f_choose(RULES, fixture(tie))["pick"] == "p-lm"
    tie[("p-text", 0.25)] = 52.1
    @test m811f_choose(RULES, fixture(tie))["pick"] == "p-text"
    # Beyond the margin the best arm wins, even share-alike.
    @test m811f_choose(RULES, fixture(Dict(("s-lm", 0.15) => 55, ("p-text", 0.15) => 53)))["pick"] == "s-lm"
    # Among equals the permissive text prior wins.
    eq = Dict(("p-text", 0.15) => 52, ("s-text", 0.15) => 52, ("p-lm", 0.15) => 52, ("s-lm", 0.15) => 52)
    @test m811f_choose(RULES, fixture(eq))["pick"] == "p-text"
    # A gain in S that lowers the within-two-errors rate is not adopted.
    w = fixture(Dict(("trigram", 0.15) => 50, ("p-text", 0.15) => 53);
                within2 = Dict(("trigram", 0.15) => 45, ("p-text", 0.15) => 44))
    @test !m811f_choose(RULES, w)["adopt"]
end
end
include("noise.jl")
include("m8_12_select.jl")
include("m8_12_test.jl")

include("campaign.jl")
include("m2_11.jl")
include("m2_12.jl")
include("m2_13.jl")
include("m2_14.jl")
