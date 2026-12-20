# Noise of the evaluation sets (ADR 0041, cycle 0): confidence intervals,
# paired differences, sign tests, between-seed spread and set-size power.
#
#   julia --project=ml ml/scripts/noise.jl COMMAND ARGS...
#
# Every command reads per-sample numbers only and prints aggregates only. No
# truth, reading or prompt text is ever written by the statistics commands.
#
#   line-errors READINGS.jsonl OUT.tsv
#       `inkinbox read-lines` rows (fields model, decoding, sample, category,
#       truth, top) to one row per reading: model, decoding, sample,
#       category, errors, chars, exact. Strict CER normalisation, as in
#       ml/scripts/m2_10_select.jl. OUT holds sample ids: keep it private.
#   formula-errors MODEL PER_FILE.tsv OUT.tsv
#       `inkrec score-math --per-file` rows (id, label_errors; an empty or
#       non-numeric label_errors means a wrong structure) to rows model,
#       sample, errors (empty: wrong structure). Appends when OUT exists.
#   formula-errors-analysis RESULTS.json OUT.tsv
#       `inkinbox analyse` maths results (samples -> models -> errors) to
#       the same rows; errors are token edits of the first candidate.
#   cer TSV [--by COLS] [--cluster COL] [--where K=V,...]
#       CER per group with a resampling 95 % interval.
#   paired TSV --a K=V,... --b K=V,... [--by COL] [--cluster COL]
#       CER(a) - CER(b) on the same samples, paired resampling interval.
#   sign TSV --a K=V,... --b K=V,... [--k 0,1,2]
#       Formulas within k errors: counts, rates, discordant pairs and the
#       exact two-sided sign test.
#   seeds TSV [--where K=V,...] [--metric cer|within2]
#       Between-seed spread per arm; models are named ARM-SEED.
#   power-lines TSV --a K=V,... --b K=V,... [--by COL] [--deltas 2,5]
#       [--sizes 40,80,...] [--sims 2000]
#       Power to detect a CER difference of each delta (points) with N
#       lines, by resampling the observed paired per-line differences.
#   power-formulas --discordant P,... [--deltas 5,10] [--sizes ...] [--sims N]
#       Power of the exact sign test for a formula-rate difference.
#
# Common options: --draws 10000 (resampling draws), --seed 20261220,
# --out FILE.json (results and a manifest of inputs and parameters).
import JSON
using Random
using SHA
using Unicode

const DRAWS = 10_000
const SEED = 20261220
const Z95 = 1.959963984540054
const Z80 = 0.8416212335729143

# ---------------------------------------------------------------- errors ----

# The strict CER normalisation: NFC, trimmed, runs of spaces collapsed.
strict(s) = replace(strip(Unicode.normalize(s, :NFC)), r"\s+" => " ")

function levenshtein(a, b)
    a, b = collect(a), collect(b)
    d = collect(0:length(b))
    for (i, x) in enumerate(a)
        prev, d[1] = d[1], i
        for (j, y) in enumerate(b)
            prev, d[j+1] = d[j+1], min(d[j+1] + 1, d[j] + 1, prev + (x == y ? 0 : 1))
        end
    end
    return d[end]
end

"One row per reading: errors and reference characters, never the text."
function line_errors(rows)
    out = Dict{String,String}[]
    for r in rows
        t, h = strict(r["truth"]), strict(r["top"])
        push!(out, Dict("model" => r["model"], "decoding" => get(r, "decoding", "plain"),
                        "sample" => r["sample"], "category" => get(r, "category", ""),
                        "errors" => string(levenshtein(t, h)), "chars" => string(length(t)),
                        "exact" => string(Int(t == h))))
    end
    return out
end

# ------------------------------------------------------------------ table ----

function read_table(path)
    lines = [l for l in eachline(path) if !isempty(l)]
    header = split(first(lines), '\t')
    return [Dict(String(k) => String(v) for (k, v) in zip(header, split(l, '\t'; keepempty = true)))
            for l in lines[2:end]]
end

