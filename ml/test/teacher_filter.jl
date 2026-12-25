module TeacherFilterTests
using Test
include("../scripts/teacher_filter.jl")

@testset "Teacher filter (#388 phase 2)" begin
    # Runaway guard: token budget, length and repeated units.
    @test max_tokens("Oui.") == 24
    @test runaway("Oui.", "Oui."; finish = "length")
    @test runaway("la la la la la", "la")
    @test runaway("abcabcabcabc", "abc def")
    @test !runaway("Il était là.", "Il était là.")
    @test !runaway("mmmm", "mmmm")  # the truth repeats too
    # Ligatures fold to their letters.
    @test fold_text("Mène sœur, LE CÆCUM") == "mene soeur le caecum"

    # A tiny rendered documents corpus.
    root = mktempdir()
    corpus = joinpath(root, "documents-v1")
    mkpath(joinpath(corpus, "train"))
    manifest(rendered) = JSON.json(Dict("kind" => "documents", "splits" => Dict(
        "train" => Dict("rendered" => rendered, "index_sha256" => "x"),
        "test" => Dict("rendered" => false, "index_sha256" => "y"))))
    write(joinpath(corpus, "manifest.json"), manifest(true))
    line(i, text, reading, role) = Dict("line" => i, "image" => "train/images/d-0$i.png", "image_sha256" => "s$i",
                                        "inkml" => "train/images/d-0$i.inkml", "text" => text,
                                        "reading" => reading, "role" => role)
    doc = Dict("id" => "d", "language" => "fr", "source" => "engine", "hand" => "ecole",
               "template" => "notes", "ruling" => "plain",
               "images" => Dict("lines" => [line(0, "Le chat dort.", "Le chat dort.", "paragraph"),
                                            line(1, "Oui non peut-être", "Oui peut-être", "list-item"),
                                            line(2, "Bonjour", "Bonjour", "heading"),
                                            line(3, "Merci bien", "Merci bien", "table-cell")]))
    write(joinpath(corpus, "train", "index.jsonl"), JSON.json(doc) * "\n")
    reads(texts; finish = "stop") = join([JSON.json(Dict("key" => "d/$(i - 1)", "text" => t, "finish" => finish))
                                          for (i, t) in enumerate(texts)], "\n")
    # Line 0: both read. Line 1: only the teacher, which skips the crossed-out
    # word. Line 2: both fail. Line 3: M2.9 reads, the teacher loops.
    write(joinpath(root, "m29.jsonl"), reads(["Le chat dort.", "Oui nan pent etre xx", "Bnojuor zz", "Merci bien"]))
    write(joinpath(root, "teacher.jsonl"), reads(["Le chat dort.", "Oui peut-être", "Banane", "Merci Merci Merci Merci Merci"]))
    out = joinpath(root, "out")
    redirect_stdout(devnull) do
        filter_split(corpus, "train", joinpath(root, "m29.jsonl"), joinpath(root, "teacher.jsonl"), out)
    end
    rows = [JSON.parse(l) for l in eachline(joinpath(out, "filtered-train.jsonl"))]
    @test [r["reason"] for r in rows] == ["both-read", "teacher-read", "both-fail", "m29-read"]
    @test [r["kept"] for r in rows] == [true, true, false, true]
    @test rows[4]["teacher_runaway"]
    s = JSON.parse(read(joinpath(out, "filter-train.json"), String))["groups"]
    @test s["all"]["lines"] == 4 && s["all"]["dropped"] == 1 && s["all"]["teacher_runaways"] == 1
    @test s["content=heading"]["drop_rate"] == 1.0 && s["content=paragraph"]["drop_rate"] == 0.0
    @test readlines(joinpath(out, "dropped-train.txt")) == ["d-02"]

    # Gated reading: the teacher reads the lines M2.9 fails and an audit
    # sample. The sample is seeded, stable and near its fraction.
    @test audited("d/0", 1.0, "1") && audited("d/0", 0.3, "7") == audited("d/0", 0.3, "7")
    @test 0.08 < count(k -> audited("doc-$k/0", 0.1, "388"), 1:5000) / 5000 < 0.12
    seed = first(s for s in string.(1:1000) if !audited("d/0", 0.5, s) && !audited("d/3", 0.5, s))
    # Without the teacher's readings of lines 0 and 3 (both read by M2.9).
    teacher_rows = [JSON.parse(l) for l in eachline(joinpath(root, "teacher.jsonl"))]
    write(joinpath(root, "teacher-gated.jsonl"), join([JSON.json(r) for r in teacher_rows
                                                       if r["key"] in ("d/1", "d/2")], "\n"))
    gated = joinpath(root, "gated")
    redirect_stdout(devnull) do
        filter_split(corpus, "train", joinpath(root, "m29.jsonl"), joinpath(root, "teacher-gated.jsonl"), gated, "0.5", seed)
    end
    g = [JSON.parse(l) for l in eachline(joinpath(gated, "filtered-train.jsonl"))]
    # Same decisions as with every line read.
    @test [r["kept"] for r in g] == [r["kept"] for r in rows]
    @test [r["teacher_asked"] for r in g] == [false, true, true, false]
    @test g[1]["reason"] == "m29-read" && !haskey(g[1], "teacher")
    s = JSON.parse(read(joinpath(gated, "filter-train.json"), String))
    @test s["audit_fraction"] == 0.5 && s["groups"]["all"]["teacher_reads"] == 2
    # A line M2.9 fails cannot go without its teacher reading.
    write(joinpath(root, "teacher-short.jsonl"), JSON.json(teacher_rows[2]))
    @test_throws ErrorException filter_split(corpus, "train", joinpath(root, "m29.jsonl"),
                                             joinpath(root, "teacher-short.jsonl"), joinpath(root, "x"), "0.5", seed)
    @test_throws ErrorException parse_fraction("0")

    # Never the test split, and never an unrendered split.
    @test_throws ErrorException split_rows(corpus, "test")
    write(joinpath(corpus, "manifest.json"), manifest(false))
    @test_throws ErrorException split_rows(corpus, "train")
end
end
