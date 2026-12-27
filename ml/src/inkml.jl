# InkML annotation profile v1. See docs/spec/inkml-profile.md.
const INKML_PROFILE_VERSION = UInt32(1)

"""Exact tokens of the optional document-level `direction` annotation (ADR 0040)."""
const INKML_DIRECTIONS = ("ltr", "rtl", "vertical-rl", "vertical-lr")

"""
    inkml_direction(text)

`nothing` for an absent annotation, otherwise `text` if it is exactly one of
[`INKML_DIRECTIONS`]. Absence means unspecified, never `ltr`.
"""
function inkml_direction(text::Union{Nothing,AbstractString})
    isnothing(text) && return nothing
    text in INKML_DIRECTIONS || throw(ArgumentError("unknown direction token $(repr(text))"))
    return String(text)
end

"""JSON payload. trace_ids and truth_spans map to traceIds and truthSpans."""
struct InkMLPayload
    version::UInt32
    trace_ids::Vector{Union{Nothing,String}}
    truth_spans::Vector{Span}
    recognition::Union{Nothing,Recognition}
end

"""Whole-sample annotations. Missing XML values and JSON null map to nothing."""
struct InkMLProfile
    truth::Union{Nothing,String}
    source::Union{Nothing,String}
    hand::Union{Nothing,String}
    seed::Union{Nothing,UInt64}
    language::Union{Nothing,String}
    direction::Union{Nothing,String}
    payload::InkMLPayload
    function InkMLProfile(truth, source, hand, seed, language, direction, payload::InkMLPayload)
        return new(truth, source, hand, seed, language, inkml_direction(direction), payload)
    end
end

# Without a direction: unspecified.
InkMLProfile(truth, source, hand, seed, language, payload::InkMLPayload) =
    InkMLProfile(truth, source, hand, seed, language, nothing, payload)