function write_table(path, rows, cols; append = false)
    exists = append && isfile(path)
    open(path, exists ? "a" : "w") do io
        exists || println(io, join(cols, '\t'))
        for r in rows
            println(io, join((get(r, c, "") for c in cols), '\t'))
        end
    end
end

"Parse `k=v,k=v` into a filter."
parse_filter(s) = isnothing(s) || isempty(s) ? Dict{String,String}() :
    Dict(String(first(split(p, '='; limit = 2))) => String(last(split(p, '='; limit = 2))) for p in split(s, ','))

select(rows, f) = [r for r in rows if all(get(r, k, nothing) == v for (k, v) in f)]

intcol(rows, c) = [parse(Int, r[c]) for r in rows]

# -------------------------------------------------------------- resampling ----

rate(e, n) = n == 0 ? 0.0 : 100 * e / n

"Indices of each cluster, in first-seen order (each sample its own cluster without a key)."
function clusters(keys)
    order = Dict{eltype(keys),Int}()
    groups = Vector{Int}[]
    for (i, k) in enumerate(keys)
        j = get!(order, k, length(groups) + 1)
        j > length(groups) && push!(groups, Int[])
        push!(groups[j], i)
    end
    return groups
end

"Sum `x` within each cluster."
csum(x, groups) = [sum(x[g]) for g in groups]

function quantile_sorted(v, p)
    h = (length(v) - 1) * p + 1
    lo = floor(Int, h)
    return lo >= length(v) ? v[end] : v[lo] + (h - lo) * (v[lo+1] - v[lo])
end

interval(stats) = (s = sort(stats); (quantile_sorted(s, 0.025), quantile_sorted(s, 0.975)))

"""
CER (points) and its 95 % percentile interval, resampling clusters (default:
samples) with replacement.
"""
function boot_cer(errors, chars; cluster = nothing, draws = DRAWS, rng = Xoshiro(SEED))
    g = clusters(isnothing(cluster) ? collect(eachindex(errors)) : cluster)
    e, n = csum(errors, g), csum(chars, g)
    k = length(g)
    stats = Vector{Float64}(undef, draws)
    for b in 1:draws
        se = sn = 0
        for _ in 1:k
            i = rand(rng, 1:k)
            se += e[i]; sn += n[i]
        end
        stats[b] = rate(se, sn)
    end
    lo, hi = interval(stats)
    return (; cer = rate(sum(errors), sum(chars)), lo, hi, samples = length(errors), clusters = k,
            errors = sum(errors), chars = sum(chars))
end

"""
CER(a) - CER(b) in points on the same samples, with the paired 95 %
percentile interval: each draw resamples samples (or clusters) and scores
both models on the same draw.
"""
function paired_boot(ea, eb, chars; cluster = nothing, draws = DRAWS, rng = Xoshiro(SEED))
    length(ea) == length(eb) == length(chars) || throw(DimensionMismatch("paired lengths"))
    g = clusters(isnothing(cluster) ? collect(eachindex(ea)) : cluster)
    a, b, n = csum(ea, g), csum(eb, g), csum(chars, g)
    k = length(g)
    stats = Vector{Float64}(undef, draws)
    for d in 1:draws
        sa = sb = sn = 0
        for _ in 1:k
            i = rand(rng, 1:k)
            sa += a[i]; sb += b[i]; sn += n[i]
        end
        stats[d] = rate(sa, sn) - rate(sb, sn)
    end
    lo, hi = interval(stats)
    diff = rate(sum(ea), sum(chars)) - rate(sum(eb), sum(chars))
    return (; diff, lo, hi, se = se_ratio(Float64.(a .- b), Float64.(n)), samples = length(ea), clusters = k,
            excludes_zero = lo > 0 || hi < 0)
end

"Linearised standard error (points) of the ratio sum(d) / sum(n)."
function se_ratio(d, n)
    k = length(d)
    k < 2 && return NaN
    r = sum(d) / sum(n)
    return 100 * sqrt(k / (k - 1) * sum((d .- r .* n) .^ 2)) / sum(n)
end

"Minimum detectable difference (points) at 95 % confidence and 80 % power."
mdd(se) = (Z95 + Z80) * se

