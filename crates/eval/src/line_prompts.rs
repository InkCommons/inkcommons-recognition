//! Held-out line prompts for volunteer capture (M2.10): the list in
//! `data/prompts/line-heldout-v1.toml`, its checks and the copy used by the
//! capture page of the website. See `docs/data/line-heldout-capture.md`.
//!
//! Each prompt is one line of a text prompt category. None is in the text
//! prompt pools (`data/prompts/text-v2`), so a line model trained on word or
//! Evaluate captures, which draw from those pools, never saw these texts.

use crate::text_prompts::{self, alphabet, ALPHABET};
use inkcommons_recognizer::decode::OutputType;
use serde::Deserialize;
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};
use unicode_normalization::UnicodeNormalization;

/// Identifier of the list in capture manifests.
pub const LIST_ID: &str = "inkcommons-line-heldout";
/// The list of this repository, version 1.
pub const LIST: &str = include_str!("../../../data/prompts/line-heldout-v1.toml");
/// Language of the list and of its page.
pub const LANGUAGE: &str = "fr";
/// Splits: `dev` for development, `test` read once on the maintainer's signal.
pub const SPLITS: [&str; 2] = ["dev", "test"];
/// Categories, with the output type a prompt of each is read with.
pub const CATEGORIES: [(&str, OutputType); 5] = [
    ("letters", OutputType::Text),
    ("words", OutputType::Text),
    ("sentences", OutputType::Text),
    ("numbers", OutputType::Number),
    ("symbols", OutputType::InlineMath),
];
/// Prompts per category and split, at least.
pub const MIN_PER_SPLIT: usize = 8;
/// Long grouped numbers (at least nine digits) per split, at least.
pub const MIN_LONG_NUMBERS: usize = 3;
/// Longest prompt, in characters.
pub const MAX_CHARS: usize = 64;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Source {
    list: String,
    version: u32,
    language: String,
    prompt: Vec<Entry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    id: String,
    category: String,
    split: String,
    text: String,
}

/// One prompt of the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Prompt {
    pub id: String,
    pub category: String,
    pub split: String,
    pub text: String,
    pub output_type: OutputType,
}

/// The checked list.
#[derive(Clone, Debug)]
pub struct Prompts {
    pub list: String,
    pub version: u32,
    pub language: String,
    pub prompts: Vec<Prompt>,
}

impl Prompts {
    pub fn get(&self, id: &str) -> Option<&Prompt> {
        self.prompts.iter().find(|p| p.id == id)
    }
}

/// The repository list, checked by the tests.
pub fn repository() -> Prompts {
    parse(LIST).expect("data/prompts/line-heldout-v1.toml is checked by the tests")
}

/// The output type of a category, if it is one.
pub fn output_type(category: &str) -> Option<OutputType> {
    CATEGORIES
        .iter()
        .find(|(c, _)| *c == category)
        .map(|(_, t)| *t)
}

/// A number of at least nine digits, grouped with plain spaces.
fn long_grouped(text: &str) -> bool {
    text.contains(' ') && text.chars().filter(char::is_ascii_digit).count() >= 9
}

/// Parse and check a list. Every problem is reported, one per line.
pub fn parse(text: &str) -> Result<Prompts, Vec<String>> {
    let source: Source = toml::from_str(text).map_err(|e| vec![e.to_string()])?;
    let allowed = alphabet(ALPHABET).map_err(|e| vec![e])?;
    // Every text of the pools, offered or future: held-out texts avoid them.
    let pool = text_prompts::pool();
    let pooled: BTreeSet<&str> = pool
        .prompts
        .iter()
        .chain(&pool.future)
        .map(|p| p.text.as_str())
        .collect();
    let mut errors = Vec::new();
    if source.list != LIST_ID {
        errors.push(format!("list must be {LIST_ID:?}"));
    }
    if source.version == 0 {
        errors.push("version must be at least 1".into());
    }
    if source.language != LANGUAGE {
        errors.push(format!("language must be {LANGUAGE:?}"));
    }
    let mut ids = BTreeSet::new();
    let mut texts = BTreeSet::new();
    let mut prompts = Vec::new();
    for e in source.prompt {
        let id = e.id.clone();
        let mut err = |m: String| errors.push(format!("{id}: {m}"));
        let digits = e.id.strip_prefix('h').unwrap_or("");
        if digits.len() != 2 || !digits.bytes().all(|b| b.is_ascii_digit()) {
            err("id must be h and two digits".into());
        }
        if !ids.insert(e.id.clone()) {
            err("duplicate id".into());
        }
        if !SPLITS.contains(&e.split.as_str()) {
            err(format!("unknown split {:?}", e.split));
        }
        let Some(output) = output_type(&e.category) else {
            err(format!("unknown category {:?}", e.category));
            continue;
        };
        let t = &e.text;
        let n = t.chars().count();
        if t.nfc().collect::<String>() != *t {
            err(format!("{t:?} is not NFC"));
        }
        if t.trim() != t || t.contains("  ") || t.is_empty() || t.chars().any(char::is_control) {
            err(format!(
                "{t:?} is untrimmed, empty, has double spaces or controls"
            ));
        }
        if n > MAX_CHARS {
            err(format!("{t:?} is longer than {MAX_CHARS} characters"));
        }
        for c in t.chars() {
            if !allowed.contains(&c) {
                err(format!("{c:?} is outside the model alphabet"));
            } else if !output.allows(c) {
                err(format!(
                    "{c:?} is not allowed by output type {}",
                    output.name()
                ));
            }
        }
        if pooled.contains(t.as_str()) {
            err(format!("{t:?} is in the text prompt pools"));
        }
        if !texts.insert(t.clone()) {
            err("the same text twice".into());
        }
        prompts.push(Prompt {
            id: e.id,
            category: e.category,
            split: e.split,
            text: e.text,
            output_type: output,
        });
    }
    let mut sizes = BTreeMap::new();
    for (category, _) in CATEGORIES {
        for split in SPLITS {
            let group: Vec<&Prompt> = prompts
                .iter()
                .filter(|p| p.category == category && p.split == split)
                .collect();
            sizes.insert((category, split), group.len());
            if group.len() < MIN_PER_SPLIT {
                errors.push(format!(
                    "{category} {split}: fewer than {MIN_PER_SPLIT} prompts"
                ));
            }
            if category == "numbers"
                && group.iter().filter(|p| long_grouped(&p.text)).count() < MIN_LONG_NUMBERS
            {
                errors.push(format!(
                    "numbers {split}: fewer than {MIN_LONG_NUMBERS} long grouped numbers"
                ));
            }
        }
        if sizes[&(category, "dev")] != sizes[&(category, "test")] {
            errors.push(format!("{category}: dev and test differ in size"));
        }
    }
    if errors.is_empty() {
        Ok(Prompts {
            list: source.list,
            version: source.version,
            language: source.language,
            prompts,
        })
    } else {
        Err(errors)
    }
}

