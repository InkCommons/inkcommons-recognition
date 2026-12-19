//! Licence evidence and split-specific prompts for local synthesis.
use crate::metrics::normalize;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::path::{Component, Path};
use unicode_normalization::{is_nfc, UnicodeNormalization};
use unicode_properties::{GeneralCategoryGroup, UnicodeGeneralCategory};

pub const NLUK_SHA256: &str = "dd3c4cf00b9ae2b690b246238faf87e34eeb34a8906f3bdfd2475f923c7c38a1";

/// Drop whole prompts containing any Appendix A spelling. Keep the synthetic
/// test pool intact. Run after resolving and verifying the registered lists.
pub fn exclude_nluk_tokens(lists: &mut Texts, list: &str) -> Result<(), String> {
    if format!("{:x}", Sha256::digest(list.as_bytes())) != NLUK_SHA256 {
        return Err("expected complete NLUK Appendix A".into());
    }
    let excluded = list.lines().collect();
    for source in &mut lists.source {
        for pool in [&mut source.train, &mut source.valid] {
            for prompts in [&mut pool.words, &mut pool.lines] {
                prompts.retain(|p| !contains_spelling(p, &excluded));
                if prompts.is_empty() {
                    return Err("empty filtered prompt pool".into());
                }
            }
        }
    }
    Ok(())
}

