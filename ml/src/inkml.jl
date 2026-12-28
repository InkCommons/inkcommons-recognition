# InkML annotation profile v1 and v2. See docs/spec/inkml-profile.md.
const INKML_PROFILE_VERSION = UInt32(1)
"""Profile v2 (ADR 0040): group-level truth, language, direction and source."""
const INKML_GROUP_VERSION = UInt32(2)
const INKML_PROFILE_VERSIONS = (INKML_PROFILE_VERSION, INKML_GROUP_VERSION)

"""Exact tokens of the optional `direction` annotation (ADR 0040)."""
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

"""
A `traceGroup` of a v2 profile with its own `truth`, `language`, `direction`
or `source`. `strokes` holds zero-based, half-open stroke ordinals, never
empty. `nothing` inherits the document value or the enclosing group's.
"""
struct InkMLGroup
    id::Union{Nothing,String}
    strokes::@NamedTuple{start::UInt32, stop::UInt32}
    truth::Union{Nothing,String}
    language::Union{Nothing,String}
    direction::Union{Nothing,String}
    source::Union{Nothing,String}
    function InkMLGroup(id, strokes, truth, language, direction, source)
        strokes.start < strokes.stop || throw(ArgumentError("annotated group without traces"))
        all(isnothing, (truth, language, direction, source)) &&
            throw(ArgumentError("group without truth, language, direction or source"))
        return new(id, strokes, truth, language, inkml_direction(direction), source)
    end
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
    # v2 only, in document order: an inner group follows its enclosing group.
    groups::Vector{InkMLGroup}
    function InkMLProfile(truth, source, hand, seed, language, direction, payload::InkMLPayload,
                          groups::AbstractVector{InkMLGroup})
        payload.version in INKML_PROFILE_VERSIONS ||
            throw(ArgumentError("unsupported profile version $(payload.version)"))
        payload.version == INKML_GROUP_VERSION || isempty(groups) ||
            throw(ArgumentError("group annotations need profile v2"))
        return new(truth, source, hand, seed, language, inkml_direction(direction), payload, groups)
    end
end

# Without groups, or also without a direction: unspecified.
InkMLProfile(truth, source, hand, seed, language, direction, payload::InkMLPayload) =
    InkMLProfile(truth, source, hand, seed, language, direction, payload, InkMLGroup[])
InkMLProfile(truth, source, hand, seed, language, payload::InkMLPayload) =
    InkMLProfile(truth, source, hand, seed, language, nothing, payload)

"""
    inkml_group_value(groups, key, stroke, document)

Effective `key` (`:truth`, `:language`, `:direction` or `:source`) of the
zero-based `stroke`: the value of the innermost group holding it that has
one, otherwise `document`. `groups` are in document order, as returned by
`read_inkml` and stored in [`InkMLProfile`].
"""
function inkml_group_value(groups, key::Symbol, stroke::Integer, document)
    key in (:truth, :language, :direction, :source) ||
        throw(ArgumentError("not a group annotation: $key"))
    for group in Iterators.reverse(groups)
        value = getfield(group, key)
        group.strokes.start <= stroke < group.strokes.stop && !isnothing(value) && return value
    end
    return document
end