/// The website's copy: the list's identifier, version and SHA-256, then
/// every prompt with its category, split, output type and text.
pub fn site_module(text: &str, sha256: &str) -> Result<String, Vec<String>> {
    let prompts = parse(text)?;
    let rows: Vec<String> = prompts
        .prompts
        .iter()
        .map(|p| {
            json!({
                "id": p.id, "category": p.category, "split": p.split,
                "outputType": p.output_type.name(), "text": p.text,
            })
            .to_string()
        })
        .collect();
    let list = json!({
        "list": prompts.list, "version": prompts.version,
        "language": prompts.language, "sha256": sha256,
    });
    Ok(format!(
        "// Generated by `inkrec line-prompts` from data/prompts/line-heldout-v{}.toml in\n\
         // InkCommons/inkcommons-recognition. Do not edit by hand.\n\
         // Prompts: CC0 1.0 (https://creativecommons.org/publicdomain/zero/1.0/). Generator (inkrec): MIT.\n\
         export const list = {list};\n\
         export const prompts = [\n  {}\n];\n",
        prompts.version,
        rows.join(",\n  ")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_repository_list_is_valid_and_balanced() {
        let prompts = parse(LIST).unwrap_or_else(|e| panic!("{}", e.join("\n")));
        assert_eq!(prompts.prompts.len(), 80);
        for (category, _) in CATEGORIES {
            for split in SPLITS {
                let n = prompts
                    .prompts
                    .iter()
                    .filter(|p| p.category == category && p.split == split)
                    .count();
                assert_eq!(n, 8, "{category} {split}");
            }
        }
        let h52 = prompts.get("h52").unwrap();
        assert_eq!(h52.text, "865 402 117 309");
        assert_eq!(h52.output_type, OutputType::Number);
        assert!(long_grouped(&h52.text));
        assert_eq!(
            prompts.get("h65").unwrap().output_type,
            OutputType::InlineMath
        );
    }

    #[test]
    fn every_rule_is_enforced() {
        let bad = |from: &str, to: &str, expected: &str| {
            let text = LIST.replacen(from, to, 1);
            assert_ne!(text, LIST, "{from}");
            let errors = parse(&text).err().unwrap_or_default();
            assert!(
                errors.iter().any(|e| e.contains(expected)),
                "{from} -> {to}: {errors:?}"
            );
        };
        bad("text = \"b d\"", "text = \"a\"", "in the text prompt pools");
        bad("text = \"b d\"", "text = \"p q\"", "the same text twice");
        bad("text = \"b d\"", "text = \"b  d\"", "double spaces");
        bad(
            "text = \"b d\"",
            "text = \"b $\"",
            "outside the model alphabet",
        );
        bad(
            "text = \"b d\"",
            "text = \"b 4\"",
            "not allowed by output type text",
        );
        bad(
            "text = \"2048\"",
            "text = \"20 %\"",
            "not allowed by output type number",
        );
        bad("id = \"h01\"", "id = \"h1\"", "id must be h");
        bad("id = \"h02\"", "id = \"h01\"", "duplicate id");
        bad(
            "split = \"test\", text = \"a d g\"",
            "split = \"dev\", text = \"a d g\"",
            "dev and test differ",
        );
        bad(
            "category = \"letters\", split = \"dev\", text = \"b d\"",
            "category = \"digits\", split = \"dev\", text = \"b d\"",
            "unknown category",
        );
        bad(
            "text = \"3 141 592 653\"",
            "text = \"3141\"",
            "long grouped numbers",
        );
        bad("language = \"fr\"", "language = \"en\"", "language must be");
        bad(
            "text = \"Le facteur passe vers midi.\"",
            "text = \"Le facteur passe vers midi, puis il repart vers la poste du quartier.\"",
            "longer than 64",
        );
    }

    #[test]
    fn the_site_copy_lists_every_prompt() {
        let module = site_module(LIST, "0".repeat(64).as_str()).unwrap();
        assert!(module.contains("\"list\":\"inkcommons-line-heldout\""));
        assert!(module.contains("\"outputType\":\"inline-math\""));
        assert_eq!(module.matches("\"id\":\"h").count(), 80);
    }
}
