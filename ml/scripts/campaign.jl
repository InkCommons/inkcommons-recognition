# Local, synthetic-only experiments. The ordinary train.jl entry point also
# evaluates test ink, so call its lower-level training functions directly.
include("train.jl")
using Random: RandomDevice
using TOML

const PREVIEW = "c864e49dde807e672387cb8f9a6e5f5ab3cf75cf"
const PREVIEW_FILES = (
    "model.safetensors" => "5c3a2c1097428c2fbae88b7da9ba7a6939bca05f2740de89235ceb3bdb46e354",
    "model.alphabet.txt" => "ed1260366d9dd503af7c00ec5aea8cbc778be2aff827bd29d033bdeefc9ccc76",
)
const BASE_DIR = joinpath(ROOT, "models", "m2.10-preview")
const SYNTH = joinpath(dirname(INKREC), Sys.iswindows() ? "inksynth.exe" : "inksynth")

function checked_file(file, expected)
    isfile(file) || error("Missing $file. Run just train-setup first.")
    digest(file) == expected || error("Unexpected SHA-256 for $file")
    return file
end

function prepare()
    mkpath(BASE_DIR)
    url = "https://huggingface.co/InkCommons/inkcommons-recognition-preview/resolve/$PREVIEW"
    for (name, sha) in PREVIEW_FILES
        file = joinpath(BASE_DIR, name)
        if !ispath(file)
            mktempdir(BASE_DIR) do tmp
                path = joinpath(tmp, name)
                run(`curl -fsSL --proto =https --proto-redir =https --max-time 120 -o $path $url/$name`)
                mv(checked_file(path, sha), file)
            end
        end
        checked_file(file, sha)
    end
    println("Public starting model verified. Run just train.")
end

function plan(seed, runs, profile)
    n = tryparse(Int, runs)
    !isnothing(n) && 1 <= n <= 32 || throw(ArgumentError("runs must be 1 to 32"))
    profile in ("smoke", "standard") || throw(ArgumentError("profile must be smoke or standard"))
    # Stay exactly representable in JSON and leave room for every subsequent seed.
    limit = Int64(typemax(UInt32)) - n + 1
    first_seed = seed == "random" ? rand(RandomDevice(), 0:limit) : tryparse(Int64, seed)
    !isnothing(first_seed) && 0 <= first_seed <= limit ||
        throw(ArgumentError("use random or supply unsigned 32-bit seeds without wraparound"))
    seeds = collect(first_seed:(first_seed + n - 1))
    return (; seeds, profile, samples = profile == "smoke" ? 40 : 2000,
            epochs = profile == "smoke" ? 1 : 2, batch_size = 32, learning_rate = 0.00005f0,
            clip_norm = 5f0, decoder = "greedy", preview = PREVIEW)
end

function reserve(root, p)
    mkpath(root)
    dir = mktempdir(root; prefix = "seed-$(first(p.seeds))-", cleanup = false)
    write(joinpath(dir, "plan.json"), JSON.json(p))
    return dir
end

