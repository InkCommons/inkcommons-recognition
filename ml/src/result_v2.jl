# Standalone recognition result v2. Keep the InkML types on v1.
const RESULT_VERSION_V2 = UInt32(2)

struct ImageSource
    id::String
    revision::String
    width::UInt32
    height::UInt32
    orientation::UInt16
end

struct Region
    polygon::Vector{NTuple{2,UInt32}}
end

struct SpanV2
    kind::SpanKind
    chars::@NamedTuple{start::UInt32, stop::UInt32}
    ink::Vector{InkRange}
    regions::Vector{Region}
end

struct CandidateV2
    text::String
    score::Float64
    spans::Vector{SpanV2}
end

struct RecognitionV2
    version::UInt32
    partial::Bool
    language::String
    model::Model
    image::Union{Nothing,ImageSource}
    candidates::Vector{CandidateV2}
end

function check_region(region, image)
    points = region.polygon
    n = length(points)
    3 <= n <= 32 || throw(ArgumentError("invalid polygon vertex count"))
    winding = 0
    for i in eachindex(points)
        # Promote before subtraction. Cross products can exceed Int64.
        x, y = Int128.(points[i])
        x <= image.width && y <= image.height || throw(ArgumentError("region outside image"))
        next = mod1(i + 1, n)
        u, v = Int128.(points[next])
        for j in eachindex(points)
            (j == i || j == next) && continue
            a, b = Int128.(points[j])
            side = sign((u - x) * (b - y) - (v - y) * (a - x))
            side != 0 && (winding == 0 || winding == side) ||
                throw(ArgumentError("expected strictly convex polygon in boundary order"))
            winding = side
        end
    end
end

# RFC 5646 syntax, including private use and irregular grandfathered tags.
const RESULT_LANGUAGE = r"""(?ix)\A(?:
    (?:[a-z]{2,3}(?:-[a-z]{3}){0,3}|[a-z]{4,8})
    (?:-[a-z]{4})?(?:-[a-z]{2}|-[0-9]{3})?
    (?:-(?:[a-z0-9]{5,8}|[0-9][a-z0-9]{3}))*
    (?:-[0-9a-wy-z](?:-[a-z0-9]{2,8})+)*(?:-x(?:-[a-z0-9]{1,8})+)?
    |x(?:-[a-z0-9]{1,8})+
    |en-GB-oed|i-(?:ami|bnn|default|enochian|hak|klingon|lux|mingo|navajo|pwn|tao|tay|tsu)
    |sgn-(?:BE-FR|BE-NL|CH-DE)
)\z"""

function validate_result(result::RecognitionV2)
    result.version == RESULT_VERSION_V2 || throw(ArgumentError("expected result v2"))
    isascii(result.language) && occursin(RESULT_LANGUAGE, result.language) ||
        throw(ArgumentError("invalid language tag"))
    all(s -> !isempty(strip(s)), (result.model.id, result.model.version)) ||
        throw(ArgumentError("missing model id or version"))
    image = result.image
    if !isnothing(image)
        !isempty(strip(image.id)) && !isempty(strip(image.revision)) &&
            image.width > 0 && image.height > 0 && image.orientation in (0, 90, 180, 270) ||
            throw(ArgumentError("invalid image source"))
    end
    previous = 1.0
    for candidate in result.candidates
        0 <= candidate.score <= previous || throw(ArgumentError("invalid or unordered score"))
        previous = candidate.score
        n = length(candidate.text)
        n > 0 || throw(ArgumentError("empty text"))
        for span in candidate.spans
            first, stop = span.chars
            first < stop <= n && (span.kind == word || stop - first == 1) ||
                throw(ArgumentError("invalid scalar range"))
            isempty(span.ink) && isempty(span.regions) && throw(ArgumentError("span has no links"))
            all(r -> r.start < r.stop, span.ink) || throw(ArgumentError("empty ink range"))
            for region in span.regions
                isnothing(image) && throw(ArgumentError("missing image source"))
                check_region(region, image)
            end
        end
    end
    return result
end

"""Also check original stroke lengths in input order and the actual page descriptor."""
function validate_result(result::RecognitionV2, stroke_lengths, image::Union{Nothing,ImageSource})
    validate_result(result)
    image == result.image || throw(ArgumentError("missing or stale image source"))
    for c in result.candidates, s in c.spans, r in s.ink
        r.stroke < length(stroke_lengths) && r.stop <= stroke_lengths[Int(r.stroke) + 1] ||
            throw(ArgumentError("ink range outside input"))
    end
    return result
end

# JSON.jl normally keeps the last value of a repeated key.
struct ResultObject <: AbstractDict{String,Any}
    fields::Dict{String,Any}
