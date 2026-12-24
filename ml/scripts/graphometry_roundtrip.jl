# Identifiability round trip of graphometry style measurements (ADR 0043, 5a).
# Synthetic ink only. Input: lines.tsv written by
#   cargo run --release -p inkcommons-graphometry --example roundtrip -- DIR WRITERS SEED
# Usage:
#   julia --startup-file=no ml/scripts/graphometry_roundtrip.jl DIR/lines.tsv OUT.md [SEED]
# Uses only the standard library. Writes a Markdown table and OUT.json (manifest).
using LinearAlgebra, Statistics, Random, Printf

const PARAMS = ["slant", "width", "size", "word_spacing", "speed", "variation",
                "upper_height", "lower_depth", "lift_rate", "upper_loops"]
# The measurement designed for each parameter (ADR 0043 catalogue).
const DESIGNED = Dict("slant" => "slant", "width" => "letter_width", "size" => "x_height",
    "word_spacing" => "word_gap", "speed" => "speed", "variation" => "height_cv",
    "upper_height" => "ascender_ratio", "lower_depth" => "descender_ratio",
    "lift_rate" => "lift_before_round", "upper_loops" => "looped_ascenders")

function read_tsv(path)
    lines = readlines(path)
    header = split(lines[1], '\t')
    rows = [split(l, '\t') for l in lines[2:end]]
    col(name) = [r[findfirst(==(name), header)] for r in rows]
    num(v) = v == "NA" ? NaN : parse(Float64, v)
    measures = [String(h[3:end]) for h in header if startswith(h, "m_")]
    (; writer = parse.(Int, col("writer")), set = String.(col("set")),
       p = Dict(n => num.(col("p_" * n)) for n in PARAMS),
       m = Dict(n => num.(col("m_" * n)) for n in measures), measures)
end

nanmedian(v) = (w = filter(!isnan, v); isempty(w) ? NaN : median(w))
nanmean(v) = (w = filter(!isnan, v); isempty(w) ? NaN : mean(w))

# One profile per writer and set: median over lines (mean for rates).
function profiles(d)
    keys_ = sort(unique(zip(d.writer, d.set)))
    rates = Set(["connection_rate", "lift_before_round", "looped_ascenders"])
    P = [d.p[n][findfirst(i -> (d.writer[i], d.set[i]) == k, eachindex(d.writer))]
         for k in keys_, n in PARAMS]
    M = [begin
             idx = findall(i -> (d.writer[i], d.set[i]) == k, eachindex(d.writer))
             (n in rates ? nanmean : nanmedian)(d.m[n][idx])
         end for k in keys_, n in d.measures]
    (; keys = keys_, P, M)
end

# Features: measurements, log x-height, and all second-order terms, standardised.
function features(M, measures; quadratic)
    X = copy(M)
    X[:, findfirst(==("x_height"), measures)] .= log.(X[:, findfirst(==("x_height"), measures)])
    for j in axes(X, 2)  # missing values (rare) take the column median
        c = view(X, :, j); med = nanmedian(c); c[isnan.(c)] .= isnan(med) ? 0.0 : med
    end
    quadratic || return X
    cols = AbstractVecOrMat{Float64}[X]
    for i in axes(X, 2), j in i:size(X, 2)
        push!(cols, X[:, i] .* X[:, j])
    end
    hcat(cols...)
end

function ridge(X, y, λ)
    μ, σ = mean(X; dims = 1), std(X; dims = 1) .+ 1e-12
    Z = (X .- μ) ./ σ
    β = (Z' * Z + λ * I) \ (Z' * (y .- mean(y)))
    x -> ((x .- μ) ./ σ) * β .+ mean(y)
end

# Choose λ by 5-fold cross-validation inside the calibration writers.
function fit(X, y, rng)
    folds = mod1.(randperm(rng, length(y)), 5)
    best = (Inf, 1.0)
    for λ in (1e-3, 1e-2, 1e-1, 1.0, 10.0, 100.0)
        err = sum(sum(abs2, ridge(X[folds .!= k, :], y[folds .!= k], λ)(X[folds .== k, :]) -
                  y[folds .== k]) for k in 1:5)
        err < best[1] && (best = (err, λ))
    end
    ridge(X, y, best[2])
end

r2(y, ŷ) = 1 - sum(abs2, y - ŷ) / sum(abs2, y .- mean(y))

