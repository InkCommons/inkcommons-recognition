module CampaignTests
using Test
include("../scripts/campaign.jl")
@testset "Seeded synthetic campaigns" begin
    @test collect(plan("42", "3", "standard").seeds) == [42, 43, 44]
    p = plan("random", "2", "smoke")
    @test plan(string(first(p.seeds)), "2", "smoke") == p
    @test length(p.seeds) == 2
    for args in [("-1","1","standard"),("42","0","standard"),("42","33","standard"),
                 ("42","1","unknown"),("4294967295","2","standard")]
        @test_throws ArgumentError plan(args...)
    end
    mktempdir() do root
        # A replay gets a new directory, including after an interrupted run.
        a = reserve(root, p)
        b = reserve(root, p)
        @test a != b
        @test read(joinpath(a, "plan.json")) == read(joinpath(b, "plan.json"))
        @test !isfile(joinpath(a, "complete.json"))
        @test_throws ErrorException checked_file(joinpath(root, "bad"), "00")
        @test_throws ErrorException checked_file(joinpath(a, "plan.json"), "00")
    end
end

@testset "Campaigns do not need a test index" begin
    mktempdir() do root
        counts = Dict("$split/$lang" => 1 for split in ("train", "valid", "test") for lang in LANGUAGES)
        manifest = Dict("version" => 1, "counts" => counts, "samples" => 6,
                        "hands" => Dict("A" => "train", "B" => "valid"))
        for (i, (split, hand)) in enumerate([("train", "A"), ("valid", "B")])
            for (j, lang) in enumerate(LANGUAGES)
                dir = mkpath(joinpath(root, split, lang))
                row = (; id = 2i + j, hand, writer = hand, reference_version = 1,
                        path = "$split/$lang/0/$j.inkml")
                write(joinpath(dir, "index.jsonl"), JSON.json(row) * "\n")
            end
        end
        groups, hashes = indexes(root, manifest; include_test = false)
        @test sort(collect(keys(groups))) == ["train", "valid"]
        @test length(hashes) == 4
        @test_throws ErrorException indexes(root, merge(manifest, Dict("samples" => 7)); include_test = false)
        file = joinpath(root, "valid", "en", "index.jsonl")
        row = JSON.parse(readline(file))
        row["writer"] = "A"
        write(file, JSON.json(row))
        @test_throws ErrorException indexes(root, manifest; include_test = false)
    end
end

@testset "Held-out prompt texts come from Rust" begin
    @test held_out_key("  e\u301t\u00e9 \t x\n") == "\u00e9t\u00e9 x"
    inkrec = get(ENV, "INKCOMMONS_INKREC", INKREC)
    if isfile(inkrec)
        sealed = held_out_texts(inkrec)
        @test length(sealed) > 100
        @test all(t -> held_out_key(t) == t && !isempty(t), sealed)
    else
        @info "Skipping the held-out list. Build inkcommons-eval in release mode."
        @test_skip false
    end
end

end
