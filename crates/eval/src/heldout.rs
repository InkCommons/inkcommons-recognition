//! Texts of held-out test and dev prompts, the one list that training pools
//! and training routes leave out.
//!
//! Sources: the maths lists 1 to 5 (`inkcommons-math-prompts`, test and dev
//! prompts, canonical and written LaTeX), the held-out line list
//! (`line-heldout-v1`) and the multi-line list (`multiline-v1`). The Evaluate
//! page's maths list (`eval-extra`) and the contributor path are not held
//! out. Texts compare after [`key`]: NFC, runs of whitespace collapsed to one
//! space, trimmed. Maths prompts compare by canonical LaTeX and as written.
use crate::texts::Texts;
use crate::{line_prompts, math_prompts, multiline_prompts};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;
use unicode_normalization::UnicodeNormalization;

/// Comparison key of a text: NFC, whitespace runs collapsed, trimmed.
pub fn key(text: &str) -> String {
    let nfc: String = text.nfc().collect();
    nfc.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Every held-out text, by [`key`], with where it is held out (list, half
/// and prompt id, never the text itself).
pub fn texts() -> &'static BTreeMap<String, String> {
    static HELD: OnceLock<BTreeMap<String, String>> = OnceLock::new();
    HELD.get_or_init(|| {
        let mut out = BTreeMap::new();
        for version in 1..=9 {
            let Some(list) = math_prompts::list_version(version) else {
                continue;
            };
            for p in &list.prompts {
                let half = if p.split == "test" { "test" } else { "dev" };
                let place = format!("maths list {version}, {half} prompt {}", p.id);
                out.entry(key(&p.canonical)).or_insert(place.clone());
                out.entry(key(&p.latex)).or_insert(place);
            }
        }
        for p in line_prompts::repository().prompts {
            out.entry(key(&p.text))
                .or_insert(format!("held-out line list, {} prompt {}", p.split, p.id));
        }
        for p in multiline_prompts::repository().prompts {
            out.entry(key(&p.truth()))
                .or_insert(format!("multi-line list, {} prompt {}", p.split, p.id));
        }
        out.remove("");
        out
    })
}

/// Name of the formula filter, recorded in synthetic maths manifests: every
/// grammar leaves out the formulas of [`math_formulas`].
pub const FORMULA_FILTER: &str = "inkcommons-held-out-formulas-1";

/// Canonical LaTeX token sequences (space-separated tokens, as
/// `inkcommons_math::latex::canonical` writes them) that no synthetic maths
/// line may be: every prompt of every maths list of
/// [`math_prompts::LISTS`] (dev and test halves of lists 1 to 5, and the
/// Evaluate page's list), and every held-out line and multi-line text that
/// reads as LaTeX. Compared after [`key`].
pub fn math_formulas() -> &'static BTreeSet<String> {
    static HELD: OnceLock<BTreeSet<String>> = OnceLock::new();
    HELD.get_or_init(|| {
        let mut out = BTreeSet::new();
        for (list, version) in math_prompts::LISTS {
            let prompts = math_prompts::list_in(list, version).expect("known list");
            for p in prompts.prompts {
                out.insert(key(&p.canonical));
                if let Some(c) = canonical(&p.latex) {
                    out.insert(c);
                }
            }
        }
        let lines = line_prompts::repository()
            .prompts
            .into_iter()
            .map(|p| p.text);
        let multi = multiline_prompts::repository()
            .prompts
            .into_iter()
            .map(|p| p.truth());
        for text in lines.chain(multi) {
            for line in text.lines() {
                if let Some(c) = canonical(line) {
                    out.insert(c);
                }
            }
        }
        out.remove("");
        out
    })
}

/// The canonical LaTeX token sequence of `latex`, if it parses (vocabulary v2).
pub fn canonical(latex: &str) -> Option<String> {
    let row = inkcommons_math::latex::parse_version(latex, inkcommons_math::Version::V2).ok()?;
    Some(key(&inkcommons_math::latex::canonical(&row)))
}

/// Whether a synthetic maths line is a held-out or real-list formula: its
/// canonical token sequence is in [`math_formulas`].
pub fn is_math_formula(latex: &str) -> bool {
    let k = canonical(latex).unwrap_or_else(|| key(latex));
    math_formulas().contains(&k)
}

