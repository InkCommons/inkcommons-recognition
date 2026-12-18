# Summarise the frozen M7.6b run on stdout. All distances are in pixels.
using JSON, SHA

function summary(rows)
    n = length(rows)
    total(key) = sum(r[key] for r in rows)
    motion(key) = sum(r.motion[key] for r in rows)
    times = sort([r.us for r in rows])
    counts = [r.count - r.true_count for r in rows]
    metrics = Dict()
    for reader in ("original", "camera", "graph", "direct")
        edits(key) = sum(r[reader][key] for r in rows)
        metrics[reader] = (; ce=edits("ce"), we=edits("we"),
            cer=100 * edits("ce") / edits("chars"), wer=100 * edits("we") / edits("words"),
            missing=count(r -> isempty(r[reader].text), rows))
    end
    (; n, chars=sum(r.original.chars for r in rows), words=sum(r.original.words for r in rows),
       truth=total("true_count"), inferred=total("count"), exact=count(iszero, counts),
       extra=count(>(0), counts), mae=sum(abs, counts)/n,
       to_graph=total("to_graph")/n, to_true=total("to_true")/n,
       chamfer=(total("to_graph")+total("to_true"))/(2n),
       order=[motion(k) for k in ("ordered","order_decided","multi")],
       direction=[motion(k) for k in ("forward","direction_decided","moving")],
       gesture=Dict(k => total(k) for k in ("linked","compared","matched","matched_multi",
                                            "same_order","same_direction")),
       p50_us=times[cld(n,2)], p95_us=times[cld(95n,100)], metrics)
end

function report(dir)
    run = JSON.parsefile(joinpath(dir, "manifest.json"))
    path = joinpath(dir, "lines.jsonl")
    bytes2hex(open(sha256, path)) == run.results_sha256 || error("changed line scores")
    rows = JSON.parse.(readlines(path))
    length(unique(r.id for r in rows)) == length(rows) == 300 || error("incomplete test")
    for lang in ("fr","en","all"), capture in ("clean","scan","photo","all")
        group = filter(r -> lang in ("all",r.lang) && capture in ("all",r.capture), rows)
        println(JSON.json((; lang, capture, summary(group)...)))
    end
end

report(only(ARGS))
