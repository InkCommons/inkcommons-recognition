//! Text prompt pools for volunteer capture and evaluation (M1.5): the files
//! in `data/prompts/text-v2/`, their checks, the copy used by the capture and
//! evaluate pages of the website, and the check of a drawn run recorded in a
//! capture manifest. See `docs/data/text-prompts.md`.
//!
//! Every prompt of a pool category must fit the alphabet of the pinned preview
//! model (`alphabet.txt`) and the output type it is read with. Prompts that
//! need characters outside the alphabet wait in the `future` file, which the
//! pages never offer.

use inkcommons_recognizer::decode::OutputType;
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use unicode_normalization::UnicodeNormalization;

/// Identifier of the pool in capture manifests.
pub const POOL_ID: &str = "inkcommons-text-prompts";
/// Version of the pool format and content.
pub const VERSION: u32 = 2;
/// Categories the pages offer, in display order, with their id prefix.
pub const CATEGORIES: [(&str, char); 5] = [
    ("letters", 'l'),
    ("words", 'w'),
    ("sentences", 's'),
    ("numbers", 'n'),
    ("symbols", 'y'),
];
/// Prompts waiting for a model whose alphabet has their characters.
pub const FUTURE: (&str, char) = ("future", 'f');
/// A drawn run mixing every category.
pub const MIXED: &str = "mixed";
/// Languages of the pages. `und` prompts serve both.
pub const LANGUAGES: [&str; 2] = ["en", "fr"];
/// Each category offers at least this many prompts per language, so a run
/// of the largest size never repeats a prompt.
pub const MIN_PER_LANGUAGE: usize = 40;
/// Run sizes the pages offer.
pub const SIZES: [usize; 3] = [10, 20, 40];
/// Longest prompt, in characters.
pub const MAX_CHARS: usize = 64;

/// Alphabet of the preview model at Hub commit
/// 9bb76c002674b0dd09ab7f14e42d3b50bf4daeca (M2.8, the same 133 classes as
/// M2.7b), one class per line, `<blank>` last.
pub const ALPHABET: &str = include_str!("../../../data/prompts/text-v2/alphabet.txt");
/// SHA-256 of `model.alphabet.txt` at that commit.
pub const ALPHABET_SHA256: &str =
    "ed1260366d9dd503af7c00ec5aea8cbc778be2aff827bd29d033bdeefc9ccc76";

/// The pool files of this repository, categories first, then `future`.
pub const SOURCES: [(&str, &str); 6] = [
    (
        "letters",
        include_str!("../../../data/prompts/text-v2/letters.toml"),
    ),
    (
        "words",
        include_str!("../../../data/prompts/text-v2/words.toml"),
    ),
    (
        "sentences",
        include_str!("../../../data/prompts/text-v2/sentences.toml"),
    ),
    (
        "numbers",
        include_str!("../../../data/prompts/text-v2/numbers.toml"),
    ),
    (
        "symbols",
        include_str!("../../../data/prompts/text-v2/symbols.toml"),
    ),
    (
        "future",
        include_str!("../../../data/prompts/text-v2/future.toml"),
    ),
];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    version: u32,
    category: String,
    output_type: String,
    prompt: Vec<Entry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    id: String,
    text: String,
    language: Option<String>,
    output_type: Option<String>,
    target: Option<String>,
}

/// One prompt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Prompt {
    pub id: String,
    pub category: String,
    /// `en`, `fr` or `und` (both).
    pub language: String,
    pub text: String,
    /// The reading type the pages use for this prompt.
    pub output_type: OutputType,
    /// For `future` prompts, the category they will join.
    pub target: Option<String>,
}

/// A checked pool.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pool {
    /// Prompts the pages offer, in file order.
    pub prompts: Vec<Prompt>,
    /// Prompts outside the alphabet, never offered.
    pub future: Vec<Prompt>,
    /// SHA-256 of the offered category files, concatenated in category order.
    pub sha256: String,
}

impl Pool {
    pub fn get(&self, id: &str) -> Option<&Prompt> {
        self.prompts.iter().find(|p| p.id == id)
    }

    /// Prompts of a category offered in a language.
    pub fn offered<'a>(
        &'a self,
        category: &'a str,
        language: &'a str,
    ) -> impl Iterator<Item = &'a Prompt> {
        self.prompts.iter().filter(move |p| {
            p.category == category && (p.language == "und" || p.language == language)
        })
    }
}

