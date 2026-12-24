# M2.11 phase 2 (eval/thresholds/m2.11-plucoll.toml, arm W128): widen a
# bilstm-ctc-v1 checkpoint without changing what it reads.
#
#   julia --project=ml ml/scripts/m2_11_widen.jl BASE_DIR NEW_DIR [HIDDEN] [SEED]
#
# BASE_DIR holds model.safetensors and model.alphabet.txt (for example a
# phase 1 winner, or the M2.9 preview). NEW_DIR receives the widened
# model.safetensors, the unchanged alphabet and widen.json: input and output
# hashes, sizes, the largest log probability difference on seeded random
# lines (must be <= 1e-5) and the 4 MiB weight budget of the rule. Default
# HIDDEN 128 and SEED 211. Runs in seconds on one thread; it trains nothing.
include("train.jl")

const WIDEN_BUDGET = 4 * 2^20

function widen_checkpoint(base, out; hidden = 128, seed = 211)
    BLAS.set_num_threads(1)
    weights = joinpath(base, "model.safetensors")
    labels = joinpath(base, "model.alphabet.txt")
    alphabet = readlines(labels)
    header = open(io -> JSON.parse(read(io, Int(ltoh(read(io, UInt64))))), weights)
    info = header["__metadata__"]
    info["architecture"] == "bilstm-ctc-v1" || error("unsupported architecture")
    layers, old = parse(Int, info["layers"]), parse(Int, info["hidden"])
    config = FeatureConfig(step = parse(Float32, info["step"]),
                           baseline = parse(Float32, info["baseline"]),
                           slant = parse(Float32, info["slant"]))
    model = CtcModel(length(alphabet); layers, hidden = old)
    restore!(model, weights)
    wide = widen_model(model, hidden; seed)
    rng = Xoshiro(seed)
    gap = maximum(1:16) do k
        x = randn(rng, Float32, 3, 10k)
        maximum(abs.(wide(x) .- model(x)))
    end
    gap <= 1f-5 || error("widening changed the log probabilities by $gap")
    mkpath(dirname(abspath(out)))
    mkdir(out)
    params = reduce(vcat, vec.(Flux.trainables(wide)))
    version = bytes2hex(SHA.sha256(reinterpret(UInt8, params)))[1:12] * "-w$hidden"
    metadata = (; id = "inkcommons/m211-widened", version,
                languages = split(get(info, "languages", "fr,en"), ','),
                training_commit = readchomp(`git -C $ROOT rev-parse HEAD`))
    haskey(info, "mark_order") && (metadata = merge(metadata, (mark_order = Symbol(info["mark_order"]),)))
    path = joinpath(out, "model.safetensors")
    save_model(path, wide, alphabet; metadata, config)
    read(joinpath(out, "model.alphabet.txt")) == read(labels) || error("alphabet changed")
    bytes = filesize(path)
    bytes <= WIDEN_BUDGET || error("$bytes bytes exceed the $WIDEN_BUDGET-byte weight budget")
    record = (; base_sha256 = digest(weights), alphabet_sha256 = digest(labels),
              out_sha256 = digest(path), layers, hidden_from = old, hidden_to = hidden, seed,
              parameters_from = sum(length, Flux.trainables(model)),
              parameters_to = length(params), bytes, budget_bytes = WIDEN_BUDGET,
              max_log_prob_difference = gap, script_sha256 = digest(@__FILE__),
              julia = string(VERSION), flux = string(pkgversion(Flux)))
    write(joinpath(out, "widen.json"), JSON.json(record))
    return record
end

if abspath(PROGRAM_FILE) == @__FILE__
    length(ARGS) in 2:4 || error("usage: m2_11_widen.jl BASE_DIR NEW_DIR [HIDDEN] [SEED]")
    hidden = length(ARGS) >= 3 ? parse(Int, ARGS[3]) : 128
    seed = length(ARGS) >= 4 ? parse(Int, ARGS[4]) : 211
    println(JSON.json(widen_checkpoint(ARGS[1], ARGS[2]; hidden, seed)))
end
