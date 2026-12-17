# M2.4d continuations from audited, local M2.4c base checkpoints.
include("full_model.jl")
include("retention_grid.jl")

function replay_subset(shuffled, groups, recipe)
    # The lower-rate control takes exactly the same draw as M2.4c.
    recipe.unit == "any" && return shuffled[1:recipe.total]
    function take(lang, n)
        pool = filter(s -> groups[s.id] == (lang, recipe.unit), shuffled)
        return pool[1:n]
    end
    return [take("fr", recipe.fr); take("en", recipe.en)]
end

function check_lm(lm, excluded, texts_sha)
    run = JSON.parsefile(joinpath(lm, "run.json"))
    run["filter"]["sha256"] == NLUK_SHA && run["texts_sha256"] == texts_sha &&
        run["split"] == "train" || error("unexpected LM source")
    for lang in LANGUAGES
        info = run["languages"][lang]
        lex = joinpath(lm, "$lang.lex")
        digest(lex) == info["lexicon_sha256"] &&
            digest(joinpath(lm, "$lang-4.lm")) == info["lm_sha256"]["4"] ||
            error("changed $lang LM or lexicon")
        audit_text(eachline(lex), excluded)
    end
    return digest(joinpath(lm, "run.json"))
end

function retention(synth, real, list, texts, prior, out, seed, names)
    (; common, model, fit, train, valid, ordered, dev, data, chars, excluded) =
        full_setup(synth, real, list, texts, joinpath(out, string(seed)), seed)
    dir = joinpath(prior, string(seed), "base")
    base = JSON.parsefile(joinpath(dir, "run.json"))
    settings = base["settings"]
    weights = joinpath(dir, "model.safetensors")
    sha = digest(weights)
    base["best"]["sha256"] == sha && base["best"]["epoch"] == settings["epochs"] == 12 &&
        settings["seed"] == seed && settings["synth_sha256"] == common.synth_sha256 &&
        settings["synth_indexes"] == common.synth_indexes && settings["audit"] == common.audit &&
        settings["excluded_sha256"] == NLUK_SHA && settings["texts_sha256"] == common.texts_sha256 &&
        settings["train_ids"] == getfield.(train, :id) && settings["valid_ids"] == getfield.(valid, :id) &&
        readlines(joinpath(dir, "model.alphabet.txt")) == [string.(chars); "<blank>"] ||
        error("unexpected M2.4c base for seed $seed")
    lm = check_lm(joinpath(prior, "lm"), excluded, common.texts_sha256)
    restore!(model, weights)
    groups = Dict(row["id"] => (lang, row["unit"]) for lang in LANGUAGES
                  for line in eachline(joinpath(synth, "train", lang, "index.jsonl"))
                  for row in (JSON.parse(line),))
    shuffled = shuffle!(Xoshiro(seed), copy(train))
    for name in names
        recipe = Dict(RETENTION_GRID)[name]
        replay = replay_subset(shuffled, groups, recipe)
        real_count = 3465 - length(replay)
        training = [ordered[1:real_count]; replay]
        fine = (; data..., epochs=6, learning_rate=recipe.rate, base_sha256=sha, weights,
                lm_manifest_sha256=lm, real_count, recipe=name, frames=sum(frames, training),
                retention_sha256=digest(@__FILE__), grid_sha256=digest(joinpath(@__DIR__, "retention_grid.jl")))
        fit(model, name, training, dev, fine)
    end
end

if abspath(PROGRAM_FILE) == @__FILE__
    length(ARGS) >= 8 || error("retention.jl TABLET PLUCOLL NLUK.txt TEXTS.toml M24C OUT SEED ARM...")
    retention(ARGS[1:6]..., parse(Int, ARGS[7]), ARGS[8:end])
end
