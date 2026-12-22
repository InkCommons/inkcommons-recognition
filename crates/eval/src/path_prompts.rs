//! Contributor path prompts (`data/prompts/path-v1.toml`): the fixed prompts
//! of steps 1 to 4 of the website's contributor path, their checks, the copy
//! used by the Evaluate page and the check of a path run recorded in a word
//! capture manifest. See `docs/data/path-prompts.md`.
//!
//! A path run is written in list order, never shuffled. Its manifest records
//! it as a draw (`draw`, as for the text prompt pools) with this list's
//! identifier, version and SHA-256, the step's draw category, seed 0 and the
//! ids of the step's prompts offered in the run's language.

use crate::line_prompts;
use crate::text_prompts::{alphabet, ALPHABET, LANGUAGES, MAX_CHARS, MIXED};
use inkcommons_recognizer::decode::OutputType;
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use unicode_normalization::UnicodeNormalization;

/// Identifier of the list in capture manifests (`draw.pool`).
pub const POOL_ID: &str = "inkcommons-path-prompts";
/// The list of this repository, version 1.
pub const LIST: &str = include_str!("../../../data/prompts/path-v1.toml");
/// Steps of the list, in order, each with its key (the run's `set` is
/// `path-<key>`) and its parts in writing order.
pub const STEPS: [(u32, &str, [&str; 2]); 4] = [
    (1, "letters", ["letters", "joins"]),
    (2, "digits", ["digits", "signs"]),
    (3, "words", ["words", "sentences"]),
    (4, "units", ["units", "numbers"]),
];
/// Categories of the text prompt pools, with their default output type.
pub const CATEGORIES: [(&str, OutputType); 5] = [
    ("letters", OutputType::Text),
    ("words", OutputType::Text),
    ("sentences", OutputType::Text),
    ("numbers", OutputType::Number),
    ("symbols", OutputType::InlineMath),
];
/// Prompts per step and language: at least, so a step is worth a session,
/// and at most, the longest run Evaluate offers.
pub const MIN_PER_STEP: usize = 12;
pub const MAX_PER_STEP: usize = 40;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Source {
    list: String,
    version: u32,
    prompt: Vec<Entry>,
    #[serde(default)]
    future: Vec<Entry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    id: String,
    step: u32,
    part: String,
    category: String,
    language: Option<String>,
    output_type: Option<String>,
    text: String,
}

/// One prompt of the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Prompt {
    pub id: String,
    pub step: u32,
    pub part: String,
    pub category: String,
    /// `en`, `fr` or `und` (both).
    pub language: String,
    pub text: String,
    pub output_type: OutputType,
}

/// The checked list.
#[derive(Clone, Debug)]
pub struct Prompts {
    pub version: u32,
    /// SHA-256 of the list file.
    pub sha256: String,
    /// Offered prompts, in list order.
    pub prompts: Vec<Prompt>,
    /// Prompts with characters outside the model's alphabet, never offered.
    pub future: Vec<Prompt>,
}

impl Prompts {
    pub fn get(&self, id: &str) -> Option<&Prompt> {
        self.prompts.iter().find(|p| p.id == id)
    }

    /// The prompts of a step offered in a language, in writing order.
    pub fn step<'a>(&'a self, step: u32, language: &'a str) -> impl Iterator<Item = &'a Prompt> {
        self.prompts
            .iter()
            .filter(move |p| p.step == step && (p.language == "und" || p.language == language))
    }

    /// The draw category of a step: its prompts' category when they share
    /// one, `mixed` otherwise.
    pub fn draw_category(&self, step: u32) -> &str {
        let categories: BTreeSet<&str> = self
            .prompts
            .iter()
            .filter(|p| p.step == step)
            .map(|p| p.category.as_str())
            .collect();
        match categories.len() {
            1 => categories.into_iter().next().unwrap_or(MIXED),
            _ => MIXED,
        }
    }
}

/// The repository list, checked by the tests.
pub fn repository() -> Prompts {
    parse(LIST).expect("data/prompts/path-v1.toml is checked by the tests")
}

fn default_output(category: &str) -> Option<OutputType> {
    CATEGORIES
        .iter()
        .find(|(c, _)| *c == category)
        .map(|(_, t)| *t)
}

