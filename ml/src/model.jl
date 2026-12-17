struct BiLSTM{L}
    forward::L
    backward::L
end
Flux.@layer BiLSTM

function (layer::BiLSTM)(x)
    backward = layer.backward(reverse(x; dims = 2))
    return vcat(layer.forward(x), reverse(backward; dims = 2))
end

"""
    CtcModel(classes; layers = 3, hidden = 64, seed = 7)

Stack bidirectional Flux LSTMs over one 3 × frames line from `preprocess`.
The result of calling the model is a classes × frames matrix of natural log
probabilities. Include one blank in the class count. State resets on each call.
"""
struct CtcModel{E,H}
    encoder::E
    head::H
end
Flux.@layer CtcModel

function CtcModel(classes::Integer; layers::Integer = 3, hidden::Integer = 64, seed = 7)
    2 <= classes <= 4096 || throw(ArgumentError("invalid class count"))
    1 <= layers <= 16 || throw(ArgumentError("invalid layer count"))
    1 <= hidden <= 1024 || throw(ArgumentError("invalid hidden width"))
    rng = Xoshiro(seed)
    init = Flux.glorot_uniform(rng)
    direction(width) = Flux.LSTM(width => hidden; init_kernel = init, init_recurrent_kernel = init)
    stack = ntuple(layers) do i
        width = i == 1 ? 3 : 2hidden
        BiLSTM(direction(width), direction(width))
    end
    return CtcModel(Flux.Chain(stack...), Flux.Dense(2hidden => classes; init))
end

"""Unnormalised projection, one column per input frame."""
function logits(model::CtcModel, features::AbstractMatrix)
    size(features, 1) == 3 && size(features, 2) > 0 ||
        throw(DimensionMismatch("expected a non-empty 3 × frames line"))
    return model.head(model.encoder(features))
end

(model::CtcModel)(features) = Flux.logsoftmax(logits(model, features); dims = 1)

"""
    ctc_loss(model, features, labels; blank = number_of_classes)

CTC negative log likelihood for one line. Labels are one-based alphabet
indices without blanks. Flux normalises the raw logits and expects blank last.
"""
function ctc_loss(model::CtcModel, features, labels::AbstractVector{<:Integer};
                  blank = length(model.head.bias))
    classes = length(model.head.bias)
    1 <= blank <= classes && all(i -> 1 <= i <= classes && i != blank, labels) ||
        throw(ArgumentError("invalid blank or target class"))
    repeats = count(i -> labels[i] == labels[i-1], 2:length(labels))
    length(labels) + repeats <= size(features, 2) ||
        throw(ArgumentError("too few frames for CTC target"))
    scores = logits(model, features)
    isempty(labels) && return -sum(Flux.logsoftmax(scores; dims = 1)[blank, :])
    if blank != classes
        order = [1:blank-1; blank+1:classes; blank]
        return Flux.Losses.ctc_loss(scores[order, :], labels .- (labels .> blank))
    end
    return Flux.Losses.ctc_loss(scores, labels)
end
