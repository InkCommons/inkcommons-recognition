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

function write_tensors(path, text, info, tensors)
    header = Dict{String,Any}("__metadata__" => info)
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
    write(splitext(path)[1] * ".alphabet.txt", text)
    return nothing
end