# --------------------------------------------------------------- sign test ----

"Exact two-sided sign test: p-value of `x` successes against `n - x`, p = 1/2."
function sign_test(x::Integer, y::Integer)
    n = x + y
    n == 0 && return 1.0
    k = min(x, y)
    # P(X <= k) for Binomial(n, 1/2), summed in log space for large n.
    lp = [logbinom(n, i) - n * log(2) for i in 0:k]
    m = maximum(lp)
    tail = exp(m) * sum(exp.(lp .- m))
    return min(1.0, 2 * tail)
end

logbinom(n, k) = lgammaish(n + 1) - lgammaish(k + 1) - lgammaish(n - k + 1)
# log((m-1)!) by summation: exact enough and dependency-free for the sizes here.
lgammaish(m) = sum(log, 1:(m-1); init = 0.0)

"Smallest number of discordant pairs, all in one direction, that is significant at `alpha`."
min_all_one_way(alpha = 0.05) = first(n for n in 1:100 if sign_test(n, 0) < alpha)

within(errors, k) = [!isnothing(e) && e <= k for e in errors]

"""
Formulas within `k` errors for a and b on the same samples (`nothing` is a
wrong structure): rates, discordant counts (b fixes, b breaks) and the sign test.
"""
function compare_within(ea, eb, k)
    a, b = within(ea, k), within(eb, k)
    fixed = count(.!a .& b); broken = count(a .& .!b)
    n = length(a)
    return (; k, n, a = count(a), b = count(b), rate_a = rate(count(a), n), rate_b = rate(count(b), n),
            fixed, broken, discordant = fixed + broken, p = sign_test(fixed, broken),
            wilson_a = wilson(count(a), n), wilson_b = wilson(count(b), n))
end

"Wilson 95 % interval of a proportion, in points."
function wilson(x, n)
    n == 0 && return (NaN, NaN)
    p = x / n; z2 = Z95^2
    c = (p + z2 / (2n)) / (1 + z2 / n)
    h = Z95 * sqrt(p * (1 - p) / n + z2 / (4n^2)) / (1 + z2 / n)
    return (100 * (c - h), 100 * (c + h))
end

# ------------------------------------------------------------------ seeds ----

mean(x) = sum(x) / length(x)
sd(x) = length(x) < 2 ? NaN : sqrt(sum((x .- mean(x)) .^ 2) / (length(x) - 1))

"Arm of a model named ARM-SEED (or ARM-SEED-eEPOCH); `nothing` otherwise."
function arm_seed(model)
    m = match(r"^(.+)-(\d+)(-e\d+)?$", model)
    isnothing(m) && return nothing
    return (arm = m[1] * something(m[3], ""), seed = m[2])
end

"Mean, standard deviation and range over the seeds of each arm."
function seed_spread(values::Dict{String,Float64})
    arms = Dict{String,Vector{Tuple{String,Float64}}}()
    for (model, v) in values
        a = arm_seed(model)
        isnothing(a) && continue
        push!(get!(arms, a.arm, Tuple{String,Float64}[]), (a.seed, v))
    end
    return Dict(a => (; seeds = length(v), mean = mean(last.(v)), sd = sd(last.(v)),
                      min = minimum(last.(v)), max = maximum(last.(v)),
                      range = maximum(last.(v)) - minimum(last.(v)))
                for (a, v) in arms if length(v) >= 2)
end

# ------------------------------------------------------------------ power ----

"""
Power to detect a CER difference of `delta` points with `size` units (lines,
or writers when `d`, `n` are per-writer sums). The observed paired
differences `d = errors_a - errors_b` and reference lengths `n` are centred
to a true difference of zero, shifted to `delta`, resampled to `size` units,
and each simulated set is judged by the linearised 95 % interval (lower
bound above zero). Returns the share of detections.
"""
function power_lines(d, n, delta, size; sims = 2000, rng = Xoshiro(SEED))
    r = sum(d) / sum(n)
    shifted = d .- r .* n .+ (delta / 100) .* n
    k = length(d)
    hits = 0
    ds = Vector{Float64}(undef, size); ns = Vector{Float64}(undef, size)
    for _ in 1:sims
        for j in 1:size
            i = rand(rng, 1:k)
            ds[j] = shifted[i]; ns[j] = n[i]
        end
        est = 100 * sum(ds) / sum(ns)
        hits += est - Z95 * se_ratio(ds, ns) > 0
    end
    return hits / sims