/// The characters of an alphabet file: one class per line, `<blank>` excluded.
pub fn alphabet(text: &str) -> Result<BTreeSet<char>, String> {
    let mut set = BTreeSet::new();
    for line in text
        .split('\n')
        .filter(|l| !l.is_empty() && *l != "<blank>")
    {
        let mut chars = line.chars();
        match (chars.next(), chars.next()) {
            (Some(c), None) if set.insert(c) => {}
            _ => return Err(format!("alphabet: unexpected class {line:?}")),
        }
    }
    Ok(set)
}

fn sha256(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

/// A prompt shape every page can show and every writer can copy.
fn well_formed(text: &str) -> bool {
    let count = text.chars().count();
    (1..=MAX_CHARS).contains(&count)
        && text.trim() == text
        && !text.contains("  ")
        && text.nfc().eq(text.chars())
        && !text.chars().any(|c| c.is_control())
}

/// Read and check pool files given as `(category, TOML)`: the five
/// categories, each once, and optionally `future`. Collects every error.
pub fn parse(sources: &[(&str, &str)], alphabet_text: &str) -> Result<Pool, Vec<String>> {
    let mut errors = Vec::new();
    let letters = alphabet(alphabet_text).map_err(|e| vec![e])?;
    let mut ids = BTreeSet::new();
    let mut seen = BTreeSet::new();
    let (mut prompts, mut future) = (Vec::new(), Vec::new());
    let mut hashed = Vec::new();
    for (name, _) in CATEGORIES {
        if !sources.iter().any(|(c, _)| *c == name) {
            errors.push(format!("{name}: missing file"));
        }
    }
    for &(name, text) in sources {
        let Some(&(category, prefix)) =
            CATEGORIES.iter().chain([&FUTURE]).find(|(c, _)| *c == name)
        else {
            errors.push(format!("{name}: unknown category"));
            continue;
        };
        let is_future = category == FUTURE.0;
        if !is_future {
            hashed.extend_from_slice(text.as_bytes());
        }
        let file: File = match toml::from_str(text) {
            Ok(file) => file,
            Err(e) => {
                errors.push(format!("{name}: {e}"));
                continue;
            }
        };
        if file.version != VERSION {
            errors.push(format!("{name}: version {} is not {VERSION}", file.version));
        }
        if file.category != category {
            errors.push(format!("{name}: category {} in file {name}", file.category));
        }
        let Some(default_type) = OutputType::from_name(&file.output_type) else {
            errors.push(format!("{name}: unknown output type {}", file.output_type));
            continue;
        };
        for entry in file.prompt {
            let id = &entry.id;
            if !(id.len() == 4
                && id.starts_with(prefix)
                && id[1..].bytes().all(|b| b.is_ascii_digit()))
            {
                errors.push(format!("{id}: expected {prefix} and three digits"));
            }
            if !ids.insert(id.clone()) {
                errors.push(format!("{id}: duplicate id"));
            }
            let language = entry.language.clone().unwrap_or_else(|| "und".into());
            if language != "und" && !LANGUAGES.contains(&language.as_str()) {
                errors.push(format!("{id}: unknown language {language}"));
            }
            let output_type = match entry.output_type.as_deref() {
                None => default_type,
                Some(name) => OutputType::from_name(name).unwrap_or_else(|| {
                    errors.push(format!("{id}: unknown output type {name}"));
                    default_type
                }),
            };
            if !well_formed(&entry.text) {
                errors.push(format!(
                    "{id}: {:?} must be NFC, 1 to {MAX_CHARS} characters, trimmed, with single spaces",
                    entry.text
                ));
            }
            let outside: String = entry
                .text
                .chars()
                .filter(|c| !letters.contains(c))
                .collect();
            if is_future {
                if outside.is_empty() {
                    errors.push(format!("{id}: fits the alphabet, move it to a category"));
                }
                match entry.target.as_deref() {
                    Some(t) if CATEGORIES.iter().any(|(c, _)| *c == t) => {}
                    _ => errors.push(format!("{id}: future prompts need a target category")),
                }
            } else {
                if !outside.is_empty() {
                    errors.push(format!(
                        "{id}: {outside:?} not in the model alphabet, move it to future.toml"
                    ));
                }
                let refused: String = entry
                    .text
                    .chars()
                    .filter(|&c| !output_type.allows(c))
                    .collect();
                if !refused.is_empty() {
                    errors.push(format!(
                        "{id}: {refused:?} not allowed by output type {}",
                        output_type.name()
                    ));
                }
                if entry.target.is_some() {
                    errors.push(format!("{id}: only future prompts have a target"));
                }
                // The same text twice in a category could be drawn twice in one run.
                for lang in LANGUAGES {
                    if (language == "und" || language == lang)
                        && !seen.insert((category, lang, entry.text.clone()))
                    {
                        errors.push(format!(
                            "{id}: {:?} repeats a {category} prompt in {lang}",
                            entry.text
                        ));
                    }
                }
            }
            let prompt = Prompt {
                id: entry.id,
                category: category.into(),
                language,
                text: entry.text,
                output_type,
                target: entry.target,
            };
            if is_future {
                future.push(prompt)
            } else {
                prompts.push(prompt)
            }
        }
    }
    let pool = Pool {
        prompts,
        future,
        sha256: sha256(&hashed),
    };
    for (category, _) in CATEGORIES {
        for lang in LANGUAGES {
            let count = pool.offered(category, lang).count();
            if count < MIN_PER_LANGUAGE {
                errors.push(format!(
                    "{category}: {count} prompts in {lang}, at least {MIN_PER_LANGUAGE} needed"
                ));
            }
        }
    }
    if errors.is_empty() {
        Ok(pool)
    } else {
        Err(errors)
    }
}

/// The checked pool of this repository.
pub fn pool() -> Pool {
    parse(&SOURCES, ALPHABET).expect("data/prompts/text-v2 is checked by the tests")
}

/// The site copy: a JavaScript module with the pool identifier, version and
/// hash, the categories, the run sizes and every offered prompt. Future
/// prompts are left out.
pub fn site_module(pool: &Pool) -> String {
    let rows: Vec<String> = pool
        .prompts
        .iter()
        .map(|p| {
            json!({"id": p.id, "category": p.category, "language": p.language,
                "text": p.text, "outputType": p.output_type.name()})
            .to_string()
        })
        .collect();
    let head = json!({"pool": POOL_ID, "version": VERSION, "sha256": pool.sha256});
    let categories: Vec<&str> = CATEGORIES.iter().map(|(c, _)| *c).collect();
    format!(
        "// Generated by `inkrec text-prompts` from data/prompts/text-v2 in\n\
         // InkCommons/inkcommons-recognition. Do not edit by hand.\n\
         // Prompts: CC0 1.0 (https://creativecommons.org/publicdomain/zero/1.0/). Generator (inkrec): MIT.\n\
         export const pool = {head};\n\
         export const categories = {};\n\
         export const sizes = {};\n\
         export const prompts = [\n  {}\n];\n",
        json!(categories),
        json!(SIZES),
        rows.join(",\n  ")
    )
}

/// Per-category and per-language counts, for reports.
pub fn counts(pool: &Pool) -> BTreeMap<(String, String), usize> {
    let mut counts = BTreeMap::new();
    for (category, _) in CATEGORIES {
        for lang in LANGUAGES {
            counts.insert(
                (category.into(), lang.into()),
                pool.offered(category, lang).count(),
            );
        }
    }
    counts
}

/// Check the drawn run of a word capture manifest against the pool: the
/// optional `draw` object and the `promptId`, `category` and `outputType` of
/// each sample. A manifest without `draw` (every capture written before the
/// pools) passes. The page draws the prompts; this only checks what it wrote.
pub fn check_draw(manifest: &Value, pool: &Pool) -> Result<(), String> {
    let samples = manifest["samples"].as_array().ok_or("samples")?;
    let Some(draw) = manifest.get("draw") else {
        return match samples
            .iter()
            .any(|s| s.get("promptId").is_some() || s.get("category").is_some())
        {
            true => Err("prompt ids without draw".into()),
            false => Ok(()),
        };
    };
    let fields = [
        "pool", "version", "sha256", "category", "seed", "count", "ids",
    ];
    let object = draw.as_object().ok_or("draw")?;
    if object.keys().any(|k| !fields.contains(&k.as_str())) {
        return Err("draw: unexpected field".into());
    }
    if draw["pool"] != POOL_ID || draw["version"] != VERSION {
        return Err("draw: unknown pool or version".into());
    }
    if draw["sha256"] != pool.sha256.as_str() {
        return Err("draw: the pool changed since this run".into());
    }
    let category = draw["category"].as_str().ok_or("draw: category")?;
    if category != MIXED && !CATEGORIES.iter().any(|(c, _)| *c == category) {
        return Err(format!("draw: unknown category {category}"));
    }
    draw["seed"]
        .as_u64()
        .filter(|s| *s <= u32::MAX as u64)
        .ok_or("draw: seed")?;
    let count = draw["count"].as_u64().ok_or("draw: count")? as usize;
    let ids: Vec<&str> = draw["ids"]
        .as_array()
        .ok_or("draw: ids")?
        .iter()
        .filter_map(Value::as_str)
        .collect();
    if ids.len() != count
        || ids.iter().collect::<BTreeSet<_>>().len() != count
        || samples.len() > count
    {
        return Err("draw: ids must be distinct, one per drawn prompt".into());
    }
    let language = manifest["language"].as_str().unwrap_or("und");
    for id in &ids {
        let p = pool.get(id).ok_or(format!("draw: unknown prompt {id}"))?;
        if (category != MIXED && p.category != category)
            || (p.language != "und" && p.language != language)
        {
            return Err(format!(
                "draw: {id} is not a {category} prompt in {language}"
            ));
        }
    }
    for sample in samples {
        let id = sample["promptId"].as_str().ok_or("sample: promptId")?;
        let p = pool
            .get(id)
            .filter(|_| ids.contains(&id))
            .ok_or(format!("sample: {id} was not drawn"))?;
        // A prompt of language und may be shown with the decimal separator
        // of the page language (crate::decimals::shown_as).
        let shown = sample["prompt"].as_str().unwrap_or_default();
        let prompt_ok =
            shown == p.text || (p.language == "und" && crate::decimals::shown_as(shown, &p.text));
        if !prompt_ok
            || sample
                .get("lang")
                .is_some_and(|l| !crate::decimals::LANGS.iter().any(|k| l == *k))
            || sample["category"] != p.category.as_str()
            || sample["outputType"] != p.output_type.name()
        {
            return Err(format!("sample: {id} does not match the pool"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_alphabet_is_the_pinned_one() {
        assert_eq!(sha256(ALPHABET.as_bytes()), ALPHABET_SHA256);
        let set = alphabet(ALPHABET).unwrap();
        // 133 classes: 132 characters with the space, and the CTC blank.
        assert_eq!(set.len(), 132);
        assert!(set.contains(&' ') && set.contains(&'œ') && set.contains(&'€'));
        assert!(!set.contains(&'$') && !set.contains(&'÷'));
    }

    #[test]
    fn every_offered_prompt_fits_the_alphabet_and_its_output_type() {
        let pool = parse(&SOURCES, ALPHABET).unwrap_or_else(|e| panic!("{}", e.join("\n")));
        let set = alphabet(ALPHABET).unwrap();
        for p in &pool.prompts {
            assert!(p.text.chars().all(|c| set.contains(&c)), "{}", p.id);
            assert!(p.text.chars().all(|c| p.output_type.allows(c)), "{}", p.id);
        }
        for p in &pool.future {
            assert!(p.text.chars().any(|c| !set.contains(&c)), "{}", p.id);
        }
        for ((category, lang), count) in counts(&pool) {
            assert!(count >= MIN_PER_LANGUAGE, "{category} {lang}: {count}");
        }
        // The letters cover every accented letter the brief lists, with capitals.
        for c in "éèêëàâùûüôîïçœæÉÈÊËÀÂÙÛÜÔÎÏÇŒÆ".chars() {
            assert!(
                pool.prompts
                    .iter()
                    .any(|p| p.category == "letters" && p.text == c.to_string()),
                "{c}"
            );
        }
        assert!(pool.future.iter().any(|p| p.text == "$"));
    }

    #[test]
    fn invalid_pools_are_rejected_with_every_error() {
        let mut sources = SOURCES.to_vec();
        let bad = "version = 2\ncategory = \"symbols\"\noutput_type = \"number\"\nprompt = [\n\
            { id = \"y001\", text = \"$5\" },\n{ id = \"y001\", text = \"a b\" },\n\
            { id = \"x2\", text = \" x\", language = \"de\" },\n{ id = \"y003\", text = \"1\", target = \"numbers\" },\n]\n";
        sources[4] = ("symbols", bad);
        sources[5] = ("future", "version = 2\ncategory = \"future\"\noutput_type = \"auto\"\nprompt = [ { id = \"f001\", text = \"a\" } ]\n");
        let errors = parse(&sources, ALPHABET).unwrap_err().join("\n");
        for expected in [
            "not in the model alphabet",
            "duplicate id",
            "expected y and three digits",
            "unknown language",
            "must be NFC",
            "not allowed by output type number",
            "only future prompts",
            "fits the alphabet",
            "future prompts need a target",
            "symbols: 3 prompts in en",
        ] {
            assert!(errors.contains(expected), "{expected}\n{errors}");
        }
    }

    #[test]
    fn the_site_module_offers_no_future_prompt() {
        let pool = pool();
        let module = site_module(&pool);
        assert!(module.contains(r#""pool":"inkcommons-text-prompts""#));
        assert!(module.contains("// Prompts: CC0 1.0 (https://creativecommons.org/publicdomain/zero/1.0/). Generator (inkrec): MIT.\n"));
        assert!(module.contains(&format!(r#""sha256":"{}""#, pool.sha256)));
        assert!(module.contains(
            r#"{"category":"letters","id":"l001","language":"und","outputType":"text","text":"a"}"#
        ));
        assert_eq!(module.matches("\"outputType\"").count(), pool.prompts.len());
        assert!(!module.contains('$') && !module.contains('÷') && !module.contains("\"f0"));
    }

    fn manifest(pool: &Pool, ids: &[&str], category: &str) -> Value {
        let samples: Vec<Value> = ids
            .iter()
            .map(|id| {
                let p = pool.get(id).unwrap();
                json!({"prompt": p.text, "promptId": id, "category": p.category, "outputType": p.output_type.name()})
            })
            .collect();
        json!({"language": "fr", "samples": samples, "draw": {"pool": POOL_ID, "version": VERSION,
            "sha256": pool.sha256, "category": category, "seed": 1729, "count": ids.len(), "ids": ids}})
    }

    #[test]
    fn drawn_runs_are_checked_against_the_pool() {
        let pool = pool();
        let fr: Vec<&str> = pool
            .offered("words", "fr")
            .take(3)
            .map(|p| p.id.as_str())
            .collect();
        assert_eq!(check_draw(&manifest(&pool, &fr, "words"), &pool), Ok(()));
        assert_eq!(
            check_draw(&manifest(&pool, &["l001", "n001", fr[0]], MIXED), &pool),
            Ok(())
        );
        // Old manifests have no draw.
        assert_eq!(
            check_draw(&json!({"samples": [{"prompt": "été"}]}), &pool),
            Ok(())
        );
        let en = pool
            .offered("words", "en")
            .find(|p| p.language == "en")
            .unwrap();
        assert!(
            check_draw(&manifest(&pool, &[en.id.as_str()], "words"), &pool).is_err(),
            "English word in French"
        );
        assert!(
            check_draw(&manifest(&pool, &["l001"], "words"), &pool).is_err(),
            "wrong category"
        );
        let mut changed = manifest(&pool, &fr, "words");
        changed["draw"]["sha256"] = json!("0".repeat(64));
        assert!(check_draw(&changed, &pool).is_err());
        let mut edited = manifest(&pool, &fr, "words");
        edited["samples"][0]["prompt"] = json!("autre");
        assert!(check_draw(&edited, &pool).is_err());
        // Decimals of language und may be shown in the page convention.
        let mut shown = manifest(&pool, &["n015", "n026", "n028"], "numbers");
        shown["samples"][0]["prompt"] = json!("3.14");
        shown["samples"][0]["lang"] = json!("en");
        shown["samples"][1]["prompt"] = json!("-273,15");
        shown["samples"][1]["lang"] = json!("fr");
        shown["samples"][2]["prompt"] = json!("1\u{202f}000");
        assert_eq!(check_draw(&shown, &pool), Ok(()));
        shown["samples"][0]["lang"] = json!("de");
        assert!(check_draw(&shown, &pool).is_err(), "unknown lang");
        // English-only thousands keep their comma.
        let mut en = manifest(&pool, &["n032"], "numbers");
        en["language"] = json!("en");
        assert_eq!(check_draw(&en, &pool), Ok(()));
        en["samples"][0]["prompt"] = json!("1.000");
        assert!(check_draw(&en, &pool).is_err(), "n032 is not und");
        let mut repeated = manifest(&pool, &fr, "words");
        repeated["draw"]["ids"][1] = json!(fr[0]);
        assert!(check_draw(&repeated, &pool).is_err());
    }
}