/// Parse and check a list. Every problem is reported, one per line.
pub fn parse(text: &str) -> Result<Prompts, Vec<String>> {
    let source: Source = toml::from_str(text).map_err(|e| vec![e.to_string()])?;
    let allowed = alphabet(ALPHABET).map_err(|e| vec![e])?;
    // The held-out line texts stay out of the path.
    let heldout: BTreeSet<String> = line_prompts::repository()
        .prompts
        .into_iter()
        .map(|p| p.text)
        .collect();
    let mut errors = Vec::new();
    if source.list != POOL_ID {
        errors.push(format!("list must be {POOL_ID:?}"));
    }
    if source.version == 0 {
        errors.push("version must be at least 1".into());
    }
    let mut ids = BTreeSet::new();
    let mut seen = BTreeSet::new();
    let (mut prompts, mut future) = (Vec::new(), Vec::new());
    // The last (step, part index) of the offered prompts: they come in order.
    let mut last = (0u32, 0usize);
    let entries = source
        .prompt
        .into_iter()
        .map(|e| (false, e))
        .chain(source.future.into_iter().map(|e| (true, e)));
    for (is_future, e) in entries {
        let id = e.id.clone();
        let mut err = |m: String| errors.push(format!("{id}: {m}"));
        let digits = e.id.strip_prefix('p').unwrap_or("");
        if digits.len() != 3 || !digits.bytes().all(|b| b.is_ascii_digit()) {
            err("id must be p and three digits".into());
        }
        if !ids.insert(e.id.clone()) {
            err("duplicate id".into());
        }
        let Some(&(step, _, parts)) = STEPS.iter().find(|(s, _, _)| *s == e.step) else {
            err(format!("unknown step {}", e.step));
            continue;
        };
        let Some(part) = parts.iter().position(|p| *p == e.part) else {
            err(format!("unknown part {:?} of step {step}", e.part));
            continue;
        };
        if !is_future {
            if (step, part) < last {
                err("out of order: steps and their parts come in order".into());
            }
            last = (step, part);
        }
        let Some(default_type) = default_output(&e.category) else {
            err(format!("unknown category {:?}", e.category));
            continue;
        };
        let output = match e.output_type.as_deref() {
            None => default_type,
            Some(name) => match OutputType::from_name(name) {
                Some(t) => t,
                None => {
                    err(format!("unknown output type {name}"));
                    continue;
                }
            },
        };
        let language = e.language.clone().unwrap_or_else(|| "und".into());
        if language != "und" && !LANGUAGES.contains(&language.as_str()) {
            err(format!("unknown language {language}"));
        }
        let t = &e.text;
        if t.nfc().collect::<String>() != *t {
            err(format!("{t:?} is not NFC"));
        }
        if t.trim() != t || t.contains("  ") || t.is_empty() || t.chars().any(char::is_control) {
            err(format!(
                "{t:?} is untrimmed, empty, has double spaces or controls"
            ));
        }
        if t.chars().count() > MAX_CHARS {
            err(format!("{t:?} is longer than {MAX_CHARS} characters"));
        }
        let outside: String = t.chars().filter(|c| !allowed.contains(c)).collect();
        if is_future {
            if outside.is_empty() {
                err("fits the alphabet, move it to the prompts".into());
            }
        } else {
            if !outside.is_empty() {
                err(format!(
                    "{outside:?} is outside the model alphabet, move it to future"
                ));
            }
            let refused: String = t.chars().filter(|&c| !output.allows(c)).collect();
            if !refused.is_empty() {
                err(format!(
                    "{refused:?} is not allowed by output type {}",
                    output.name()
                ));
            }
            if heldout.contains(t) {
                err(format!("{t:?} is a held-out line text"));
            }
            for lang in LANGUAGES {
                if (language == "und" || language == lang) && !seen.insert((step, lang, t.clone()))
                {
                    err(format!("{t:?} twice in step {step} in {lang}"));
                }
            }
        }
        let prompt = Prompt {
            id: e.id,
            step,
            part: e.part,
            category: e.category,
            language,
            text: e.text,
            output_type: output,
        };
        if is_future {
            future.push(prompt);
        } else {
            prompts.push(prompt);
        }
    }
    let list = Prompts {
        version: source.version,
        sha256: format!("{:x}", Sha256::digest(text.as_bytes())),
        prompts,
        future,
    };
    for (step, _, parts) in STEPS {
        for lang in LANGUAGES {
            let n = list.step(step, lang).count();
            if !(MIN_PER_STEP..=MAX_PER_STEP).contains(&n) {
                errors.push(format!(
                    "step {step}: {n} prompts in {lang}, {MIN_PER_STEP} to {MAX_PER_STEP} needed"
                ));
            }
            for part in parts {
                if !list.step(step, lang).any(|p| p.part == part) {
                    errors.push(format!("step {step}: no {part} prompt in {lang}"));
                }
            }
        }
    }
    if errors.is_empty() {
        Ok(list)
    } else {
        Err(errors)
    }
}

