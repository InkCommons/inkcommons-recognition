//! Licence evidence and split-specific prompts for local synthesis.
use crate::metrics::normalize;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Texts {
    pub source: Vec<Source>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub book: Vec<Book>,
}

/// The byte hash binds the reviewed edition to the inclusive body line range.
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Book {
    pub title: String,
    pub language: String,
    pub url: String,
    pub licence: String,
    pub licence_url: String,
    pub checked: String,
    pub training: bool,
    pub redistribute_derived: bool,
    pub sha256: String,
    pub encoding: String,
    pub body: [usize; 2],
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub id: String,
    pub language: String,
    pub url: String,
    pub licence: String,
    pub licence_url: String,
    pub checked: String,
    pub training: bool,
    pub redistribute_derived: bool,
    pub train: Prompts,
    pub valid: Prompts,
    pub test: Prompts,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Prompts {
    pub words: Vec<String>,
    pub lines: Vec<String>,
}

impl Source {
    pub fn splits(&self) -> [(&'static str, &Prompts); 3] {
        [
            ("train", &self.train),
            ("valid", &self.valid),
            ("test", &self.test),
        ]
    }
}

fn evidence(id: &str, url: &str, licence_url: &str, checked: &str, problems: &mut Vec<String>) {
    if [url, licence_url].iter().any(|url| {
        url.strip_prefix("https://").is_none_or(|rest| {
            rest.is_empty() || rest.starts_with('/') || rest.contains(char::is_whitespace)
        })
    }) {
        problems.push(format!("{id}: expected HTTPS source and licence URLs"));
    }
    if !matches!(checked.parse::<toml::value::Datetime>(), Ok(date) if date.date.is_some() && date.time.is_none())
    {
        problems.push(format!("{id}: expected a checked date (YYYY-MM-DD)"));
    }
}

/// Accept only the reviewed kinds of grants. An unrelated licence or a
/// restriction on derivative samples requires a new review before use.
pub fn check(input: &str) -> Result<Texts, Vec<String>> {
    let texts: Texts = toml::from_str(input).map_err(|e| vec![e.to_string()])?;
    let mut problems = Vec::new();
    let mut ids = HashSet::new();
    let mut languages = HashSet::new();
    let mut seen = HashMap::new();
    for s in &texts.source {
        let id = &s.id;
        if id.is_empty()
            || !id
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
            || !ids.insert(id)
        {
            problems.push(format!("{id}: invalid or duplicate source id"));
        }
        if !matches!(s.language.as_str(), "en" | "fr") || !languages.insert(&s.language) {
            problems.push(format!("{id}: expected one source per language (fr, en)"));
        }
        evidence(id, &s.url, &s.licence_url, &s.checked, &mut problems);
        if !matches!(s.licence.as_str(), "MIT" | "CC0-1.0")
            || !s.training
            || !s.redistribute_derived
        {
            problems.push(format!(
                "{id}: need MIT or CC0-1.0, training and redistribution of derived samples"
            ));
        }
        for (split, pool) in s.splits() {
            if pool.words.is_empty() || pool.lines.is_empty() {
                problems.push(format!("{id}/{split}: need words and lines"));
            }
            for (list, word) in [(&pool.words, true), (&pool.lines, false)] {
                for text in list {
                    if text.is_empty()
                        || text.trim() != text
                        || text.chars().count() > 128
                        || text.contains(char::is_control)
                        || text.contains(char::is_whitespace) == word
                    {
                        problems.push(format!("{id}/{split}: invalid prompt {text:?}"));
                    }
                    if let Some(other) = seen.insert(normalize(text), split) {
                        problems.push(format!(
                            "{id}/{split}: duplicate of {other} prompt {text:?}"
                        ));
                    }
                }
            }
        }
    }
    if languages.len() != 2 {
        problems.push("expected French and English prompts".into());
    }
    let mut files = HashSet::new();
    for book in &texts.book {
        let id = &book.title;
        evidence(
            id,
            &book.url,
            &book.licence_url,
            &book.checked,
            &mut problems,
        );
        if book.licence != "Public domain (USA)" || !book.training || !book.redistribute_derived {
            problems.push(format!(
                "{id}: need public-domain text with training and redistribution permitted"
            ));
        }
        let name = book.url.rsplit('/').next().unwrap();
        if id.trim().is_empty()
            || !languages.contains(&book.language)
            || !name.ends_with(".txt")
            || !name
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
            || !files.insert(name)
            || book.sha256.len() != 64
            || !book.sha256.bytes().all(|c| c.is_ascii_hexdigit())
            || !matches!(book.encoding.as_str(), "UTF-8" | "ISO-8859-1")
            || book.body[0] == 0
            || book.body[0] > book.body[1]
        {
            problems.push(format!("{id}: invalid book input or duplicate filename"));
        }
    }
    if problems.is_empty() {
        Ok(texts)
    } else {
        Err(problems)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const LISTS: &str = include_str!("../../../data/synth/recipe.toml");

    #[test]
    fn checks_grants_evidence_languages_and_held_out_prompts() {
        check(LISTS).unwrap();
        for (from, to) in [
            ("MIT", "unknown"),
            ("https://", "http://"),
            ("2026-12-17", "2026-13-17"),
            ("2026-12-17", "12:02:07.2"),
            ("training = true", "training = false"),
            (
                "redistribute_derived = true",
                "redistribute_derived = false",
            ),
            ("inkcommons-en", "inkcommons-fr"),
            ("\"fr\"", "\"en\""),
            ("rivière", "été"),
            ("forestier", "two words"),
            ("A bird flew past.", "short"),
            ("Public domain (USA)", "CC-BY-SA-4.0"),
            ("https://www.gutenberg.org", "http://www.gutenberg.org"),
            ("17489-8.txt", "17493-8.txt"),
            ("154, 14035", "0, 14035"),
            ("ISO-8859-1", "unknown"),
            ("sha256 = \"", "sha256 = \"x"),
        ] {
            assert!(check(&LISTS.replace(from, to)).is_err(), "{from}");
        }
    }
}
