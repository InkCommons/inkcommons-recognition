import JSON
using InkCommonsML: parse_result, validate_result, result_json, ImageSource

@testset "Recognition result v2" begin
    example(name) = read(joinpath(@__DIR__, "../../schema/examples/recognition-result.$name.json"), String)
    for name in ("v2.ink", "v2.image", "v2.mixed")
        json = example(name)
        @test JSON.parse(result_json(parse_result(json))) == JSON.parse(json)
    end
    @test JSON.parse(result_json(parse_result(example("partial")))) == JSON.parse(example("v2.ink"))
    french = parse_result(example("fr"))
    @test french.version == 2
    @test validate_result(french, [12, 2, 2, 2], nothing) === french

    page = parse_result(example("v2.image"))
    @test validate_result(page, [], ImageSource("page-3", "r7", 40, 96, 90)) === page
    @test_throws ArgumentError validate_result(page, [], ImageSource("page-3", "r8", 40, 96, 90))
    @test_throws ArgumentError validate_result(page, [], nothing)
    mixed = parse_result(example("v2.mixed"))
    @test validate_result(mixed, [4, 1, 8], mixed.image) === mixed
    @test_throws ArgumentError validate_result(mixed, [4, 1, 7], mixed.image)
    @test_throws ArgumentError validate_result(mixed, [], mixed.image)
    spans = only(mixed.candidates).spans
    @test length(spans[1].regions) == length(spans[1].ink) == 2
    @test collect(only(mixed.candidates).text)[spans[3].chars.stop] == '\u0301'

    for mutation in [
        o -> o["version"] = 3,
        o -> o["version"] = 1,
        o -> o["image"] = nothing,
        o -> o["image"]["width"] = 0,
        o -> o["image"]["revision"] = " ",
        o -> o["image"]["orientation"] = 45,
        o -> o["language"] = "fr_FR",
        o -> o["partial"] = 1,
        o -> o["candidates"][2]["score"] = 0.99,
        o -> o["candidates"][1]["spans"][1]["chars"]["end"] = 2,
        o -> o["candidates"][1]["spans"][1]["regions"] = [],
        o -> delete!(o, "image"),
        o -> o["unknown"] = true,
    ]
        doc = JSON.parse(example("v2.image"))
        mutation(doc)
        @test_throws ArgumentError parse_result(JSON.json(doc))
    end
    for polygon in ([[0,0],[1,1],[2,2]], [[0,0],[2,2],[0,2],[2,0]],
                    [[0,0],[41,0],[0,1]], [[0,0],[0,1],[-1,0]], [[0,0],[1,0],[0,0.5]])
        doc = JSON.parse(example("v2.image"))
        doc["candidates"][1]["spans"][1]["regions"][1]["polygon"] = polygon
        @test_throws ArgumentError parse_result(JSON.json(doc))
    end
    @test_throws ArgumentError parse_result(replace(example("partial"), "\"version\": 1" => "\"version\": 2"))
    @test_throws ArgumentError parse_result(replace(example("v2.ink"), "\"image\":" => "\"image\": null, \"image\":"))
    empty!(spans[1].regions[1].polygon)
    @test_throws ArgumentError result_json(mixed)
end
