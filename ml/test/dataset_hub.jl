module DatasetHubTests
using Test
include("../scripts/dataset_hub.jl")

@testset "Dataset hub pack and verify (ADR 0054)" begin
    root = mktempdir()
    corpus = joinpath(root, "documents-v1")
    filter_dir = joinpath(root, "filter")
    mkpath(filter_dir)
    put(rel, text) = (mkpath(dirname(joinpath(corpus, rel))); write(joinpath(corpus, rel), text); sha(Vector{UInt8}(text)))
    index_sha = Dict{String,String}()
    for (s, rendered) in (("train", true), ("valid", true), ("test", false))
        id = "$s-00000"
        row = Dict{String,Any}("id" => id, "language" => "fr", "template" => "notes", "ruling" => "plain",
                               "writer" => "ecole", "source" => "engine", "hand" => "ecole", "seed" => 1,
                               "texts" => ["Oui."], "formulas" => [],
                               "inkml" => "$s/$id.inkml", "inkml_sha256" => put("$s/$id.inkml", "<ink/>"),
                               "truth" => "$s/$id.truth.json", "truth_sha256" => put("$s/$id.truth.json", "{\"version\":1}"))
        if rendered
            line = Dict("line" => 0, "image" => "$s/images/$id-00.png", "image_sha256" => put("$s/images/$id-00.png", "png0"),
                        "inkml" => "$s/images/$id-00.inkml", "inkml_sha256" => put("$s/images/$id-00.inkml", "<ink l/>"),
                        "text" => "Oui.", "reading" => "Oui.", "role" => "paragraph")
            row["images"] = Dict("page" => "$s/images/$id.png", "page_sha256" => put("$s/images/$id.png", "page"),
                                 "lines" => [line])
            write(joinpath(filter_dir, "filtered-$s.jsonl"), JSON.json(Dict("id" => id, "line" => 0, "kept" => true,
                                                                            "reason" => "both-read", "image_sha256" => line["image_sha256"])) * "\n")
            write(joinpath(filter_dir, "filter-$s.json"), JSON.json(Dict(
                "rule" => "r", "teacher" => "t", "m29" => "m", "teacher_reads" => "every line", "teacher_fail_rate" => "exact",
                "groups" => Dict("all" => Dict("lines" => 1, "drop_rate" => 0.0, "teacher_fail_rate" => 0.0, "m29_fail_rate" => 0.0)))))
        end
        index_sha[s] = put("$s/index.jsonl", JSON.json(row) * "\n")
    end
    manifest = Dict("kind" => "documents", "generator" => "inksynth documents", "generator_version" => 1,
                    "source_commit" => "0"^40, "engine_commit" => "1"^40, "truth_version" => 1, "seed" => 388,
                    "counts" => Dict("train" => 1, "valid" => 1, "test" => 1), "split_rule" => "Disjoint.",
                    "inputs" => Dict("population" => nothing, "texts_sha256" => "a", "math_config_sha256" => "b",
                                     "grammar" => "inksynth-math-1", "sampling_rates_hz" => [60],
                                     "held_out_texts" => "removed", "held_out_formulas" => "filtered"),
                    "splits" => Dict(s => Dict("index_sha256" => index_sha[s], "rendered" => s != "test") for s in keys(index_sha)))
    write(joinpath(corpus, "manifest.json"), JSON.json(manifest))

    out = joinpath(root, "hub")
    redirect_stdout(devnull) do
        pack(corpus, filter_dir, out)
        verify(out)
    end
    card_text = read(joinpath(out, "README.md"), String)
    @test startswith(card_text, "---\nlicense: cc-by-4.0\n")
    @test occursin("config_name: lines", card_text) && occursin("path: documents-v1/lines/train-*.tar", card_text)
    @test occursin("split: validation", card_text) && occursin("Synthetic, not real handwriting", card_text)
    @test occursin("frozen benchmark, do not train on it", card_text)
    @test !occursin("word-gap fix", card_text)  # the test corpus has another engine commit
    @test isfile(joinpath(out, "documents-v1", "lines", "train-00000-of-00001.tar"))
    @test isfile(joinpath(out, "LICENSES", "CC-BY-4.0.txt")) && isfile(joinpath(out, "REUSE.toml"))
    # No test images, and the filter decision travels with each line.
    @test !isdir(joinpath(out, "documents-v1", "lines")) || !any(startswith("test"), readdir(joinpath(out, "documents-v1", "lines")))
    member = JSON.parse(String(read(`tar -xOf $(joinpath(out, "documents-v1", "lines", "train-00000-of-00001.tar")) train-00000-00.json`)))
    @test member["kept"] == true && member["filter_reason"] == "both-read"

    # A changed file or a changed source fails.
    write(joinpath(out, "documents-v1", "filter-train.json"), "{}")
    @test_throws ErrorException redirect_stdout(() -> verify(out), devnull)
    write(joinpath(corpus, "train", "images", "train-00000-00.png"), "other")
    @test_throws ErrorException pack(corpus, filter_dir, joinpath(root, "hub2"))
    # No upload without the maintainer's go.
    @test_throws ErrorException upload(out, "InkCommons/x")
end
end
