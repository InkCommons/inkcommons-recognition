# Descriptive statistics for the two local exporters (absolute X Y T [F]).
if abspath(PROGRAM_FILE) == @__FILE__
    include("corpus.jl")
end

const NLUK_SHA = "dd3c4cf00b9ae2b690b246238faf87e34eeb34a8906f3bdfd2475f923c7c38a1"
function exclusions(path)
    digest(path) == NLUK_SHA || error("expected complete NLUK Appendix A")
    Set(readlines(path))
end

eligible(text, excluded) = occursin(r"^[a-z]+$", text) && text ∉ excluded

# T is deliberately absent from the model input. Read it only for diagnostics.
function ticks(xml)
    [parse(Float64, split(point)[3])
     for trace in eachmatch(r"<trace(?: [^>]*)?>([^<]+)</trace>", xml)
     for point in split(trace[1], ',')]
end

extent(x) = maximum(x) - minimum(x)
function measures(doc, times, config, up)
    xy = copy(doc.xy)
    up && (xy[2, :] .*= -1)
    n = length(doc.truth)
    height = extent(xy[2, :])
    length(times) == size(xy, 2) && height > 0 || error("unexpected traces")
    dt = diff(times)
    contact = trues(length(dt))
    contact[doc.offsets[2:end-1]] .= false
    arc = sum(hypot.(diff(xy[1, :]), diff(xy[2, :]))[contact]) / height
    f = preprocess(xy, doc.offsets; config).features
    dx, dy, start = eachrow(f)
    down = start .== 0
    lift = start .== 1
    lift[1] = false
    # Least squares dx/dy on near-vertical contact steps, screen coordinates.
    stem = down .& (abs.(dy) .> abs.(dx))
    slope = sum(dx[stem] .* dy[stem]) / sum(abs2, dy[stem])
    (; chars=n, points=size(xy, 2)/n, height, speed=1000arc/sum(dt[contact]),
       interval=sum(dt[contact])/count(contact), gap=sum(dt[.!contact])/count(lift),
       frames=size(f, 2)/n, strokes=sum(start), lifts=count(lift)/n,
       backward=count(dx[lift] .< 0)/count(lift), jump=sum(hypot.(dx[lift], dy[lift]))/count(lift),
       width=extent(cumsum(dx))/n, slant=slope, spacing=sum(hypot.(dx[down],dy[down]))/count(down))
end

function describe(corpus, excluded, out)
    path = joinpath(corpus, "manifest.json")
    manifest = JSON.parsefile(path)
    up = get(manifest, "converter", "") == "inkcorpus"
    up && manifest["config"]["y_axis"] != "up" && error("expected upward Y")
    config = FeatureConfig(step=0.15f0)
    index = joinpath(corpus, "train", "en", "index.jsonl")
    rows = NamedTuple[]
    for line in eachline(index)
        row = JSON.parse(line)
        row["unit"] == "word" || continue
        xml = read(joinpath(corpus, row["path"]), String)
        doc = read_inkml(xml)
        up || eligible(doc.truth, excluded) || continue
        push!(rows, measures(doc, ticks(xml), config, up))
    end
    stats = Dict()
    for key in keys(first(rows))
        values = sort!(filter(isfinite, getproperty.(rows, key)))
        stats[key] = [values[ceil(Int, length(values)*p)] for p in (0.1, 0.5, 0.9)]
    end
    write(out, JSON.json((; corpus, julia=string(VERSION), config, up, count=length(rows),
        index_sha256=digest(index), manifest_sha256=digest(path), excluded_sha256=NLUK_SHA,
        script_sha256=digest(@__FILE__), percentiles=[10, 50, 90], stats)))
end

if abspath(PROGRAM_FILE) == @__FILE__
    length(ARGS) == 3 || error("gap_stats.jl CORPUS NLUK.txt OUT.json")
    describe(ARGS[1], exclusions(ARGS[2]), ARGS[3])
end
