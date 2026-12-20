//! Build a register of words with capitals, accented capitals, œ/æ and ç
//! (issue #126) from the split word pools of the main prompt register.
//!
//! ```text
//! inksynth build-special --texts data/texts.toml --exclude-nluk-tokens FILE
//!     --out data/texts-special.toml [--seed 2606]
//! ```
//!
//! Every prompt is a respelling of a word from the **same split** of the main
//! register, so the special train, validation and test pools inherit its
//! held-out prompts. Train prompts then drop every word whose close form
//! matches a token of any validation or test prompt in either language, or
//! one of the 210 PluColl NLUK spellings. Validation drops close forms of
//! test tokens and PluColl spellings. A close form folds case, accents and
//! ligatures (lenient scoring) and also drops a final `s`, `x`, `e` or `es`.
//! No other text enters: the sources stay the MIT prompts and the public
//! domain books recorded in `data/texts.toml`.
use crate::{sha256, Result};
use fastrand::Rng;
use inkcommons_eval::{
    metrics::Variant,
    texts::{self, List, Source, Texts},
};
use std::collections::HashSet;
use std::fs;
use std::io::Write;
use std::path::PathBuf;

const USAGE: &str = "inksynth build-special --texts data/texts.toml --exclude-nluk-tokens FILE --out data/texts-special.toml [--seed 2606]";

/// Capitals the recogniser alphabet can emit (see ml/scripts/corpus.jl).
const CAPITALS: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZÀÂÆÇÉÈÊËÎÏÔŒÙÛÜŸ";

/// Train-pool quotas per language. Validation and test pools take an
/// eighth, the ratio of the main word pools (16,000 / 2,000 / 2,000).
const TITLE: usize = 1600;
const UPPER: usize = 1000;

pub fn build(mut args: impl Iterator<Item = String>) -> Result<()> {
    let (mut texts, mut nluk, mut out, mut seed) = (None, None, None, 2606u64);
    while let Some(flag) = args.next() {
        let value = args.next().ok_or(USAGE)?;
        match flag.as_str() {
            "--texts" => texts = Some(PathBuf::from(value)),
            "--exclude-nluk-tokens" => nluk = Some(PathBuf::from(value)),
            "--out" => out = Some(PathBuf::from(value)),
            "--seed" => seed = value.parse()?,
            _ => return Err(USAGE.into()),
        }
    }
    let (texts, nluk, out) = (texts.ok_or(USAGE)?, nluk.ok_or(USAGE)?, out.ok_or(USAGE)?);
    let input = fs::read_to_string(&texts)?;
    let lists = texts::check_in(&input, texts.parent().ok_or(USAGE)?).map_err(|e| e.join("\n"))?;
    let list = fs::read_to_string(&nluk)?;
    if sha256(&list) != texts::NLUK_SHA256 {
        return Err("expected complete NLUK Appendix A".into());
    }
    let spellings: Vec<&str> = list.lines().collect();
    let special = special(&lists, &spellings, seed)?;
    let parent = out.parent().ok_or(USAGE)?;
    if out.try_exists()? {
        return Err(format!("{} already exists", out.display()).into());
    }
    let mut sources = Vec::new();
    let mut files = Vec::new();
    for (source, pools) in lists.source.iter().zip(special) {
        let language = &source.language;
        let [words, lines] = pools;
        let (words, w) = List::encode(format!("texts/special-{language}-words.txt"), words);
        let (lines, l) = List::encode(format!("texts/special-{language}-lines.txt"), lines);
        files.push((words.path.clone(), w));
        files.push((lines.path.clone(), l));
        sources.push(Source {
            id: format!("inkcommons-special-{language}"),
            language: language.clone(),
            url: "https://github.com/InkCommons/inkcommons-recognition/blob/main/crates/synth/src/special.rs".into(),
            licence: "MIT".into(),
            licence_url: "https://github.com/InkCommons/inkcommons-recognition/blob/main/LICENSE".into(),
            checked: source.checked.clone(),
            training: true,
            redistribute_derived: true,
            files: Some(texts::Files { words, lines }),
            train: Default::default(),
            valid: Default::default(),
            test: Default::default(),
        });
    }
    let register = Texts {
        source: sources,
        book: lists.book,
        formulas: Vec::new(),
    };
    let output = format!(
        "# Built by inksynth {} build-special from {} (sha256 {}), seed {seed}.\n\
         # Respelled words with capitals, accented capitals, œ/æ and ç. Each split\n\
         # draws only on the same split of that register, and train and validation\n\
         # exclude close forms of held-out and PluColl NLUK words. See\n\
         # crates/synth/src/special.rs. Original prompts and compilation under MIT.\n\
         # See the book entries for source rights.\n\n{}",
        env!("CARGO_PKG_VERSION"),
        texts
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("texts.toml"),
        sha256(&input),
        toml::to_string_pretty(&register)?
    );
    fs::create_dir_all(parent.join("texts"))?;
    for (path, content) in &files {
        fs::File::create_new(parent.join(path))?.write_all(content.as_bytes())?;
    }
    texts::check_in(&output, parent).map_err(|e| e.join("\n"))?;
    fs::File::create_new(&out)?.write_all(output.as_bytes())?;
    println!("{} bytes in {}", output.len(), out.display());
    Ok(())
}

/// Lenient key and its simple inflection variants.
fn close_forms(word: &str) -> Vec<String> {
    let key = Variant::Lenient.normalize(word).replace([' ', '-'], "");
    let mut forms = vec![key.clone()];
    for suffix in ["es", "s", "x", "e"] {
        if let Some(stem) = key.strip_suffix(suffix) {
            if stem.chars().count() >= 3 {
                forms.push(stem.to_owned());
            }
        }
    }
    forms
}

