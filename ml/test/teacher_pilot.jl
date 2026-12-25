module TeacherPilotTests
using Test
include("../scripts/teacher_pilot.jl")

@testset "Teacher pilot scoring" begin
    @test lev(collect("chat"), collect("chats")) == 1
    @test lev(split("le chat dort"), split("le chien dort")) == 1
    @test norm("  Il  était\u2019 là \n\n fin ") == "Il était' là\nfin"
    @test fold("Qu'a-t-il DIT, déjà ?") == "qu a t il dit deja"
    e = errors("Le jour baissait.", "Le jo ur b aiss ait.")
    @test e["n"] == 17 && e["c"] == 3 && e["nw"] == 3 && e["w"] == 5
    root = mktempdir()
    corpus = joinpath(root, "lines", "train", "fr")
    mkpath(corpus)
    row(id, text, writer) = JSON.json(Dict("path" => "train/fr/$id.png", "text" => text, "hand" => "ecole",
                                           "writer" => writer, "unit" => "line"))
    write(joinpath(corpus, "index.jsonl"), row(1, "Oui.", "ecole-1") * "\n" * row(2, "Non.", "population-2") * "\n")
    reads(texts) = join([JSON.json(Dict("set" => "lines", "path" => "train/fr/$i.png", "text" => t))
                         for (i, t) in enumerate(texts)], "\n")
    write(joinpath(root, "m29.jsonl"), reads(["Oui.", "Nan."]))
    # The second reading loops: it counts as a runaway, capped at the truth length.
    write(joinpath(root, "teacher.jsonl"), reads(["Oui.", "Non. Non. Non. Non."]))
    out = joinpath(root, "score.json")
    redirect_stdout(devnull) do
        score(root, joinpath(root, "m29.jsonl"), joinpath(root, "teacher.jsonl"), out)
    end
    s = JSON.parse(read(out, String))["summary"]["all"]
    @test s["images"] == 2 && s["agree"] == 0.5 && s["cer_when_agree"] == 0.0
    @test s["teacher"]["runaway"] == 1 && s["teacher"]["cer_capped"] == 0.5
    @test s["m2.9"]["cer"] == 1 / 8
    @test s["disagree_teacher_exact"] == 0 && s["disagree_m29_exact"] == 0
end
end