end

"""
Power of the exact two-sided sign test at 5 % for a formula-rate difference
of `delta` points with `size` formulas, when a share `pd` of formulas is
discordant between the two models.
"""
function power_formulas(pd, delta, size; sims = 2000, rng = Xoshiro(SEED), alpha = 0.05)
    p = pd; d = delta / 100
    d <= p || return 0.0
    pfix = (p + d) / (2p)
    # Critical counts once per number of discordant pairs.
    crit = Dict{Int,Int}()
    hits = 0
    for _ in 1:sims
        nd = count(_ -> rand(rng) < p, 1:size)
        nd == 0 && continue
        fixed = count(_ -> rand(rng) < pfix, 1:nd)
        # Smallest number of fixes (out of nd) significant in the gain direction.
        c = get!(crit, nd) do
            r = cld(nd, 2):nd
            i = findfirst(x -> sign_test(x, nd - x) < alpha, r)
            isnothing(i) ? nd + 1 : r[i]
        end
        hits += fixed >= c
    end
    return hits / sims
end

"Smallest size of `sizes` with power at least `target`, or `nothing`."
function first_size(power, sizes, target = 0.8)
    i = findfirst(s -> power(s) >= target, sizes)
    return isnothing(i) ? nothing : sizes[i]
end

# -------------------------------------------------------------------- CLI ----

function options(args)
    pos = String[]; opt = Dict{String,String}()
    i = 1
    while i <= length(args)
        if startswith(args[i], "--")
            opt[args[i][3:end]] = args[i+1]; i += 2
        else
            push!(pos, args[i]); i += 1
        end
    end
    return pos, opt
end

numbers(s, T = Float64) = [parse(T, x) for x in split(s, ',')]

function manifest(cmd, pos, opt)
    inputs = Dict(p => bytes2hex(open(sha256, p)) for p in pos if isfile(p))
    return Dict("command" => cmd, "inputs" => inputs, "options" => opt,
                "draws" => parse(Int, get(opt, "draws", string(DRAWS))),
                "seed" => parse(Int, get(opt, "seed", string(SEED))),
                "julia" => string(VERSION), "rng" => "Xoshiro",
                "script" => "ml/scripts/noise.jl")
end

fmt(x; d = 2) = isnan(x) ? "-" : string(round(x; digits = d))

"Paired per-sample arrays of a and b, by sample id; errors if the samples differ."
function pair(rows, fa, fb; cluster = nothing)
    a = Dict(r["sample"] => r for r in select(rows, fa))
    b = Dict(r["sample"] => r for r in select(rows, fb))
    keys(a) == keys(b) && !isempty(a) || error("a and b must read the same, non-empty set of samples")
    ids = sort(collect(keys(a)))
    for i in ids
        a[i]["chars"] == b[i]["chars"] || error("reference lengths differ for a sample")
    end
    return (; ids, ea = [parse(Int, a[i]["errors"]) for i in ids], eb = [parse(Int, b[i]["errors"]) for i in ids],
            n = [parse(Int, a[i]["chars"]) for i in ids], rows = [a[i] for i in ids],
            cl = isnothing(cluster) ? nothing : [a[i][cluster] for i in ids])
end

function groups_by(rows, cols)
    out = Dict{Vector{String},Vector{Dict{String,String}}}()
    for r in rows
        push!(get!(out, [get(r, c, "") for c in cols], Dict{String,String}[]), r)
    end
    return sort(collect(out); by = first)
end