function main(path, out, seed)
    d = read_tsv(path)
    pr = profiles(d)
    rng = Xoshiro(seed)
    writers = sort(unique(first.(pr.keys)))
    shuffle!(rng, writers)
    ncal = round(Int, 0.7 * length(writers))
    cal, held = Set(writers[1:ncal]), Set(writers[ncal+1:end])
    seta = [k[2] == "a" for k in pr.keys]
    incal = [k[1] in cal for k in pr.keys] .& seta
    inheld = [k[1] in held for k in pr.keys] .& seta
    Xq = features(pr.M, d.measures; quadratic = true)
    Xl = features(pr.M, d.measures; quadratic = false)
    results = []
    errors = zeros(count(inheld), length(PARAMS))
    for (j, n) in enumerate(PARAMS)
        y = pr.P[:, j]
        lo, hi = extrema(y)
        k = findfirst(==(DESIGNED[n]), d.measures)
        single = fit(Xl[incal, k:k], y[incal], rng)(Xl[inheld, k:k])
        lin = fit(Xl[incal, :], y[incal], rng)(Xl[inheld, :])
        f = fit(Xq[incal, :], y[incal], rng)
        quad = f(Xq[inheld, :])
        if n == "upper_loops"
            quad = clamp.(quad, 0, 1)
        end
        errors[:, j] = quad - y[inheld]
        rmse = sqrt(mean(abs2, quad - y[inheld]))
        acc = n == "upper_loops" ? mean((quad .> 0.5) .== (y[inheld] .> 0.5)) : NaN
        push!(results, (; n, range = (lo, hi), rmse, nrmse = rmse / (hi - lo),
            r2_single = r2(y[inheld], single), r2_lin = r2(y[inheld], lin),
            r2 = r2(y[inheld], quad), acc, designed = DESIGNED[n]))
    end
    C = cor(errors)
    # Sensitivity of each designed measurement to every parameter: standardised
    # regression coefficients of the measurement on all parameters (calibration writers).
    S = zeros(length(PARAMS), length(PARAMS))
    Pz = (pr.P[incal, :] .- mean(pr.P[incal, :]; dims = 1)) ./ std(pr.P[incal, :]; dims = 1)
    for (i, n) in enumerate(PARAMS)
        m = Xl[incal, findfirst(==(DESIGNED[n]), d.measures)]
        S[i, :] = [Pz ones(size(Pz, 1))] \ ((m .- mean(m)) ./ std(m)) |> b -> b[1:end-1]
    end
    # Same writer on different text: distance between its two profiles against
    # distances between different writers, in standardised measurement space.
    keep = vec(std(Xl; dims = 1)) .> 0
    Z = (Xl[:, keep] .- mean(Xl[:, keep]; dims = 1)) ./ std(Xl[:, keep]; dims = 1)
    heldw = sort(collect(held))
    rowof = Dict(k => i for (i, k) in enumerate(pr.keys))
    within = [norm(Z[rowof[(w, "a")], :] - Z[rowof[(w, "b")], :]) for w in heldw]
    between = [norm(Z[rowof[(v, "a")], :] - Z[rowof[(w, "b")], :]) for v in heldw for w in heldw if v != w]
    closer = mean(within[i] < nanmedian(between) for i in eachindex(within))
    nearest = mean(begin
        da = Z[rowof[(w, "a")], :]
        argmin(v -> norm(da - Z[rowof[(v, "b")], :]), heldw) == w
    end for w in heldw)

    io = IOBuffer()
    println(io, "| Parameter | Range | Designed measurement | R² designed only | R² linear, all | R² quadratic, all | RMSE | RMSE / range |")
    println(io, "| --- | --- | --- | --- | --- | --- | --- | --- |")
    for r in results
        extra = isnan(r.acc) ? "" : @sprintf(" (accuracy %.3f)", r.acc)
        @printf(io, "| %s | %.2f–%.2f | %s | %.3f | %.3f | %.3f%s | %.3f | %.3f |\n", r.n,
            r.range..., r.designed, r.r2_single, r.r2_lin, r.r2, extra, r.rmse, r.nrmse)
    end
    println(io, "\nCorrelation of recovery errors (quadratic estimator), |r| ≥ 0.3:\n")
    for i in 1:length(PARAMS), j in i+1:length(PARAMS)
        abs(C[i, j]) >= 0.3 && @printf(io, "- %s × %s: %.2f\n", PARAMS[i], PARAMS[j], C[i, j])
    end
    println(io, "\nSensitivity of each designed measurement (standardised coefficients, |b| ≥ 0.15):\n")
    println(io, "| Measurement | " * join(PARAMS, " | ") * " |")
    println(io, "| --- |" * repeat(" --- |", length(PARAMS)))
    for (i, n) in enumerate(PARAMS)
        cells = [abs(S[i, j]) >= 0.15 ? @sprintf("%.2f", S[i, j]) : "" for j in eachindex(PARAMS)]
        println(io, "| ", DESIGNED[n], " | ", join(cells, " | "), " |")
    end
    @printf(io, "\nSame writer, different text (%d held-out writers): %.0f %% of writers are closer to their own second profile than the median between-writer distance; the nearest second profile is the writer's own for %.0f %%. Median within %.2f, median between %.2f.\n",
        length(heldw), 100closer, 100nearest, median(within), median(between))
    report = String(take!(io))
    write(out, report)
    write(splitext(out)[1] * ".json", """
    {"input": "$(path)", "input_lines": $(length(d.writer)), "writers": $(length(writers)),
     "calibration_writers": $(ncal), "heldout_writers": $(length(held)), "seed": $(seed),
     "profile": "median over the 8 lines of set a (mean for rates)",
     "estimators": "ridge, lambda by 5-fold CV within calibration writers",
     "julia": "$(VERSION)"}
    """)
    print(report)
end

main(ARGS[1], ARGS[2], length(ARGS) >= 3 ? parse(Int, ARGS[3]) : 2026)
