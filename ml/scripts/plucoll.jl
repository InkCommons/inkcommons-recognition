# CPU adaptation of the pinned M2.2 expanded model. No test ink or probes.
include("train.jl")

# Inverse of save_model for a trusted local v1 export with the same architecture.
function restore!(model, path)
    open(path) do io
        header = JSON.parse(read(io, Int(ltoh(read(io, UInt64)))))
        start = position(io)
        for (name, tensor) in InkCommonsML.model_tensors(model)
            info = header[name]
            first, last = info["data_offsets"]
            info["dtype"] == "F32" && Tuple(info["shape"]) == size(tensor) &&
                last - first == sizeof(tensor) || error("incompatible tensor $name")
            seek(io, start + first)
            values = reinterpret(Float32, ltoh.(read!(io, Vector{UInt32}(undef, length(tensor)))))
            tensor .= ndims(tensor) == 1 ? values : permutedims(reshape(values, reverse(size(tensor))))
        end
    end
end

function adapt(weights, corpus, out)
    BLAS.set_num_threads(1)
    threads = Threads.nthreads()
    threads <= 4 || error("use at most four threads")
    model_sha256 = digest(weights)
    model_sha256 == "de33929c32362ad3f152961169c1202289bb1a3348927861ff7e32a57234eef4" ||
        error("expected M2.2 expanded")
    labels = splitext(weights)[1] * ".alphabet.txt"
    alphabet_sha256 = digest(labels)
    alphabet_sha256 == "1901880b3fe77d0e58fa06d7ca9c3b0ba8700be48b329818a0d55c7c8a7d6231" ||
        error("unexpected alphabet")
    chars = only.(readlines(labels)[1:end-1])
    path = joinpath(corpus, "manifest.json")
    manifest = JSON.parsefile(path)
    source = only(manifest["sources"])
    source["id"] == "plucoll" && source["protocol"]["id"] == "nluk-v1" &&
        manifest["config"]["y_axis"] == "up" || error("expected PluColl NLUK v1")
    groups, hashes = indexes(corpus, manifest; nluk = true)
    training_commit = readchomp(`git -C $ROOT rev-parse HEAD`)
    settings = (; weights, model_sha256, alphabet_sha256, corpus, out, training_commit,
                manifest_sha256 = digest(path), index_sha256 = hashes, threads, blas_threads = 1,
                julia = string(VERSION), flux = string(pkgversion(Flux)), seed = 7,
                features_version = FEATURES_VERSION, step = 0.15f0, y_up = true,
                epochs = 10, patience = 3, batch_size = 32, optimizer = "Adam",
                learning_rate = 0.001f0, clip_norm = 5f0, decoder = "greedy")
    model = CtcModel(length(chars) + 1; seed = settings.seed)
    restore!(model, weights)
    config = FeatureConfig(step = settings.step)
    fit!(model, settings, groups, chars, config, "inkcommons/plucoll-ctc"; y_up = true)
end

if abspath(PROGRAM_FILE) == @__FILE__
    length(ARGS) == 3 || error("plucoll.jl MODEL.safetensors CORPUS NEW_OUT")
    adapt(ARGS...)
end
