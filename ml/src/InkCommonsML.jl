"""
    InkCommonsML

Training and research code for InkCommons Recognition, in Julia.

Everything that runs on the user's device lives in the Rust crates. This
package trains models and analyses results. It calls Rust through its C
interface for preprocessing. Trained weights are exported as safetensors so that the
Rust runtime can load them (task M3.1).
"""
module InkCommonsML

using Libdl
import Flux, JSON, SHA
using Random: Xoshiro

export FeatureConfig, FEATURES_VERSION, preprocess, read_inkml, mark_order, reorder_ink
export ctc_greedy_decode
export CtcModel, logits, ctc_loss, save_model, widen_model

include("result.jl")
include("result_v2.jl")
include("math_result.jl")
include("inkml.jl")
include("preprocess.jl")
include("model.jl")
include("export.jl")
include("latex_lm.jl")

"""
    ctc_greedy_decode(scores, alphabet; blank = 1)

Decode a CTC output matrix of size `(classes, frames)` by taking the best
class per frame, merging repeats and removing blanks. `alphabet[k]` is the
character of class `k`. The blank class has no character.
"""
function ctc_greedy_decode(scores::AbstractMatrix, alphabet::AbstractVector{<:AbstractChar}; blank::Integer = 1)
    size(scores, 1) == length(alphabet) || throw(DimensionMismatch("one character per class"))
    out = Char[]
    previous = 0
    for frame in axes(scores, 2)
        best = argmax(view(scores, :, frame))
        if best != previous && best != blank
            push!(out, alphabet[best])
        end
        previous = best
    end
    return String(out)
end

end