/// The website's copy: the list's identifier, version and SHA-256, the
/// steps with their key, parts and draw category, then every offered prompt.
/// Future prompts are left out.
pub fn site_module(text: &str) -> Result<String, Vec<String>> {
    let list = parse(text)?;
    let rows: Vec<String> = list
        .prompts
        .iter()
        .map(|p| {
            json!({
                "id": p.id, "step": p.step, "part": p.part, "category": p.category,
                "language": p.language, "outputType": p.output_type.name(), "text": p.text,
            })
            .to_string()
        })
        .collect();
    let steps: Vec<Value> = STEPS
        .iter()
        .map(|(step, key, parts)| {
            json!({"step": step, "key": key, "parts": parts, "category": list.draw_category(*step)})
        })
        .collect();
    let head = json!({"pool": POOL_ID, "version": list.version, "sha256": list.sha256});
    Ok(format!(
        "// Generated by `inkrec path-prompts` from data/prompts/path-v{}.toml in\n\
         // InkCommons/inkcommons-recognition. Do not edit by hand.\n\
         // Prompts: CC0 1.0 (https://creativecommons.org/publicdomain/zero/1.0/). Generator (inkrec): MIT.\n\
         export const pool = {head};\n\
         export const steps = {};\n\
         export const prompts = [\n  {}\n];\n",
        list.version,
        json!(steps),
        rows.join(",\n  ")
    ))
}

