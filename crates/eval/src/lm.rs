//! Build v1 character models and a case-sensitive lexicon from each training pool.
use crate::{sha256, CliResult as Result};
use inkcommons_eval::texts::{self, Prompts};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::fs;
use std::path::Path;

const MIN_HISTORY: usize = 16;
const MAX_ORDER: usize = 6;

// Only count histories with a next scalar. Reset at every prompt boundary.
fn counts(pool: &Prompts, order: usize) -> BTreeMap<&str, BTreeMap<char, usize>> {
    let mut counts = BTreeMap::<_, BTreeMap<_, usize>>::new();
    for prompt in pool.words.iter().chain(&pool.lines) {
        for ((start, _), (end, c)) in prompt
            .char_indices()
            .zip(prompt.char_indices().skip(order - 1))
        {
            *counts
                .entry(&prompt[start..end])
                .or_default()
                .entry(c)
                .or_default() += 1;
        }
    }
    counts
}

fn build(pool: &Prompts, lang: &str, out: &Path) -> Result<Value> {
    let words: BTreeSet<_> = pool
        .words
        .iter()
        .chain(&pool.lines)
        .flat_map(|s| s.split_whitespace())
        .collect();
    let lexicon = words.iter().map(|w| format!("{w}\n")).collect::<String>();
    fs::write(out.join(format!("{lang}.lex")), &lexicon)?;

    let unigrams = counts(pool, 1);
    let chars = &unigrams[""];
    let total = chars.values().sum::<usize>() as f64;
    let fallback = 1.0 / (total + 1.0);
    let mut output = format!("inkcommons-char-lm-v1\t{}\n", fallback.ln() as f32);
    let mut hashes = BTreeMap::new();

    // Interpolate on the observed alphabet, reserving one pseudo-count
    // globally for unknown scalars. v1 has no backoff weights, so emit every
    // continuation of each retained history, including unseen continuations.
    let mut previous = BTreeMap::<&str, Vec<f64>>::new();
    for order in 1..=MAX_ORDER {
        let mut current = BTreeMap::new();
        for (history, next) in counts(pool, order) {
            let n = next.values().sum::<usize>();
            if order > 1 && n < MIN_HISTORY {
                continue;
            }
            let types = next.len() as f64;
            let mut probabilities = Vec::with_capacity(chars.len());
            // Every suffix occurs at least as often as its longer history.
            let lower = history
                .chars()
                .next()
                .map(|c| &previous[&history[c.len_utf8()..]]);
            for (i, c) in chars.keys().enumerate() {
                let count = next.get(c).copied().unwrap_or(0) as f64;
                let p = match lower {
                    None => count / total,
                    Some(backoff) => (count + types * backoff[i]) / (n as f64 + types),
                };
                probabilities.push(p);
                writeln!(
                    output,
                    "{}\t{history}{c}",
                    ((1.0 - fallback) * p).ln() as f32
                )?;
            }
            current.insert(history, probabilities);
        }
        previous = current;
        if order >= 3 {
            fs::write(out.join(format!("{lang}-{order}.lm")), &output)?;
            hashes.insert(order, sha256(output.as_bytes()));
        }
    }
    Ok(json!({
        "training_words": pool.words.len(), "training_lines": pool.lines.len(),
        "alphabet_size": chars.len(), "lexicon_words": words.len(),
        "lexicon_sha256": sha256(lexicon.as_bytes()), "lm_sha256": hashes
    }))
}

// Match the isolated lowercase training task. Drop lines entirely so that
// punctuation or casing cannot hide an excluded spelling inside a prompt.
fn isolated(pool: &mut Prompts, excluded: &BTreeSet<&str>) {
    pool.lines.clear();
    pool.words
        .retain(|w| w.bytes().all(|b| b.is_ascii_lowercase()) && !excluded.contains(w.as_str()));
}