end
ResultObject() = ResultObject(Dict{String,Any}())
Base.length(o::ResultObject) = length(o.fields)
Base.iterate(o::ResultObject, state...) = iterate(o.fields, state...)
Base.getindex(o::ResultObject, key) = o.fields[key]
function Base.setindex!(o::ResultObject, value, key)
    haskey(o.fields, key) && throw(ArgumentError("duplicate key $key"))
    o.fields[key] = value
end

function result_fields(o, names...)
    o isa ResultObject && length(o) == length(names) && all(k -> haskey(o.fields, k), names) ||
        throw(ArgumentError("expected fields $(join(names, ", "))"))
end

result_string(s) = s isa String && isvalid(s) ? s : throw(ArgumentError("expected a string"))
result_array(a) = a isa Vector ? a : throw(ArgumentError("expected an array"))
result_index(i) = i isa Integer && !(i isa Bool) && 0 <= i <= typemax(UInt32) ?
    UInt32(i) : throw(ArgumentError("expected an unsigned 32-bit integer"))

function parse_image(o)
    isnothing(o) && return nothing
    result_fields(o, "id", "revision", "width", "height", "orientation")
    degrees = result_index(o["orientation"])
    degrees in (0, 90, 180, 270) || throw(ArgumentError("invalid orientation"))
    return ImageSource(result_string(o["id"]), result_string(o["revision"]),
                       result_index(o["width"]), result_index(o["height"]), degrees)
end

function parse_region(o)
    result_fields(o, "polygon")
    points = NTuple{2,UInt32}[]
    for p in result_array(o["polygon"])
        length(result_array(p)) == 2 || throw(ArgumentError("expected [x, y]"))
        push!(points, (result_index(p[1]), result_index(p[2])))
    end
    return Region(points)
end

function parse_result_span(o, v1)
    names = ("kind", "chars", "ink")
    v1 ? result_fields(o, names...) : result_fields(o, names..., "regions")
    kind = o["kind"] == "character" ? character :
           o["kind"] == "word" ? word : throw(ArgumentError("invalid span kind"))
    chars = o["chars"]
    result_fields(chars, "start", "end")
    ink = InkRange[]
    for r in result_array(o["ink"])
        result_fields(r, "stroke", "start", "end")
        push!(ink, InkRange(result_index(r["stroke"]), result_index(r["start"]), result_index(r["end"])))
    end
    regions = v1 ? Region[] : Region[parse_region(r) for r in result_array(o["regions"])]
    return SpanV2(kind, (start = result_index(chars["start"]), stop = result_index(chars["end"])), ink, regions)
end

"""Read a v1 or v2 JSON snapshot, promoting v1 ink links to v2."""
function parse_result(json::AbstractString)
    o = JSON.parse(json; dicttype = ResultObject)
    o isa ResultObject && haskey(o.fields, "version") || throw(ArgumentError("missing version"))
    version = result_index(o["version"])
    version in (RESULT_VERSION, RESULT_VERSION_V2) || throw(ArgumentError("unsupported result version"))
    v1 = version == RESULT_VERSION
    names = ("version", "partial", "language", "model", "candidates")
    v1 ? result_fields(o, names...) : result_fields(o, names..., "image")
    o["partial"] isa Bool || throw(ArgumentError("expected boolean partial"))
    model = o["model"]
    result_fields(model, "id", "version")
    candidates = CandidateV2[]
    for c in result_array(o["candidates"])
        result_fields(c, "text", "score", "spans")
        score = c["score"]
        score isa Real && !(score isa Bool) || throw(ArgumentError("expected numeric score"))
        spans = SpanV2[parse_result_span(s, v1) for s in result_array(c["spans"])]
        push!(candidates, CandidateV2(result_string(c["text"]), score, spans))
    end
    return validate_result(RecognitionV2(RESULT_VERSION_V2, o["partial"], result_string(o["language"]),
        Model(result_string(model["id"]), result_string(model["version"])),
        v1 ? nothing : parse_image(o["image"]), candidates))
end

"""Validate and encode a version 2 result with exclusive JSON end offsets."""
function result_json(result::RecognitionV2)
    validate_result(result)
    span(s) = (; kind = string(s.kind), chars = (; start = s.chars.start, var"end" = s.chars.stop),
               ink = [(; r.stroke, r.start, var"end" = r.stop) for r in s.ink], s.regions)
    candidates = [(; c.text, c.score, spans = span.(c.spans)) for c in result.candidates]
    return JSON.json((; result.version, result.partial, result.language, result.model, result.image, candidates))
end
