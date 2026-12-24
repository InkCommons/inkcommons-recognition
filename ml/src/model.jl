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

"""
    widen_model(model::CtcModel, hidden; seed = 211, scale = 0.1f0)

Function-preserving widening of every BiLSTM layer from its width to `hidden`
units per direction (M2.11). The old units keep their weights. New units get
seeded uniform input, recurrent and bias weights in `[-scale, scale]`, and
every weight from a new unit to an old unit, to the next layer and to the CTC
head is zero, so the widened model computes the same log probabilities as
`model` before any training. Training then moves the zero weights first.

Flux stores the four LSTM gates as consecutive blocks of rows (input, forget,
cell, output); a layer above the first reads `[forward; backward]`.
"""
function widen_model(model::CtcModel, hidden::Integer; seed = 211, scale = 0.1f0)
    old = size(first(model.encoder.layers).forward.cell.Wh, 2)
    hidden > old || throw(ArgumentError("widen_model: $hidden is not wider than $old"))
    layers = length(model.encoder.layers)
    classes = length(model.head.bias)
    wide = CtcModel(classes; layers, hidden, seed)
    rng = Xoshiro(seed)
    noise(dims...) = scale .* (2 .* rand(rng, Float32, dims...) .- 1)
    rows = [g * hidden .+ (1:old) for g in 0:3]          # old units, per gate
    oldrows = [g * old .+ (1:old) for g in 0:3]
    # Columns of a layer input made of [forward; backward] outputs.
    incols(i) = i == 1 ? (1:3, 1:3) : ([1:old; hidden .+ (1:old)], 1:2old)
    for (i, (small, big)) in enumerate(zip(model.encoder.layers, wide.encoder.layers))
        new, src = incols(i)
        for dir in (:forward, :backward)
            a, b = getfield(small, dir).cell, getfield(big, dir).cell
            b.Wi .= noise(size(b.Wi)...)
            b.Wh .= noise(size(b.Wh)...)
            b.bias .= noise(size(b.bias)...)
            for (r, o) in zip(rows, oldrows)
                # Old units see only old inputs and old hidden state.
                b.Wi[r, :] .= 0
                b.Wi[r, new] .= a.Wi[o, src]
                b.Wh[r, :] .= 0
                b.Wh[r, 1:old] .= a.Wh[o, :]
                b.bias[r] .= a.bias[o]
            end
        end
    end
    wide.head.weight .= 0
    wide.head.weight[:, [1:old; hidden .+ (1:old)]] .= model.head.weight
    wide.head.bias .= model.head.bias
    return wide
end