/// Whole words (letters joined by hyphens or apostrophes) and their letter runs.
fn tokens(prompt: &str) -> impl Iterator<Item = &str> {
    let whole = prompt.split(|c: char| !c.is_alphabetic() && !matches!(c, '-' | '\'' | '’'));
    let parts = prompt.split(|c: char| !c.is_alphabetic());
    whole
        .chain(parts)
        .filter(|t| t.chars().any(char::is_alphabetic))
}

/// Whether a candidate word or one of its letter runs of three or more
/// letters has a close form in `forbidden`.
fn excluded(word: &str, forbidden: &HashSet<String>) -> bool {
    tokens(word)
        .filter(|t| t.len() == word.len() || t.chars().count() >= 3)
        .flat_map(close_forms)
        .any(|f| forbidden.contains(&f))
}

fn forbidden(lists: &Texts, splits: &[usize], spellings: &[&str]) -> HashSet<String> {
    let mut out: HashSet<String> = spellings.iter().flat_map(|s| close_forms(s)).collect();
    for source in &lists.source {
        for &split in splits {
            let (_, pool) = source.splits()[split];
            for prompt in pool.words.iter().chain(&pool.lines) {
                out.extend(tokens(prompt).flat_map(close_forms));
            }
        }
    }
    out
}

fn capital(c: char) -> Option<char> {
    let mut upper = c.to_uppercase();
    let u = upper.next()?;
    (upper.next().is_none() && CAPITALS.contains(u)).then_some(u)
}

fn title(word: &str) -> Option<String> {
    let mut chars = word.chars();
    let first = capital(chars.next()?)?;
    Some(std::iter::once(first).chain(chars).collect())
}

fn upper(word: &str) -> Option<String> {
    word.chars()
        .map(|c| {
            if c.is_alphabetic() {
                capital(c)
            } else {
                Some(c)
            }
        })
        .collect()
}

fn accented_capital(c: char) -> bool {
    capital(c).is_some_and(|u| !u.is_ascii())
}

/// Words and lines for each source, in train, validation and test order.
pub fn special(lists: &Texts, spellings: &[&str], seed: u64) -> Result<Vec<[[Vec<String>; 3]; 2]>> {
    let mut rng = Rng::with_seed(seed);
    let exclude = [
        forbidden(lists, &[1, 2], spellings),
        forbidden(lists, &[2], spellings),
        HashSet::new(),
    ];
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for source in &lists.source {
        let mut words: [Vec<String>; 3] = Default::default();
        let mut lines: [Vec<String>; 3] = Default::default();
        for (split, (_, pool)) in source.splits().into_iter().enumerate() {
            let scale = if split == 0 { 1 } else { 8 };
            let mut candidates: Vec<&String> = pool
                .words
                .iter()
                .filter(|w| w.chars().count() >= 2)
                .filter(|w| !excluded(w, &exclude[split]))
                .collect();
            rng.shuffle(&mut candidates);
            let mut picked = Vec::new();
            let mut push = |text: Option<String>, picked: &mut Vec<String>| {
                if let Some(text) = text {
                    if seen.insert(text.clone()) {
                        picked.push(text);
                    }
                }
            };
            // Every word with an accented capital initial, œ, æ or ç.
            for w in &candidates {
                let initial = w.chars().next().is_some_and(accented_capital);
                let ligature = w.contains(['œ', 'æ', 'ç']);
                if initial || ligature {
                    push(title(w), &mut picked);
                }
                if ligature {
                    push(upper(w), &mut picked);
                }
            }
            // Capitalised words and short words in capitals, accents first.
            let mut by_accent = candidates.clone();
            by_accent.sort_by_key(|w| !w.chars().any(accented_capital));
            let short = by_accent
                .iter()
                .filter(|w| (2..=9).contains(&w.chars().count()));
            let mut n = 0;
            for w in short {
                if n == UPPER / scale {
                    break;
                }
                let before = picked.len();
                push(upper(w), &mut picked);
                n += picked.len() - before;
            }
            let mut n = 0;
            for w in &candidates {
                if n == TITLE / scale {
                    break;
                }
                let before = picked.len();
                push(title(w), &mut picked);
                n += picked.len() - before;
            }
            if picked.is_empty() {
                return Err(
                    format!("{}: no special prompts in split {split}", source.language).into(),
                );
            }
            rng.shuffle(&mut picked);
            // Short title-like lines of three special words each.
            for chunk in picked
                .chunks(3)
                .filter(|c| c.len() > 1)
                .take((picked.len() / 6).max(1))
            {
                let line = chunk.join(" ");
                if seen.insert(line.clone()) {
                    lines[split].push(line);
                }
            }
            words[split] = picked;
        }
        out.push([words, lines]);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::RECIPE;

    #[test]
    fn respells_words_and_excludes_close_forms_of_held_out_tokens() {
        assert_eq!(title("été").as_deref(), Some("Été"));
        assert_eq!(upper("garçon").as_deref(), Some("GARÇON"));
        assert_eq!(upper("cœur").as_deref(), Some("CŒUR"));
        assert_eq!(upper("ännchen"), None);
        assert_eq!(close_forms("Écoles"), ["ecoles", "ecol", "ecole"]);
        let lists = texts::check(RECIPE).unwrap();
        let pools = special(&lists, &["rivière"], 1).unwrap();
        let held_out = forbidden(&lists, &[1, 2], &["rivière"]);
        assert!(held_out.contains("riviere"));
        for [words, lines] in &pools {
            assert!(!words[2].is_empty() && !lines[0].is_empty());
            for w in &words[0] {
                assert!(
                    w.chars().any(|c| c.is_uppercase() || "œæç".contains(c)),
                    "{w}"
                );
                assert!(!excluded(w, &held_out), "{w}");
            }
        }
    }
}
