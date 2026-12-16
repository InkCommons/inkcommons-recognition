# Recognition result v1. Offsets stay zero-based and half-open, even in Julia.
# The stop fields correspond to JSON "end". See docs/spec/recognition-result.md.
const RESULT_VERSION = UInt32(1)

struct InkRange
    stroke::UInt32
    start::UInt32
    stop::UInt32
end

@enum SpanKind word character

struct Span
    kind::SpanKind
    chars::@NamedTuple{start::UInt32, stop::UInt32}
    ink::Vector{InkRange}
end

struct Candidate
    text::String
    score::Float64
    spans::Vector{Span}
end

struct Model
    id::String
    version::String
end

struct Recognition
    version::UInt32
    partial::Bool
    language::String
    model::Model
    candidates::Vector{Candidate}
end
