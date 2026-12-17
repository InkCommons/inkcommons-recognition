import Flux
using Random: shuffle!, Xoshiro

frames(s) = size(s.features, 2)

# Mix neighbours within length buckets each epoch, then shuffle batch order.
function batches(rng, sorted, batch_size)
    order = copy(sorted)
    for bucket in Iterators.partition(order, 4batch_size)
        shuffle!(rng, bucket)
    end
    return shuffle!(rng, collect(Iterators.partition(order, batch_size)))
end

function pack(samples)
    lengths = frames.(samples)
    x = zeros(Float32, 3, maximum(lengths), length(samples))
    for (j, s) in enumerate(samples)
        x[:, 1:lengths[j], j] .= s.features
    end
    # Reverse only the real prefix. Both scans start at a real endpoint,
    # and padding cannot feed back into a valid frame in the next layer.
    rev = [CartesianIndex(i <= n ? n+1-i : i, j)
           for i in axes(x, 2), (j, n) in enumerate(lengths)]
    return x, rev, [s.labels for s in samples], lengths
end

function batch_logits(model, x, rev)
    for layer in model.encoder
        back = layer.backward(x[:, rev])
        x = vcat(layer.forward(x), back[:, rev])
    end
    return model.head(x)
end

function batch_loss(model, x, rev, targets, lengths)
    scores = batch_logits(model, x, rev)
    losses = map(eachslice(scores; dims = 3), targets, lengths) do s, y, n
        Flux.Losses.ctc_loss(s[:, 1:n], y) / length(y)
    end
    return sum(losses) / length(losses)
end

function train_epoch!(model, opt, sorted, batch_size, rng)
    total = 0.0
    for samples in batches(rng, sorted, batch_size)
        batch = pack(samples)
        loss, grad = Flux.withgradient(m -> batch_loss(m, batch...), model)
        isfinite(loss) || error("non-finite CTC loss")
        Flux.update!(opt, model, grad[1])
        total += loss * length(samples)
    end
    return total / length(sorted)
end
