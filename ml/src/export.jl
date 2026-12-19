include("safetensors.jl")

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
    _, ext = splitext(path)
    ext == ".safetensors" || throw(ArgumentError("expected a .safetensors path"))
    config.version in (FEATURES_VERSION, FEATURES_VERSION_START) && config.step > 0 &&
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
    # Optional training mark order (ADR 0027).
    if hasproperty(metadata, :mark_order)
        mode = string(metadata.mark_order)
        mode in ("off", "strokes", "split") || throw(ArgumentError("unsupported mark order"))
        info = merge(info, (mark_order = mode,))
    end
    write_tensors(path, text, info, model_tensors(model))
end