function main(args)
    isempty(args) && error("usage: noise.jl COMMAND ARGS... (see the header)")
    cmd, rest = args[1], args[2:end]
    pos, opt = options(rest)
    draws = parse(Int, get(opt, "draws", string(DRAWS)))
    seed = parse(Int, get(opt, "seed", string(SEED)))
    sims = parse(Int, get(opt, "sims", "2000"))
    result = Dict{String,Any}("manifest" => manifest(cmd, pos, opt))
    if cmd == "line-errors"
        rows = [JSON.parse(l) for l in eachline(pos[1]) if !isempty(l)]
        write_table(pos[2], line_errors(rows), ["model", "decoding", "sample", "category", "errors", "chars", "exact"])
        println("wrote $(length(rows)) rows")
        return
    elseif cmd == "formula-errors"
        model, src, out = pos
        rows = [Dict("model" => model, "sample" => r["id"],
                     "errors" => something(tryparse(Int, get(r, "label_errors", "")), "") |> string)
                for r in read_table(src) if haskey(r, "id") && haskey(r, "label_errors")]
        write_table(out, rows, ["model", "sample", "errors"]; append = true)
        println("wrote $(length(rows)) rows for $model")
        return
    elseif cmd == "formula-errors-analysis"
        j = JSON.parsefile(pos[1])
        rows = Dict{String,String}[]
        for (id, s) in j["samples"], (m, v) in s["models"]
            e = get(v, "errors", nothing)
            push!(rows, Dict("model" => m, "sample" => id, "errors" => e isa Integer ? string(e) : ""))
        end
        write_table(pos[2], rows, ["model", "sample", "errors"]; append = true)
        println("wrote $(length(rows)) rows")
        return
    end
    rows = isempty(pos) ? Dict{String,String}[] : read_table(pos[1])
    rows = select(rows, parse_filter(get(opt, "where", nothing)))
    cluster = get(opt, "cluster", nothing)
    if cmd == "cer"
        by = split(get(opt, "by", "model,decoding"), ',')
        out = []
        println(join([by; "samples"; "clusters"; "cer"; "lo95"; "hi95"; "half_width"], '\t'))
        for (key, g) in groups_by(rows, by)
            s = boot_cer(intcol(g, "errors"), intcol(g, "chars");
                         cluster = isnothing(cluster) ? nothing : [r[cluster] for r in g],
                         draws, rng = Xoshiro(seed))
            println(join([key; s.samples; s.clusters; fmt(s.cer); fmt(s.lo); fmt(s.hi); fmt((s.hi - s.lo) / 2)], '\t'))
            push!(out, Dict("group" => Dict(zip(by, key)), "result" => Dict(pairs(s))))
        end
        result["cer"] = out
    elseif cmd == "paired"
        fa, fb = parse_filter(opt["a"]), parse_filter(opt["b"])
        by = haskey(opt, "by") ? [opt["by"]] : String[]
        out = []
        println(join(["group", "samples", "clusters", "diff", "lo95", "hi95", "se", "mdd80", "excludes_zero"], '\t'))
        p = pair(rows, fa, fb; cluster)
        sets = isempty(by) ? [("all", collect(eachindex(p.ids)))] :
               [(k, [i for i in eachindex(p.ids) if p.rows[i][by[1]] == k]) for k in sort(unique(r[by[1]] for r in p.rows))]
        isempty(by) || pushfirst!(sets, ("all", collect(eachindex(p.ids))))
        for (name, idx) in sets
            s = paired_boot(p.ea[idx], p.eb[idx], p.n[idx]; cluster = isnothing(p.cl) ? nothing : p.cl[idx],
                            draws, rng = Xoshiro(seed))
            println(join([name, s.samples, s.clusters, fmt(s.diff), fmt(s.lo), fmt(s.hi), fmt(s.se), fmt(mdd(s.se)), s.excludes_zero], '\t'))
            push!(out, Dict("group" => name, "result" => Dict(pairs(s)), "mdd80" => mdd(s.se)))
        end
        result["paired"] = out
    elseif cmd == "sign"
        fa, fb = parse_filter(opt["a"]), parse_filter(opt["b"])
        a = Dict(r["sample"] => tryparse(Int, r["errors"]) for r in select(rows, fa))
        b = Dict(r["sample"] => tryparse(Int, r["errors"]) for r in select(rows, fb))
        keys(a) == keys(b) && !isempty(a) || error("a and b must read the same, non-empty set of samples")
        ids = sort(collect(keys(a)))
        out = []
        println(join(["k", "formulas", "a", "b", "rate_a", "rate_b", "wilson_a", "wilson_b", "fixed", "broken", "p"], '\t'))
        for k in numbers(get(opt, "k", "0,1,2"), Int)
            s = compare_within([a[i] for i in ids], [b[i] for i in ids], k)
            println(join([k, s.n, s.a, s.b, fmt(s.rate_a; d = 1), fmt(s.rate_b; d = 1),
                          "$(fmt(s.wilson_a[1]; d=1))–$(fmt(s.wilson_a[2]; d=1))",
                          "$(fmt(s.wilson_b[1]; d=1))–$(fmt(s.wilson_b[2]; d=1))",
                          s.fixed, s.broken, fmt(s.p; d = 4)], '\t'))
            push!(out, Dict(pairs(s)))
        end
        result["sign"] = out
    elseif cmd == "seeds"
        metric = get(opt, "metric", "cer")
        values = Dict{String,Float64}()
        for (key, g) in groups_by(rows, ["model"])
            values[only(key)] = metric == "cer" ? rate(sum(intcol(g, "errors")), sum(intcol(g, "chars"))) :
                                rate(count(r -> (e = tryparse(Int, r["errors"]); !isnothing(e) && e <= 2), g), length(g))
        end
        s = seed_spread(values)
        println(join(["arm", "seeds", "mean", "sd", "min", "max", "range"], '\t'))
        for a in sort(collect(keys(s)))
            x = s[a]
            println(join([a, x.seeds, fmt(x.mean), fmt(x.sd), fmt(x.min), fmt(x.max), fmt(x.range)], '\t'))
        end
        result["seeds"] = Dict(a => Dict(pairs(x)) for (a, x) in s)
    elseif cmd == "power-lines"
        fa, fb = parse_filter(opt["a"]), parse_filter(opt["b"])
        p = pair(rows, fa, fb)
        sets = [("all", collect(eachindex(p.ids)))]
        if haskey(opt, "by")
            append!(sets, [(k, [i for i in eachindex(p.ids) if p.rows[i][opt["by"]] == k])
                           for k in sort(unique(r[opt["by"]] for r in p.rows))])
        end
        deltas = numbers(get(opt, "deltas", "2,5"))
        sizes = numbers(get(opt, "sizes", "40,80,120,160,240,320,480,640,960,1280,1920,2560"), Int)
        out = []
        println(join(["group", "observed_lines", "delta", "size", "power"], '\t'))
        for (name, idx) in sets, delta in deltas, size in sizes
            pw = power_lines(Float64.(p.ea[idx] .- p.eb[idx]), Float64.(p.n[idx]), delta, size; sims, rng = Xoshiro(seed))
            println(join([name, length(idx), delta, size, fmt(pw)], '\t'))
            push!(out, Dict("group" => name, "observed" => length(idx), "delta" => delta, "size" => size, "power" => pw))
        end
        result["power_lines"] = out
    elseif cmd == "power-formulas"
        deltas = numbers(get(opt, "deltas", "5,10"))
        sizes = numbers(get(opt, "sizes", "20,40,60,80,100,150,200,300,400,600,800,1200"), Int)
        out = []
        println(join(["discordant", "delta", "size", "power"], '\t'))
        for pd in numbers(opt["discordant"]), delta in deltas, size in sizes
            pw = power_formulas(pd, delta, size; sims, rng = Xoshiro(seed))
            println(join([pd, delta, size, fmt(pw)], '\t'))
            push!(out, Dict("discordant" => pd, "delta" => delta, "size" => size, "power" => pw))
        end
        result["power_formulas"] = out
    else
        error("unknown command $cmd")
    end
    haskey(opt, "out") && open(io -> JSON.print(io, result, 2), opt["out"], "w")
end

if abspath(PROGRAM_FILE) == @__FILE__
    main(ARGS)
end