function one_run(dir, p, seed, base, chars, commit)
    run_dir = mkdir(joinpath(dir, string(seed)))
    corpus = joinpath(run_dir, "corpus")
    recipe = joinpath(ROOT, "data", "synth", "m29", "robust.toml")
    texts = joinpath(ROOT, "data", "texts.toml")
    run(`$SYNTH --config $recipe --texts $texts --out $corpus --seed $seed --limit $(p.samples)`)
    file = joinpath(corpus, "manifest.json")
    manifest = JSON.parsefile(file)
    manifest["samples"] == p.samples && manifest["config"]["seed"] == seed &&
        manifest["config_sha256"] == digest(recipe) && manifest["texts_sha256"] == digest(texts) &&
        haskey(manifest, "held_out_removed") ||
        error("Unexpected synthetic corpus")
    groups, hashes = indexes(corpus, manifest; include_test = false)

    meta = open(base) do io
        JSON.parse(read(io, Int(ltoh(read(io, UInt64)))))["__metadata__"]
    end
    config = FeatureConfig(step = parse(Float32, meta["step"]),
                           baseline = parse(Float32, meta["baseline"]),
                           slant = parse(Float32, meta["slant"]))
    model = CtcModel(length(chars) + 1; layers = parse(Int, meta["layers"]),
                     hidden = parse(Int, meta["hidden"]), seed = UInt64(seed))
    restore!(model, base)
    classes = Dict(c => i for (i,c) in enumerate(chars))
    valid = load_samples(groups["valid"], config, classes)
    training = load_samples(groups["train"], config, classes)
    held = Set(s.truth for s in valid)
    # Never train on the text of a held-out test or dev prompt.
    sealed = held_out_texts()
    filter!(s -> !(s.truth in held) && !(held_out_key(s.truth) in sealed), training)
    isempty(training) && error("No training examples after validation exclusions")
    out = joinpath(run_dir, "candidate")
    settings = (; out, seed, p.batch_size, p.epochs, p.learning_rate, p.clip_norm,
                p.decoder, patience = p.epochs, fixed_epochs = true, training_commit = commit,
                julia = string(VERSION), flux = string(pkgversion(Flux)), optimizer = "Adam",
                training = length(training), validation = length(valid),
                base_sha256 = digest(base), manifest_sha256 = digest(file), index_sha256 = hashes)
    before = joinpath(run_dir, "baseline.tsv")
    predictions(model, valid, chars, before)
    fit_samples!(model, settings, training, valid, chars, config, "inkcommons/local-experiment")
    refs = joinpath(out, "refs.tsv")
    function score(name, path)
        report = joinpath(run_dir, "$name-score.tsv")
        run(pipeline(`$INKREC score $refs $path`; stdout = report))
        return validation_cer(INKREC, refs, path)
    end
    baseline = score("baseline", before)
    candidate = score("candidate", joinpath(out, "valid.tsv"))
    gain = 100 * (baseline - candidate)
    println("Seed $seed | strict validation CER $(round(100baseline; digits=3))% → ",
            "$(round(100candidate; digits=3))% | gain $(round(gain; digits=3)) pp")
    result = (; seed, baseline, candidate, gain_pp = gain, weights = digest(joinpath(out, "model.safetensors")))
    write(joinpath(run_dir, "result.json"), JSON.json(result))
    return result
end

function campaign(p)
    Threads.nthreads() == 1 || error("Use just train with one Julia thread")
    BLAS.set_num_threads(1)
    registry = TOML.parsefile(joinpath(ROOT, "data", "datasets.toml"))
    entry = only(filter(e -> e["id"] == "inkcommons-synthetic", registry["dataset"]))
    entry["status"] == "approved" && all(entry["uses"][k] == "allowed" for k in ("training","evaluation")) ||
        error("Synthetic data approval required")
    base, alphabet = [checked_file(joinpath(BASE_DIR, name), sha) for (name, sha) in PREVIEW_FILES]
    chars = only.(readlines(alphabet)[1:end-1])
    all(isfile, (SYNTH, INKREC, InkCommonsML.preprocess_library())) || error("Run just train-setup")
    commit = readchomp(`git -C $ROOT rev-parse HEAD`)
    dir = reserve(joinpath(ROOT, "models", "campaigns"), p)
    println("Output: $dir\nReplay: just train $(first(p.seeds)) $(length(p.seeds)) $(p.profile)")
    flush(stdout)
    inputs = [SYNTH, INKREC, InkCommonsML.preprocess_library(), base, alphabet,
              @__FILE__, joinpath(ROOT, "Cargo.lock"), joinpath(ROOT, "ml", "Manifest.toml")]
    files = Dict(basename(f) => digest(f) for f in inputs)
    write(joinpath(dir, "inputs.json"), JSON.json((; commit, files)))
    rows = [one_run(dir, p, s, base, chars, commit) for s in p.seeds]
    gain = sum(r.gain_pp for r in rows) / length(rows)
    write(joinpath(dir, "complete.tmp"), JSON.json((; rows, mean_gain_pp = gain)))
    mv(joinpath(dir, "complete.tmp"), joinpath(dir, "complete.json"))
    println("Mean gain $(round(gain; digits=3)) pp. Synthetic validation only. No release.")
end

if abspath(PROGRAM_FILE) == @__FILE__
    if ARGS == ["setup"]
        prepare()
    elseif length(ARGS) == 4 && first(ARGS) == "train"
        campaign(plan(ARGS[2:end]...))
    else
        error("Use just train [random|seed] [runs] [standard|smoke]")
    end
end
