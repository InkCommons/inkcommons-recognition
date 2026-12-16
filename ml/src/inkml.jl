# InkML annotation profile v1. See docs/spec/inkml-profile.md.
const INKML_PROFILE_VERSION = UInt32(1)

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
    payload::InkMLPayload
end