/// `inkrec held-out-check`: `--math CORPUS` checks every line of every split
/// index of a synthetic maths corpus against [`math_formulas`]; `--lm DIR`
/// checks that a `build-lm` directory records `held_out_removed` and that no
/// lexicon entry is a held-out text. Returns the number of lines and entries
/// checked; the error names the place, never the text.
pub fn check(args: &[&str]) -> Result<usize, String> {
    use std::path::Path;
    let mut n = 0;
    let mut found = Vec::new();
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        let dir = Path::new(it.next().ok_or("expected a path after each flag")?);
        match *flag {
            "--math" => {
                let mut splits = 0;
                for split in ["train", "valid", "test"] {
                    let path = dir.join(split).join("index.jsonl");
                    let Ok(index) = std::fs::read_to_string(&path) else {
                        continue;
                    };
                    splits += 1;
                    for (i, row) in index.lines().enumerate() {
                        let row: serde_json::Value = serde_json::from_str(row)
                            .map_err(|e| format!("{}: {e}", path.display()))?;
                        for line in row["latex"].as_array().into_iter().flatten() {
                            let line = line.as_str().ok_or(format!("{}: latex", path.display()))?;
                            n += 1;
                            if is_math_formula(line) {
                                found.push(format!("{} row {}", path.display(), i + 1));
                            }
                        }
                    }
                }
                if splits == 0 {
                    return Err(format!("{}: no split index", dir.display()));
                }
            }
            "--lm" => {
                let path = dir.join("run.json");
                let run: serde_json::Value = serde_json::from_slice(
                    &std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?,
                )
                .map_err(|e| format!("{}: {e}", path.display()))?;
                if !run["held_out_removed"].is_u64() {
                    found.push(format!(
                        "{}: built without the held-out filter",
                        path.display()
                    ));
                }
                for entry in std::fs::read_dir(dir).map_err(|e| e.to_string())? {
                    let path = entry.map_err(|e| e.to_string())?.path();
                    if path.extension().is_some_and(|e| e == "lex") {
                        let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
                        for (i, word) in text.lines().enumerate() {
                            n += 1;
                            let word = word.split('\t').next().unwrap_or_default();
                            if place(word).is_some() {
                                found.push(format!("{} line {}", path.display(), i + 1));
                            }
                        }
                    }
                }
            }
            other => return Err(format!("unknown flag {other}")),
        }
    }
    if found.is_empty() {
        Ok(n)
    } else {
        Err(format!(
            "held-out texts in training resources: {}",
            found.join(", ")
        ))
    }
}

/// Where `text` is held out, if it is the text of a held-out prompt.
pub fn place(text: &str) -> Option<&'static str> {
    texts().get(&key(text)).map(String::as_str)
}

/// Remove held-out texts from the training split of every source, at draw
/// time: the registered lists, their hashes and the other splits stay as
/// they are. Returns the number of prompts removed.
pub fn remove_from_training(lists: &mut Texts) -> usize {
    let mut removed = 0;
    for source in &mut lists.source {
        for pool in [&mut source.train.words, &mut source.train.lines] {
            let before = pool.len();
            pool.retain(|p| place(p).is_none());
            removed += before - pool.len();
        }
    }
    removed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_ignore_spacing_and_unicode_composition() {
        assert_eq!(key("  a \t b\n"), "a b");
        assert_eq!(key("e\u{301}t\u{e9}"), "\u{e9}t\u{e9}");
    }

    #[test]
    fn every_list_contributes_and_places_name_no_text() {
        let held = texts();
        for list in [
            "maths list 2",
            "maths list 4",
            "maths list 5",
            "held-out line list",
            "multi-line list",
        ] {
            assert!(held.values().any(|p| p.starts_with(list)), "{list}");
        }
        for list in [
            "maths list 4, test",
            "maths list 4, dev",
            "held-out line list, test",
            "held-out line list, dev",
        ] {
            assert!(held.values().any(|p| p.starts_with(list)), "{list}");
        }
        let line = line_prompts::repository().prompts.remove(0);
        assert!(place(&format!(" {} ", line.text)).is_some());
    }

    #[test]
    fn every_maths_list_prompt_is_a_held_out_formula_in_any_spelling() {
        let mut n = 0;
        for (list, version) in math_prompts::LISTS {
            for p in math_prompts::list_in(list, version).unwrap().prompts {
                assert!(is_math_formula(&p.canonical), "{list} {version} {}", p.id);
                assert!(is_math_formula(&p.latex), "{list} {version} {}", p.id);
                n += 1;
            }
        }
        assert!(n >= 200, "{n}");
        assert!(!is_math_formula("x ^ { 2 } + 1 = 0 + 0 + 0 + 0 + 7"));
    }

    #[test]
    fn the_check_fails_on_a_held_out_formula_and_an_unfiltered_lm() {
        let dir = std::env::temp_dir().join(format!("heldout-check-{}", std::process::id()));
        let train = dir.join("math").join("train");
        std::fs::create_dir_all(&train).unwrap();
        let held = &math_prompts::list_version(5).unwrap().prompts[3].canonical;
        std::fs::write(
            train.join("index.jsonl"),
            "{\"latex\": [\"x = 7 + 7 + 7 + 7\"]}\n",
        )
        .unwrap();
        let math = dir.join("math");
        let math = math.to_str().unwrap();
        assert_eq!(check(&["--math", math]), Ok(1));
        let row = serde_json::json!({"latex": ["x = 7 + 7 + 7 + 7", held]});
        std::fs::write(train.join("index.jsonl"), format!("{row}\n")).unwrap();
        let err = check(&["--math", math]).unwrap_err();
        assert!(
            err.contains("row 1") && !err.contains(held.as_str()),
            "{err}"
        );
        let lm = dir.join("lm");
        std::fs::create_dir_all(&lm).unwrap();
        std::fs::write(lm.join("run.json"), "{}").unwrap();
        assert!(check(&["--lm", lm.to_str().unwrap()]).is_err());
        std::fs::write(lm.join("run.json"), "{\"held_out_removed\": 0}").unwrap();
        assert_eq!(check(&["--lm", lm.to_str().unwrap()]), Ok(0));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
