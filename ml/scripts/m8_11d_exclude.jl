#!/usr/bin/env -S julia --project=ml
# M8.11d: the samples of a test capture that the private routing registry
# excludes (docs/data/registry.md: the last decision naming a sample, for
# this capture id and the ZIP's SHA-256, gives its route; `clear` removes
# it). Prints one excluded sample id per line. Refuses a sample routed to
# training. Reads no formula, prompt or ink.
#
#   julia --project=ml ml/scripts/m8_11d_exclude.jl ZIP REGISTRY CAPTURE_ID
import SHA, TOML

function excluded(zip, registry_path, capture)
    digest = bytes2hex(open(SHA.sha256, zip))
    registry = TOML.parsefile(registry_path)
    get(registry, "version", nothing) == 1 || error("registry: expected version 1")
    route = Dict{String,String}()
    for d in get(registry, "decision", [])
        get(d, "capture", nothing) == capture && get(d, "zip_sha256", nothing) == digest || continue
        for s in d["samples"]
            d["route"] == "clear" ? delete!(route, s) : (route[s] = d["route"])
        end
    end
    any(==("train"), values(route)) && error("a sample of this test capture is routed to training")
    return sort([s for (s, r) in route if r == "exclude"])
end

function main(args)
    length(args) == 3 || error("usage: m8_11d_exclude.jl ZIP REGISTRY CAPTURE_ID")
    foreach(println, excluded(args...))
end

abspath(PROGRAM_FILE) == (@__FILE__) && main(ARGS)
