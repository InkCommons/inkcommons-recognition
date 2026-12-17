# M2.4 decoding comparison. Each inkrec batch writes its own run manifest.
# Run from the repository root with fresh output directories.
using Printf
import JSON, SHA

const INKREC = joinpath(@__DIR__, "..", "..", "target", "release", Sys.iswindows() ? "inkrec.exe" : "inkrec")
const BEAM = ["--beam", "4"]

function grid(lm)
    configs = ["lm-$n-$w-$b" => [BEAM; "--lm"; lm; string(n); string(w); string(b)]
               for n in 3:6 for w in (0.15, 0.35, 0.6) for b in (0, 1.5)]
    for cost in (1, 3, 6)
        push!(configs, "lex-$cost" => [BEAM; "--lexicon"; lm; string(cost)])
    end
    push!(configs, "greedy" => String[], "beam" => BEAM)
end

function scores(dir)
    refs, hyps = joinpath(dir, "refs.tsv"), joinpath(dir, "hyps.tsv")
    rows = readlines(`$INKREC score $refs $hyps`)
    return map(rows[2:3]) do line
        fields = split(line, '\t')
        fields[4] == "0" || error("missing hypotheses in $dir")
        parse.(Int, fields[[3, 5, 6, 8, 9]])
    end
end

function select(out, configs, inputs)
    valid = joinpath(out, "valid")
    refs = read(joinpath(valid, "greedy", "refs.tsv"))
    edits = Dict{String,Tuple{Int,Int}}()
    for (name, flags) in configs
        dir = joinpath(valid, name)
        run = JSON.parsefile(joinpath(dir, "run.json"))
        run["split"] == "valid" && run["flags"] == flags &&
            run["model_sha256"] == inputs["model"] && run["manifest_sha256"] == inputs["corpus"] ||
            error("validation run mismatch in $dir")
        read(joinpath(dir, "refs.tsv")) == refs || error("validation reference mismatch")
        strict, _ = scores(dir)
        edits[name] = (strict[2], strict[4])
        println(name, "\t", join(edits[name], '\t'))
    end
    # Fixed denominators. Minimise strict character edits, then word edits,
    # then take the first point in grid order.
    names = first.(configs)
    best(prefix) = argmin(name -> edits[name], filter(startswith(prefix), names))
    selected = ["greedy", "beam", best("lm-"), best("lex-")]
    write(joinpath(out, "selection.json"), JSON.json((; inputs, selected, edits, julia=string(VERSION))))
    println("Selected ", join(selected, ", "))
end

function report(out, selected)
    for split_name in ("valid", "test"), name in selected
        dir = joinpath(out, split_name, name)
        for group in ("", "fr", "en", "fr/word", "fr/line", "en/word", "en/line")
            isdir(joinpath(dir, group)) || continue
            strict, lenient = scores(joinpath(dir, group))
            print("| $split_name | ", isempty(group) ? "all" : group, " | $name | ", strict[1], " |")
            for (_, c, nc, w, nw) in (strict, lenient)
                @printf(" %d/%d (%.2f%%) | %d/%d (%.2f%%) |", c, nc, 100c/nc, w, nw, 100w/nw)
            end
            println()
        end
        rows = split.(readlines(joinpath(dir, "timings.tsv"))[2:end], '\t')
        for unit in ("all", "word", "line")
            ms = sort([parse(Int, r[4])/1e6 for r in rows if unit == "all" || r[3] == unit])
            isempty(ms) && continue
            @printf("%s %s %s p50/p95 %.2f / %.2f ms\n", split_name, name, unit,
                    ms[cld(length(ms), 2)], ms[cld(95 * length(ms), 100)])
        end
    end
end

function main(mode, model, corpus, lm, out)
    configs = grid(lm)
    hashfile(path) = bytes2hex(open(SHA.sha256, path))
    inputs = Dict("model" => hashfile(model), "corpus" => hashfile(joinpath(corpus, "manifest.json")),
                  "resources" => hashfile(joinpath(lm, "run.json")),
                  "grid" => [[name; flags] for (name, flags) in configs])
    function batch(split_name, config)
        name, flags = config
        dir = joinpath(out, split_name, name)
        run(`$INKREC batch $model $corpus $split_name $dir $flags`)
    end
    if mode == "valid"
        mkpath(out)
        mkdir(joinpath(out, "valid"))
        @sync for i in 1:3
            @async for config in configs[i:3:end]
                batch("valid", config)
            end
        end
        select(out, configs, inputs)
    elseif mode == "select"
        select(out, configs, inputs)
    elseif mode in ("test", "report")
        selection = JSON.parsefile(joinpath(out, "selection.json"))
        selection["inputs"] == inputs || error("inputs changed after selection")
        selected = selection["selected"]
        if mode == "test"
            mkdir(joinpath(out, "test"))
            for name in selected
                batch("test", name => Dict(configs)[name])
            end
        end
        report(out, selected)
    else
        error("expected valid, select, test or report")
    end
end

if abspath(PROGRAM_FILE) == @__FILE__
    main(ARGS...)
end
