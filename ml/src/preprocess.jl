# Keep the isbits layouts in sync with crates/preprocess-ffi/preprocess.h.
const FEATURES_VERSION = UInt32(1)

"""Line feature settings. Baseline is dy/dx and slant is dx/dy after baseline correction."""
Base.@kwdef struct FeatureConfig
    version::UInt32 = FEATURES_VERSION
    step::Float32 = 0.05f0
    baseline::Float32 = 0
    slant::Float32 = 0
end

struct FeatureOutput
    rows::Ptr{Float32}
    index_map::Ptr{UInt32}
    len::Csize_t
    owner::Ptr{Cvoid}
end

function preprocess_library()
    prefix = Sys.iswindows() ? "" : "lib"
    name = "$(prefix)inkcommons_preprocess_ffi.$(Libdl.dlext)"
    default = normpath(joinpath(@__DIR__, "..", "..", "target", "release", name))
    return get(ENV, "INKCOMMONS_PREPROCESS_LIB", default)
end

# Load on first use and keep the same library open across training samples.
const library_lock = ReentrantLock()
const library_handle = Ref{Ptr{Cvoid}}(C_NULL)

function preprocess_handle()
    lock(library_lock) do
        if library_handle[] == C_NULL
            library_handle[] = Libdl.dlopen(preprocess_library())
        end
        return library_handle[]
    end
end

function check_status(status)
    status == 0 && return
    status == 1 && throw(ArgumentError("invalid input buffers or stroke offsets"))
    status == 2 && throw(ArgumentError("unsupported feature version"))
    status == 3 && throw(ArgumentError("expected finite slopes and a positive finite step"))
    status == 4 && throw(ArgumentError("expected finite coordinates"))
    status == 5 && throw(ArgumentError("line too large to preprocess"))
    error("Rust preprocessing failed with status $status")
end

"""
    preprocess(xy, offsets; config = FeatureConfig())

Run Rust preprocessing on a 2 × points matrix in writing order. Stroke offsets
count points from zero, including the final point count. Equal offsets denote
empty strokes. Returns a named tuple of Julia-owned matrices, `features`
(3 × frames of Δx, Δy, stroke_start) and `index_map` (2 × frames of zero-based
original stroke and point indices).
"""
function preprocess(xy::AbstractMatrix{<:Real}, offsets::AbstractVector{<:Integer};
                    config::FeatureConfig = FeatureConfig())
    size(xy, 1) == 2 || throw(DimensionMismatch("expected a 2 × points matrix"))
    points = convert(Matrix{Float32}, xy)
    starts = convert(Vector{UInt32}, offsets)
    out = Ref{FeatureOutput}()
    lib = preprocess_handle()
    process = Libdl.dlsym(lib, :inkcommons_preprocess)
    release = Libdl.dlsym(lib, :inkcommons_preprocess_free)
    status = ccall(process, Int32,
        (Ptr{Float32}, Csize_t, Ptr{UInt32}, Csize_t, FeatureConfig, Ref{FeatureOutput}),
        points, size(points, 2), starts, length(starts), config, out)
    check_status(status)
    result = out[]
    n = Int(result.len)
    if n == 0
        return (features = zeros(Float32, 3, 0), index_map = zeros(UInt32, 2, 0))
    end
    try
        features = copy(unsafe_wrap(Array, result.rows, (3, n)))
        index_map = copy(unsafe_wrap(Array, result.index_map, (2, n)))
        return (; features, index_map)
    finally
        ccall(release, Cvoid, (Ptr{Cvoid},), result.owner)
    end
end

struct InkText
    bytes::Ptr{UInt8}
    len::Csize_t
end

struct SampleOutput
    xy::Ptr{Float32}
    point_count::Csize_t
    offsets::Ptr{UInt32}
    offset_count::Csize_t
    truth::InkText
    hand::InkText
    language::InkText
    direction::InkText
    version::UInt32
    groups::Ptr{Cvoid}
    group_count::Csize_t
    owner::Ptr{Cvoid}
end

struct GroupOutput
    first_stroke::UInt32
    end_stroke::UInt32
    id::InkText
    truth::InkText
    language::InkText
    direction::InkText
    source::InkText
end

