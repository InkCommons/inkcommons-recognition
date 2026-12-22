import JSON
using InkCommonsML: parse_math_result, parse_math_annotation, validate_math_result,
    validate_math_annotation, math_result_json, math_annotation_json, math_graph, math_latex,
    math_mathml, MathRelation, MATH_SYMBOLS

@testset "Maths result v1" begin
    schema_dir = joinpath(@__DIR__, "../../schema")
    example(name) = read(joinpath(schema_dir, "examples", name), String)

    @testset "Writers match crates/math" begin
        layouts = JSON.parse(read(joinpath(@__DIR__, "../../eval/fixtures/math-layouts.json"), String))
        @test length(layouts) > length(MATH_SYMBOLS)
        for layout in layouts
            relations = [MathRelation(r["parent"], r["child"], r["relation"]) for r in layout["relations"]]
            graph = math_graph(String.(layout["symbols"]), relations)
            @test math_latex(graph) == layout["latex"]
            @test math_mathml(graph) == layout["mathml"]
        end
        schema = JSON.parse(read(joinpath(schema_dir, "math-result.v1.json"), String))
        @test schema["\$defs"]["label"]["enum"] == first.(MATH_SYMBOLS)
    end

    @testset "Examples round trip" begin
        for name in ("math-result.v1.json", "math-result.v1.partial.json")
            json = example(name)
            @test JSON.parse(math_result_json(parse_math_result(json))) == JSON.parse(json)
        end
        json = example("inkml-math-annotation.v1.json")
        @test JSON.parse(math_annotation_json(parse_math_annotation(json))) == JSON.parse(json)
    end

    @testset "Input ink" begin
        final = parse_math_result(example("math-result.v1.json"))
        @test validate_math_result(final, [14, 9, 4, 4, 5, 1]) === final
        @test_throws ArgumentError validate_math_result(final, [14, 9, 4, 4, 5, 2])
        @test_throws ArgumentError validate_math_result(final, [14, 9, 4, 4, 5])
        partial = parse_math_result(example("math-result.v1.partial.json"))
        @test validate_math_result(partial, [42, 8, 6, 11, 5]) === partial

        annotation = parse_math_annotation(example("inkml-math-annotation.v1.json"))
        lengths = ones(Int, 11)
        lengths[[4, 5, 8, 9, 10, 11]] = [14, 9, 20, 6, 6, 15]
        @test validate_math_annotation(annotation, lengths) === annotation
        lengths[4] = 15
        @test_throws ArgumentError validate_math_annotation(annotation, lengths)
        lengths[4] = 14
        @test_throws ArgumentError validate_math_annotation(annotation, lengths[1:10])
    end

    @testset "Invalid snapshots" begin
        for mutation in [
            o -> o["kind"] = "text",
            o -> o["version"] = 2,
            o -> o["vocabulary"] = "inkcommons-math/3",
            o -> o["candidates"][1]["symbols"][1]["alternatives"] =
                [Dict("label" => "\\forall", "score" => 0.0)],
            o -> o["extra"] = 1,
            o -> o["model"]["id"] = " ",
            o -> o["candidates"][2]["score"] = 0.9,
            o -> o["candidates"][1]["latex"] = "x^2+1",
            o -> o["candidates"][1]["mathml"] = replace(o["candidates"][1]["mathml"], "mn" => "mi"),
            o -> o["candidates"][1]["symbols"][1]["label"] = "\\xi",
            o -> o["candidates"][1]["symbols"][2]["score"] = 1.5,
            o -> o["candidates"][1]["symbols"][1]["alternatives"][1]["score"] = 0.99,
            o -> o["candidates"][1]["symbols"][1]["alternatives"][1]["label"] = "x",
            o -> o["candidates"][1]["symbols"][2]["ink"] = [],
            o -> o["candidates"][1]["unassigned"] = nothing,
            o -> o["candidates"][1]["unassigned"][1] = Dict("stroke" => 4, "start" => 4, "end" => 5),
            o -> o["candidates"][1]["symbols"][4]["ink"][1]["stroke"] = 2,
            o -> o["candidates"][1]["relations"][3]["child"] = 0,
            o -> pop!(o["candidates"][1]["relations"]),
            o -> o["candidates"][1]["relations"][1]["relation"] = "Superscript",
            o -> begin
                c = o["candidates"][1]
                c["symbols"][1], c["symbols"][2] = c["symbols"][2], c["symbols"][1]
                c["relations"][1] = Dict("parent" => 1, "child" => 0, "relation" => "Sup")
                c["relations"][2]["parent"] = 1
            end,
        ]
            doc = JSON.parse(example("math-result.v1.json"))
            mutation(doc)
            @test_throws ArgumentError parse_math_result(JSON.json(doc))
        end
    end

    @testset "Vocabulary v2" begin
        # A v1 result is a valid v2 result, and v2 labels need v2 (ADR 0039).
        doc = JSON.parse(example("math-result.v1.json"))
        doc["vocabulary"] = "inkcommons-math/2"
        doc["candidates"][1]["symbols"][1]["alternatives"] = [Dict("label" => "\\forall", "score" => 0.0)]
        @test parse_math_result(JSON.json(doc)).vocabulary == "inkcommons-math/2"
        rel(p, c, r) = MathRelation(p, c, r)
        arrow = "\\overrightarrow"
        @test math_latex(math_graph([arrow, "u"], [rel(0, 1, "Below")])) == "\\vec { u }"
        @test math_latex(math_graph([arrow, "A", "B"], [rel(0, 1, "Below"), rel(1, 2, "Right")])) ==
              "\\overrightarrow { A B }"
        @test math_latex(math_graph(["\\underline", "x"], [rel(0, 1, "Above")])) == "\\underline { x }"
        @test_throws ArgumentError math_graph([arrow], MathRelation[])
        @test_throws ArgumentError math_graph([arrow, "u"], [rel(0, 1, "Above")])
        @test_throws ArgumentError math_graph(["\\underline", "u"], [rel(0, 1, "Below")])
        @test_throws ArgumentError math_graph(["-", "z"], [rel(0, 1, "Below")])
        @test_throws ArgumentError math_graph(["\\forall"], MathRelation[]; vocabulary = "inkcommons-math/1")
        @test length(MATH_SYMBOLS) == 182
        @test MATH_SYMBOLS[174] == ("\\mathbb{N}" => ("ℕ", "mi"))
        @test last(MATH_SYMBOLS) == ("\\arg" => ("arg", "mi"))
    end

    @testset "Canonical relations" begin
        rel(p, c, r) = MathRelation(p, c, r)
        @test math_latex(math_graph(["\\int", "0", "1"], [rel(0, 1, "Sub"), rel(0, 2, "Sup")])) ==
              "\\int _ { 0 } ^ { 1 }"
        @test_throws ArgumentError math_graph(["\\int", "0", "1"], [rel(0, 1, "Below"), rel(0, 2, "Above")])
        @test_throws ArgumentError math_graph(["\\sum", "0"], [rel(0, 1, "Sub")])
        @test_throws ArgumentError math_graph(["-", "1"], [rel(0, 1, "Above")])
        @test_throws ArgumentError math_graph(["\\sqrt", "3"], [rel(0, 1, "Above")])
        @test_throws ArgumentError math_graph(["x", "2"], [rel(0, 1, "Inside")])
        @test_throws ArgumentError math_graph(["a", "+", "b"], [rel(2, 1, "Right"), rel(1, 0, "Right")])
        deep = [rel(i, i + 1, "Sup") for i in 0:39]
        @test_throws ArgumentError math_graph(fill("x", 41), deep)
    end

    @testset "Invalid annotations" begin
        for mutation in [
            o -> o["version"] = 2,
            o -> delete!(o["regions"][1], "result"),
            o -> o["regions"][2]["strokes"][1] = 4,
            o -> o["regions"][1]["strokes"] = [],
            o -> o["regions"][1]["strokes"] = [3, 4, 5],
            o -> o["regions"][1]["truth"]["symbols"][2]["ink"][1]["start"] = 1,
            o -> o["regions"][1]["truth"]["latex"] = "x^2",
            o -> o["regions"][2]["result"]["partial"] = true,
            o -> o["regions"][2]["result"]["candidates"][1]["symbols"][3]["ink"][1]["stroke"] = 4,
        ]
            doc = JSON.parse(example("inkml-math-annotation.v1.json"))
            mutation(doc)
            @test_throws ArgumentError parse_math_annotation(JSON.json(doc))
        end
    end
end