/// Check a path run recorded in a word capture manifest: the `draw` names
/// this list, a step's draw category, seed 0 and exactly the step's prompts
/// offered in the manifest's language, in order; each sample is one of them,
/// shown as stored (a `und` decimal with the page's separator) with its
/// category and output type. Returns the step.
pub fn check_draw(manifest: &Value, list: &Prompts) -> Result<u32, String> {
    let draw = manifest.get("draw").ok_or("draw")?;
    if draw["pool"] != POOL_ID || draw["version"] != list.version {
        return Err("draw: not this path list or version".into());
    }
    if draw["sha256"] != list.sha256.as_str() {
        return Err("draw: the path list changed since this run".into());
    }
    if draw["seed"] != 0 {
        return Err("draw: a path run is not shuffled, its seed is 0".into());
    }
    let language = manifest["language"].as_str().unwrap_or("und");
    let ids: Vec<&str> = draw["ids"]
        .as_array()
        .ok_or("draw: ids")?
        .iter()
        .filter_map(Value::as_str)
        .collect();
    let step = ids
        .first()
        .and_then(|id| list.get(id))
        .map(|p| p.step)
        .ok_or("draw: unknown first prompt")?;
    let expected: Vec<&str> = list.step(step, language).map(|p| p.id.as_str()).collect();
    if ids != expected || draw["count"] != ids.len() {
        return Err(format!(
            "draw: not the prompts of step {step} in {language}"
        ));
    }
    if draw["category"] != list.draw_category(step) {
        return Err("draw: category".into());
    }
    for sample in manifest["samples"].as_array().ok_or("samples")? {
        let id = sample["promptId"].as_str().ok_or("sample: promptId")?;
        let p = list
            .get(id)
            .filter(|_| ids.contains(&id))
            .ok_or(format!("sample: {id} is not in this run"))?;
        let shown = sample["prompt"].as_str().unwrap_or_default();
        let prompt_ok =
            shown == p.text || (p.language == "und" && crate::decimals::shown_as(shown, &p.text));
        if !prompt_ok
            || sample["category"] != p.category.as_str()
            || sample["outputType"] != p.output_type.name()
        {
            return Err(format!("sample: {id} does not match the path list"));
        }
    }
    Ok(step)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_repository_list_is_valid_and_balanced() {
        let list = parse(LIST).unwrap_or_else(|e| panic!("{}", e.join("\n")));
        assert_eq!(list.prompts.len(), 155);
        assert_eq!(list.future.len(), 4);
        let count = |step, lang| list.step(step, lang).count();
        assert_eq!((count(1, "fr"), count(1, "en")), (36, 36));
        assert_eq!((count(2, "fr"), count(2, "en")), (33, 33));
        assert_eq!((count(3, "fr"), count(3, "en")), (26, 26));
        assert_eq!((count(4, "fr"), count(4, "en")), (26, 26));
        assert_eq!(list.draw_category(1), "letters");
        for step in 2..=4 {
            assert_eq!(list.draw_category(step), MIXED);
        }
        assert_eq!(list.get("p064").unwrap().output_type, OutputType::Auto);
        assert_eq!(
            list.get("p122").unwrap().output_type,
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
        bad("text = \"a\" }", "text = \"b\" }", "twice in step 1");
        bad("text = \"on\"", "text = \"ll tt\"", "held-out line text");
        bad("text = \"on\"", "text = \"o  n\"", "double spaces");
        bad(
            "text = \"on\"",
            "text = \"o$\"",
            "outside the model alphabet",
        );
        bad(
            "text = \"on\"",
            "text = \"o1\"",
            "not allowed by output type text",
        );
        bad(
            "text = \"14\"",
            "text = \"14 %\"",
            "not allowed by output type number",
        );
        bad("id = \"p001\"", "id = \"p1\"", "id must be p");
        bad("id = \"p002\"", "id = \"p001\"", "duplicate id");
        bad(
            "step = 1, part = \"joins\"",
            "step = 5, part = \"joins\"",
            "unknown step",
        );
        bad(
            "step = 1, part = \"joins\"",
            "step = 1, part = \"loops\"",
            "unknown part",
        );
        bad(
            "id = \"p001\", step = 1, part = \"letters\"",
            "id = \"p001\", step = 2, part = \"digits\"",
            "out of order",
        );
        bad(
            "category = \"letters\", text = \"a\"",
            "category = \"glyphs\", text = \"a\"",
            "unknown category",
        );
        bad("text = \"±\"", "text = \"+-\"", "fits the alphabet");
        bad(
            "list = \"inkcommons-path-prompts\"",
            "list = \"other\"",
            "list must be",
        );
    }

    #[test]
    fn the_site_copy_lists_every_offered_prompt() {
        let module = site_module(LIST).unwrap();
        assert!(module.contains(r#""pool":"inkcommons-path-prompts""#));
        assert!(module.contains(r#""key":"letters""#));
        assert_eq!(module.matches("\"id\":\"p").count(), 155);
        assert!(!module.contains('±'));
    }

    fn manifest(list: &Prompts, step: u32, lang: &str) -> Value {
        let ids: Vec<&str> = list.step(step, lang).map(|p| p.id.as_str()).collect();
        let samples: Vec<Value> = list
            .step(step, lang)
            .take(3)
            .map(|p| {
                json!({"promptId": p.id, "prompt": p.text, "category": p.category,
                    "outputType": p.output_type.name()})
            })
            .collect();
        json!({"language": lang, "samples": samples, "draw": {"pool": POOL_ID,
            "version": list.version, "sha256": list.sha256, "category": list.draw_category(step),
            "seed": 0, "count": ids.len(), "ids": ids}})
    }

    #[test]
    fn path_runs_are_checked_against_the_list() {
        let list = repository();
        for step in 1..=4 {
            for lang in LANGUAGES {
                assert_eq!(check_draw(&manifest(&list, step, lang), &list), Ok(step));
            }
        }
        let mut shuffled = manifest(&list, 1, "fr");
        shuffled["draw"]["seed"] = 7.into();
        assert!(check_draw(&shuffled, &list).is_err());
        let mut short = manifest(&list, 3, "fr");
        short["draw"]["ids"].as_array_mut().unwrap().pop();
        assert!(check_draw(&short, &list).is_err());
        // An English run's ids on a French manifest.
        let mut other = manifest(&list, 3, "en");
        other["language"] = "fr".into();
        assert!(check_draw(&other, &list).is_err());
        // A decimal of language und, shown in English.
        let mut shown = manifest(&list, 4, "en");
        let decimal = list.get("p150").unwrap();
        shown["samples"] = json!([{"promptId": decimal.id, "prompt": "0.75",
            "category": "numbers", "outputType": "number"}]);
        assert_eq!(check_draw(&shown, &list), Ok(4));
        let mut edited = manifest(&list, 1, "fr");
        edited["samples"][0]["prompt"] = "b".into();
        assert!(check_draw(&edited, &list).is_err());
    }
}