"""
Read a labelled v1 or v2 profile through Rust. All returned buffers are
Julia-owned. `truth`, `hand`, `language` and `direction` are document values.
`direction` is one of `INKML_DIRECTIONS`, or `nothing` when the sample has no
`direction` annotation (unspecified, never `ltr`). `version` is the profile
version and `groups` the v2 [`InkMLGroup`](@ref)s, empty in v1. Use
[`inkml_group_value`](@ref) for the value of one stroke.
"""
function read_inkml(xml::AbstractString)
    lib = preprocess_handle()
    parse = Libdl.dlsym(lib, :inkcommons_read_inkml)
    release = Libdl.dlsym(lib, :inkcommons_sample_free)
    out = Ref{SampleOutput}()
    bytes = codeunits(String(xml))
    status = ccall(parse, Int32, (Ptr{UInt8}, Csize_t, Ref{SampleOutput}),
                   bytes, length(bytes), out)
    status == 7 && throw(ArgumentError("invalid InkML profile"))
    status == 8 && throw(ArgumentError("missing truth annotation"))
    check_status(status)
    sample = out[]
    text(s) = unsafe_string(s.bytes, Int(s.len))
    optional(s) = s.bytes == C_NULL ? nothing : text(s)
    try
        xy = copy(unsafe_wrap(Array, sample.xy, (2, Int(sample.point_count))))
        offsets = copy(unsafe_wrap(Array, sample.offsets, Int(sample.offset_count)))
        groups = InkMLGroup[]
        for i in 1:Int(sample.group_count)
            g = unsafe_load(Ptr{GroupOutput}(sample.groups), i)
            push!(groups, InkMLGroup(optional(g.id), (start = g.first_stroke, stop = g.end_stroke),
                                     optional(g.truth), optional(g.language),
                                     optional(g.direction), optional(g.source)))
        end
        return (; xy, offsets, truth = text(sample.truth), hand = text(sample.hand),
                language = text(sample.language),
                direction = sample.direction.len == 0 ? nothing : text(sample.direction),
                version = sample.version, groups)
    finally
        ccall(release, Cvoid, (Ptr{Cvoid},), sample.owner)
    end
end

struct PiecesOutput
    pieces::Ptr{UInt32}
    len::Csize_t
    owner::Ptr{Cvoid}
end

const MARK_ORDERS = (off = UInt32(0), strokes = UInt32(1), split = UInt32(2))

"""
    mark_order(xy, offsets; mode = :strokes)

Writing order with delayed accents, dots and bars moved next to their host,
computed by the Rust recogniser (docs/spec/delayed-marks.md). Returns a
3 × pieces `UInt32` matrix of zero-based stroke, first point and end point.
`mode` is `:off`, `:strokes` or `:split`. Use [`reorder_ink`] to train on the
order that recognition reads.
"""
function mark_order(xy::AbstractMatrix{<:Real}, offsets::AbstractVector{<:Integer};
                    mode::Symbol = :strokes)
    size(xy, 1) == 2 || throw(DimensionMismatch("expected a 2 × points matrix"))
    haskey(MARK_ORDERS, mode) || throw(ArgumentError("unknown mark order $mode"))
    points = convert(Matrix{Float32}, xy)
    starts = convert(Vector{UInt32}, offsets)
    out = Ref{PiecesOutput}()
    lib = preprocess_handle()
    order = Libdl.dlsym(lib, :inkcommons_mark_order)
    release = Libdl.dlsym(lib, :inkcommons_mark_order_free)
    status = ccall(order, Int32,
        (Ptr{Float32}, Csize_t, Ptr{UInt32}, Csize_t, UInt32, Ref{PiecesOutput}),
        points, size(points, 2), starts, length(starts), MARK_ORDERS[mode], out)
    check_status(status)
    result = out[]
    n = Int(result.len)
    n == 0 && return zeros(UInt32, 3, 0)
    try
        return copy(unsafe_wrap(Array, result.pieces, (3, n)))
    finally
        ccall(release, Cvoid, (Ptr{Cvoid},), result.owner)
    end
end

"""
    reorder_ink(xy, offsets, pieces)

Copy points and stroke offsets in the order given by [`mark_order`].
"""
function reorder_ink(xy::AbstractMatrix, offsets::AbstractVector{<:Integer},
                     pieces::AbstractMatrix{<:Integer})
    columns = Int[]
    starts = [0]
    for (stroke, first, last) in eachcol(pieces)
        base = offsets[stroke + 1]
        append!(columns, base + first + 1:base + last)
        push!(starts, length(columns))
    end
    return xy[:, columns], starts
end
