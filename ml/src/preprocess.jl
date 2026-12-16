# Keep the two isbits layouts in sync with crates/preprocess-ffi/preprocess.h.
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