pub enum Filter<'a> {
    Isolated(&'a Path),
    Tokens(&'a Path),
}

/// Build one model per source language, or with `merge` a single model named
/// `merge` from the training pools of every source (the maths LM of ADR 0031).
pub fn run(
    register: &Path,
    out: &Path,
    nluk: Option<Filter<'_>>,
    merge: Option<&str>,
) -> Result<()> {
    if merge.is_some_and(|n| n.is_empty() || !n.chars().all(|c| c.is_ascii_lowercase())) {
        return Err("expected a lowercase ASCII merged model name".into());
    }
    let input = fs::read_to_string(register)?;
    let mut lists = texts::check_in(
        &input,
        register.parent().ok_or("missing register directory")?,
    )
    .map_err(|e| e.join("\n"))?;
    // Held-out prompt texts never reach a language model or lexicon.
    let held_out_removed = inkcommons_eval::heldout::remove_from_training(&mut lists);
    let mut filter = None;
    if let Some(Filter::Tokens(path)) = nluk {
        texts::exclude_nluk_tokens(&mut lists, &fs::read_to_string(path)?)?;
        filter = Some(json!({"exclude_nluk_tokens": path, "sha256": texts::NLUK_SHA256}));
    } else if let Some(Filter::Isolated(path)) = nluk {
        let list = fs::read_to_string(path)?;
        let hash = sha256(list.as_bytes());
        if hash != texts::NLUK_SHA256 {
            return Err("expected complete NLUK Appendix A".into());
        }
        let excluded = list.lines().collect();
        for source in &mut lists.source {
            isolated(&mut source.train, &excluded);
            if source.train.words.is_empty() {
                return Err("empty filtered training pool".into());
            }
        }
        filter = Some(json!({"words": "^[a-z]+$", "excluded": path, "sha256": hash}));
    }
    fs::create_dir_all(out.parent().ok_or("missing output directory")?)?;
    fs::create_dir(out)?;
    let mut languages = BTreeMap::new();
    if let Some(name) = merge {
        let mut pool = Prompts::default();
        for source in &lists.source {
            pool.words.extend(source.train.words.iter().cloned());
            pool.lines.extend(source.train.lines.iter().cloned());
        }
        let mut info = build(&pool, name, out)?;
        info["sources"] = json!(lists.source.iter().map(|s| &s.language).collect::<Vec<_>>());
        languages.insert(name.to_string(), info);
    } else {
        for source in lists.source {
            let info = build(&source.train, &source.language, out)?;
            languages.insert(source.language, info);
        }
    }
    let mut run = json!({
        "inkrec": env!("CARGO_PKG_VERSION"), "texts": register,
        "texts_sha256": sha256(input.as_bytes()), "split": "train",
        "format": "inkcommons-char-lm-v1", "smoothing": "interpolated Witten-Bell",
        "unknown_count": 1, "min_history_count": MIN_HISTORY, "languages": languages,
        "held_out_removed": held_out_removed
    });
    if let Some(f) = filter {
        run["filter"] = f;
    }
    fs::write(out.join("run.json"), serde_json::to_vec_pretty(&run)?)?;
    Ok(())
}

/// Check that the selected sidecar belongs to this corpus and was not replaced.
pub fn resource(
    dir: &str,
    lang: &str,
    order: Option<u8>,
    texts_sha256: &Value,
) -> Result<(String, String)> {
    let dir = Path::new(dir);
    let run: Value = serde_json::from_slice(&fs::read(dir.join("run.json"))?)?;
    if run["split"] != "train"
        || !run["texts_sha256"].is_string()
        || run["texts_sha256"] != *texts_sha256
    {
        return Err("expected training resources from the corpus text register".into());
    }
    let info = &run["languages"][lang];
    let (name, expected) = match order {
        Some(n) => (format!("{lang}-{n}.lm"), &info["lm_sha256"][n.to_string()]),
        None => (format!("{lang}.lex"), &info["lexicon_sha256"]),
    };
    let text = fs::read_to_string(dir.join(&name))?;
    let hash = sha256(text.as_bytes());
    if *expected != hash {
        return Err(format!("{name}: SHA-256 mismatch").into());
    }
    Ok((text, hash))
}

#[cfg(test)]
mod tests {
    use super::*;
    use inkcommons_recognizer::decode::{LanguageModel, Lexicon};

    #[test]
    fn isolated_pool_excludes_every_occurrence_and_nonword_prompts() {
        let mut pool = Prompts {
            words: ["allowed", "deny", "Deny", "deny!", "été", "deny"]
                .map(String::from)
                .to_vec(),
            lines: vec!["a deny".into()],
        };
        isolated(&mut pool, &BTreeSet::from(["deny"]));
        assert_eq!(pool.words, ["allowed"]);
        assert!(pool.lines.is_empty());
    }

    #[test]
    fn counts_unicode_scalars_and_literal_spaces_within_each_prompt() {
        let pool = Prompts {
            words: vec!["été".into()],
            lines: vec!["à toi".into()],
        };
        let pairs = counts(&pool, 2);
        assert_eq!(pairs["é"], BTreeMap::from([('t', 1)]));
        assert_eq!(pairs["à"][&' '], 1);
        assert_eq!(pairs[" "][&'t'], 1);
        assert_eq!(counts(&pool, 3)["ét"][&'é'], 1);
        assert!(counts(&pool, 6).is_empty());
    }

    #[test]
    fn training_only_deterministic_resources_with_interpolated_unseen_events() {
        let root = Path::new("../../data/generated").join(format!("lm-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let register = root.join("texts.toml");
        let recipe = include_str!("../../../data/synth/recipe.toml");
        let mut lists = texts::check(recipe).unwrap();
        // 16 transitions é -> a, plus one space and one b. History é
        // survives pruning, with both seen and unseen continuations.
        lists.source[0].train = Prompts {
            words: vec!["éa".repeat(16)],
            lines: vec!["a b".into()],
        };
        let input = toml::to_string(&lists).unwrap();
        fs::write(&register, &input).unwrap();
        let dir = root.join("first");
        assert!(run(&register, &dir, Some(Filter::Isolated(&register)), None).is_err());
        assert!(run(&register, &dir, Some(Filter::Tokens(&register)), None).is_err());
        run(&register, &dir, None, None).unwrap();
        assert!(run(&register, &dir, None, None).is_err());
        let texts = json!(sha256(input.as_bytes()));
        let read = |order| resource(dir.to_str().unwrap(), "fr", order, &texts);
        let (words, _) = read(None).unwrap();
        Lexicon::new(words.lines()).unwrap();
        assert_eq!(words, format!("a\nb\n{}\n", "éa".repeat(16)));

        let (model, _) = read(Some(3)).unwrap();
        let mut rows = model.lines();
        let fallback = rows
            .next()
            .unwrap()
            .split_once('\t')
            .unwrap()
            .1
            .parse::<f64>()
            .unwrap()
            .exp();
        let probs: BTreeMap<_, _> = rows
            .map(|row| {
                let (logp, gram) = row.split_once('\t').unwrap();
                (gram, logp.parse::<f64>().unwrap().exp())
            })
            .collect();
        assert!((fallback - 1.0 / 36.0).abs() < 1e-7);
        assert!((probs["é "] - probs[" "] / 17.0).abs() < 1e-7);
        let mass = probs["éa"] + probs["éé"] + probs["é "] + probs["éb"] + fallback;
        assert!((mass - 1.0).abs() < 1e-6);
        assert!(!probs.contains_key("éaé"));

        // Changing both held-out pools must leave every resource byte-identical.
        for source in &mut lists.source {
            source.valid.words[0].push('Ω');
            source.test.lines[0].push('β');
        }
        let other = root.join("second");
        fs::write(&register, toml::to_string(&lists).unwrap()).unwrap();
        run(&register, &other, None, None).unwrap();
        for lang in ["fr", "en"] {
            for order in 3..=6 {
                let name = format!("{lang}-{order}.lm");
                let bytes = fs::read(dir.join(&name)).unwrap();
                LanguageModel::from_bytes(&bytes).unwrap();
                assert!(bytes == fs::read(other.join(name)).unwrap());
            }
            let name = format!("{lang}.lex");
            assert!(fs::read(dir.join(&name)).unwrap() == fs::read(other.join(name)).unwrap());
        }
        assert!(resource(other.to_str().unwrap(), "en", None, &texts).is_err());
        fs::write(dir.join("fr-3.lm"), "changed").unwrap();
        assert!(read(Some(3)).is_err());

        // One merged model from every source: the maths LM of ADR 0031.
        let merged = root.join("merged");
        assert!(run(&register, &merged, None, Some("Math")).is_err());
        assert!(!merged.exists());
        run(&register, &merged, None, Some("math")).unwrap();
        for order in 3..=6 {
            let bytes = fs::read(merged.join(format!("math-{order}.lm"))).unwrap();
            LanguageModel::from_bytes(&bytes).unwrap();
        }
        assert!(!merged.join("fr-3.lm").exists());
        let info: Value =
            serde_json::from_slice(&fs::read(merged.join("run.json")).unwrap()).unwrap();
        assert_eq!(info["languages"]["math"]["sources"], json!(["fr", "en"]));
        fs::remove_dir_all(root).unwrap();
    }
}
