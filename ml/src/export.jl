# The v1 interchange format is specified in docs/spec/model-format.md.
function alphabet_text(alphabet, classes)
    entries = string.(alphabet)
    length(entries) == classes && allunique(entries) && count(==("<blank>"), entries) == 1 ||
        throw(ArgumentError("expected one unique entry per class including <blank>"))
    for entry in entries
        entry == "<blank>" && continue
        isvalid(entry) && length(entry) == 1 && entry ∉ ("\r", "\n") ||
            throw(ArgumentError("expected one Unicode scalar per label"))
    end
    return join(entries, "\n") * "\n"
end

function model_tensors(model)
    tensors = Pair{String,Array{Float32}}[]
    for (i, layer) in enumerate(model.encoder)
        for (dir, cell) in (("forward", layer.forward.cell), ("backward", layer.backward.cell))
            prefix = "$(i-1).$dir"
            push!(tensors, "$prefix.Wi" => cell.Wi, "$prefix.Wh" => cell.Wh,
                  "$prefix.bias" => cell.bias)
        end
    end
    push!(tensors, "head.weight" => model.head.weight, "head.bias" => model.head.bias)
    return tensors
end

"""
    save_model(path, model, alphabet; metadata, config = FeatureConfig())

Write a .safetensors file and an adjacent .alphabet.txt. Supply ordered
Unicode labels including "<blank>" and a named tuple with `id`, `version`,
`languages` (BCP 47 tags) and `training_commit`. Pass the same configuration
used by `preprocess` during training.
"""
function save_model(path, model::CtcModel, alphabet; metadata, config::FeatureConfig = FeatureConfig())
    stem, ext = splitext(path)
    ext == ".safetensors" || throw(ArgumentError("expected a .safetensors path"))
    config.version == FEATURES_VERSION && config.step > 0 &&
        all(isfinite, (config.step, config.baseline, config.slant)) ||
        throw(ArgumentError("unsupported feature configuration"))
    classes, width = size(model.head.weight)
    text = alphabet_text(alphabet, classes)
    (; id, version, languages, training_commit) = metadata
    all(s -> !isempty(strip(s)), (id, version, training_commit)) ||
        throw(ArgumentError("missing model identity or training commit"))
    !isempty(languages) && all(tag -> occursin(r"^[A-Za-z0-9]+(-[A-Za-z0-9]+)*$", tag), languages) ||
        throw(ArgumentError("expected language tags"))
    info = (architecture = "bilstm-ctc-v1", layers = string(length(model.encoder)),
            hidden = string(width ÷ 2), classes = string(classes), inputs = "3",
            features_version = string(config.version), step = string(config.step),
            baseline = string(config.baseline), slant = string(config.slant),
            alphabet_sha256 = bytes2hex(SHA.sha256(text)), id = id, version = version,
            languages = join(languages, ","), training_commit = training_commit)
    header = Dict{String,Any}("__metadata__" => info)
    tensors = model_tensors(model)
    offset = 0
    for (name, tensor) in tensors
        all(isfinite, tensor) || throw(ArgumentError("non-finite parameter in $name"))
        stop = offset + sizeof(tensor)
        header[name] = (dtype = "F32", shape = size(tensor), data_offsets = (offset, stop))
        offset = stop
    end
    json = JSON.json(header)
    padded = json * " "^mod(-sizeof(json), 8)
    sizeof(padded) <= 65536 && offset <= 64 * 1024^2 || throw(ArgumentError("model too large"))
    open(path, "w") do io
        write(io, htol(UInt64(sizeof(padded))), padded)
        for (_, tensor) in tensors
            # Safetensors stores the logical [output, input] matrix in row-major order.
            values = ndims(tensor) == 2 ? permutedims(tensor) : tensor
            write(io, htol.(reinterpret(UInt32, vec(values))))
        end
    end
    write(stem * ".alphabet.txt", text)
    return nothing
end