fn contains_spelling(prompt: &str, excluded: &HashSet<&str>) -> bool {
    prompt
        .to_lowercase()
        .split(|c: char| c.general_category_group() != GeneralCategoryGroup::Letter)
        .any(|token| excluded.contains(token))
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Texts {
    /// Empty in a formula-only register such as `data/formulas.toml`.
    #[serde(default)]
    pub source: Vec<Source>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub book: Vec<Book>,
    /// Formula text for LaTeX priors (M8.11f), never read by prose synthesis
    /// or `build-lm`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub formulas: Vec<FormulaSource>,
}

/// A formula corpus: canonical LaTeX, one formula per line, built locally by
/// `scripts/m811f/fetch.sh` and `inkrec formula-corpus`, never committed.
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct FormulaSource {
    pub id: String,
    pub url: String,
    pub licence: String,
    pub licence_url: String,
    pub checked: String,
    pub training: bool,
    /// Artefacts built from it are distributed under CC BY-SA 4.0 (ADR 0022).
    pub share_alike: bool,
    pub path: String,
    pub sha256: String,
    pub formulas: usize,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub notes: String,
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub files: Option<Files>,
    #[serde(default, skip_serializing_if = "Prompts::is_empty")]
    pub train: Prompts,
    #[serde(default, skip_serializing_if = "Prompts::is_empty")]
    pub valid: Prompts,
    #[serde(default, skip_serializing_if = "Prompts::is_empty")]
    pub test: Prompts,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Files {
    pub words: List,
    pub lines: List,
}

/// One UTF-8 prompt per line, in train, validation and test order.
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct List {
    pub path: String,
    pub sha256: String,
    pub train: usize,
    pub valid: usize,
    pub test: usize,
}

impl List {
    pub fn encode(path: String, pools: [Vec<String>; 3]) -> (Self, String) {
        let [train, valid, test] = pools.each_ref().map(Vec::len);
        let mut content = String::new();
        for prompt in pools.into_iter().flatten() {
            content.extend(prompt.nfc());
            content.push('\n');
        }
        let sha256 = format!("{:x}", Sha256::digest(content.as_bytes()));
        (
            Self {
                path,
                sha256,
                train,
                valid,
                test,
            },
            content,
        )
    }

    fn load(
        &self,
        read: &impl Fn(&str) -> std::io::Result<String>,
    ) -> Result<[Vec<String>; 3], String> {
        let path = &self.path;
        if path.is_empty()
            || !Path::new(path)
                .components()
                .all(|c| matches!(c, Component::Normal(_)))
        {
            return Err(format!("{path}: expected a relative list path"));
        }
        let content = read(path).map_err(|e| format!("{path}: {e}"))?;
        if format!("{:x}", Sha256::digest(content.as_bytes())) != self.sha256 {
            return Err(format!("{path}: SHA-256 mismatch"));
        }
        if !content.ends_with('\n')
            || content.contains('\r')
            || content.starts_with('\u{feff}')
            || !is_nfc(&content)
        {
            return Err(format!(
                "{path}: expected NFC UTF-8 with LF line endings and a final newline"
            ));
        }
        let mut entries = content.lines().map(str::to_owned);
        let pools = [self.train, self.valid, self.test]
            .map(|n| entries.by_ref().take(n).collect::<Vec<_>>());
        if pools.each_ref().map(Vec::len) != [self.train, self.valid, self.test]
            || entries.next().is_some()
        {
            return Err(format!("{path}: wrong number of prompts"));
        }
        Ok(pools)
    }
}

#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Prompts {
    pub words: Vec<String>,
    pub lines: Vec<String>,
}

impl Prompts {
    fn is_empty(&self) -> bool {
        self.words.is_empty() && self.lines.is_empty()
    }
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

/// A recipe supplies curated prompts inline and requires no list files.
pub fn check(input: &str) -> Result<Texts, Vec<String>> {
    check_with(input, |_| {
        Err(std::io::Error::other("expected inline recipe prompts"))
    })
}

/// Resolve list paths relative to the register, independently of the working directory.
pub fn check_in(input: &str, directory: &Path) -> Result<Texts, Vec<String>> {
    check_with(input, |path| std::fs::read_to_string(directory.join(path)))
}

/// Use the same hash, format, licence and split checks for embedded and local lists.
pub fn check_with(
    input: &str,
    read: impl Fn(&str) -> std::io::Result<String>,
) -> Result<Texts, Vec<String>> {
    let mut texts: Texts = toml::from_str(input).map_err(|e| vec![e.to_string()])?;
    for source in &mut texts.source {
        if let Some(files) = source.files.take() {
            if source.splits().iter().any(|(_, p)| !p.is_empty()) {
                return Err(vec![format!(
                    "{}: cannot mix inline and file prompts",
                    source.id
                )]);
            }
            [source.train.words, source.valid.words, source.test.words] =
                files.words.load(&read).map_err(|e| vec![e])?;
            [source.train.lines, source.valid.lines, source.test.lines] =
                files.lines.load(&read).map_err(|e| vec![e])?;
        }
    }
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
    // A formula-only register (data/formulas.toml) has no prompt sources.
    if languages.len() != 2 && !(texts.source.is_empty() && !texts.formulas.is_empty()) {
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
    let mut formula_ids = HashSet::new();
    for f in &texts.formulas {
        let id = &f.id;
        if id.is_empty()
            || !id
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
            || !formula_ids.insert(id)
        {
            problems.push(format!("{id}: invalid or duplicate formula source id"));
        }
        evidence(id, &f.url, &f.licence_url, &f.checked, &mut problems);
        // ADR 0022: commercial use is required, share-alike is declared.
        let tokens: Vec<&str> = f
            .licence
            .split(|c: char| !c.is_ascii_alphanumeric())
            .collect();
        if tokens.contains(&"NC") || tokens.contains(&"ND") {
            problems.push(format!("{id}: non-commercial or no-derivatives licence"));
        }
        if tokens.contains(&"SA") != f.share_alike {
            problems.push(format!("{id}: share_alike must match the licence"));
        }
        if !f.training {
            problems.push(format!("{id}: a formula source is registered for training"));
        }
        if !f.path.starts_with("data/generated/formulas/")
            || f.sha256.len() != 64
            || !f.sha256.bytes().all(|c| c.is_ascii_hexdigit())
            || f.formulas == 0
        {
            problems.push(format!(
                "{id}: expected a data/generated/formulas/ path, a SHA-256 and a formula count"
            ));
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
    fn spelling_filter_matches_lowercased_unicode_letter_runs() {
        let excluded = HashSet::from(["hold"]);
        for prompt in ["Hold", "«HOLD!»", "a hold-up", "l’hold", "hold2"] {
            assert!(contains_spelling(prompt, &excluded));
        }
        for prompt in ["holding", "éhold", "holdé", "a line"] {
            assert!(!contains_spelling(prompt, &excluded));
        }
    }

    #[test]
    fn list_format_and_counts_are_checked_even_with_matching_hashes() {
        let (mut list, content) = List::encode(
            "texts/fr-words.txt".into(),
            [
                vec!["e\u{301}te\u{301}".into()],
                vec!["vent".into()],
                vec!["mer".into()],
            ],
        );
        assert_eq!(content, "été\nvent\nmer\n");
        assert_eq!(list.load(&|_| Ok(content.clone())).unwrap()[1], ["vent"]);
        for invalid in [
            "e\u{301}té\nvent\nmer\n",
            "été\nvent\nmer",
            "été\r\nvent\nmer\n",
            "été\nvent\n",
            "été\nvent\nmer\nciel\n",
        ] {
            list.sha256 = format!("{:x}", Sha256::digest(invalid.as_bytes()));
            assert!(list.load(&|_| Ok(invalid.into())).is_err());
        }
        list.path = "../outside.txt".into();
        assert!(list
            .load(&|_| panic!("must not read outside the list directory"))
            .is_err());
    }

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

    #[test]
    fn formula_registers_reject_nc_and_undeclared_share_alike() {
        let entry = r#"
[[formulas]]
id = "wiki"
url = "https://example.org/w"
licence = "CC BY-SA 4.0"
licence_url = "https://example.org/licence"
checked = "2026-12-19"
training = true
share_alike = true
path = "data/generated/formulas/wiki.txt"
sha256 = "0000000000000000000000000000000000000000000000000000000000000000"
formulas = 3
"#;
        let texts = check(entry).unwrap();
        assert_eq!(texts.formulas.len(), 1);
        for (from, to) in [
            ("share_alike = true", "share_alike = false"),
            ("CC BY-SA 4.0", "CC BY-NC-SA 4.0"),
            ("training = true", "training = false"),
            ("data/generated/formulas/", "data/raw/"),
            ("formulas = 3", "formulas = 0"),
            ("https://example.org/w", "http://example.org/w"),
        ] {
            assert!(check(&entry.replace(from, to)).is_err(), "{from}");
        }
        assert!(check(&format!("{entry}{entry}")).is_err(), "duplicate id");
    }
}
