//! Multi-line prompts for volunteer capture (M5.2c): the list in
//! `data/prompts/multiline-v1.toml`, its checks, the copy used by the
//! capture page of the website, and the escaping of multi-line truths in
//! `refs.tsv`. See `docs/data/multiline-capture.md`.
//!
//! A prompt is two to four lines written as shown, or one paragraph (`free`)
//! where the writer chooses the line breaks. The truth keeps the line breaks
//! (`\n` between lines); a free prompt is compared ignoring them.

use crate::text_prompts::{alphabet, ALPHABET};
use serde::Deserialize;
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};
use unicode_normalization::UnicodeNormalization;

/// Identifier of the list in capture manifests.
pub const LIST_ID: &str = "inkcommons-multiline-prompts";
/// The list of this repository, version 1.
pub const LIST: &str = include_str!("../../../data/prompts/multiline-v1.toml");
/// Languages of the page: a prompt is shown on the page of its language.
pub const LANGUAGES: [&str; 2] = ["fr", "en"];
/// Splits: `dev` for development, `test` read once on the maintainer's signal.
pub const SPLITS: [&str; 2] = ["dev", "test"];
/// Features a prompt may have.
pub const FEATURES: [&str; 7] = [
    "short",
    "long",
    "unequal",
    "close-lines",
    "digits",
    "indent",
    "free",
];
/// Longest line, in characters.
pub const MAX_LINE: usize = 56;
/// Longest free text, in characters.
pub const MAX_FREE: usize = 160;
/// Lines of a prompt written as shown.
pub const LINES: std::ops::RangeInclusive<usize> = 2..=4;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Source {
    list: String,
    version: u32,
    prompt: Vec<Entry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    id: String,
    language: String,
    split: String,
    features: Vec<String>,
    #[serde(default)]
    lines: Vec<String>,
    #[serde(default)]
    indent: Vec<usize>,
    text: Option<String>,
}

/// One prompt of the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Prompt {
    pub id: String,
    pub language: String,
    pub split: String,
    pub features: Vec<String>,
    /// The lines as shown; a free prompt has its paragraph as one line.
    pub lines: Vec<String>,
    /// Lines shown indented (0-based).
    pub indent: Vec<usize>,
    /// The writer chooses the line breaks.
    pub free: bool,
}

impl Prompt {
    /// The truth of a written prompt: its lines joined by `\n`, or the free
    /// paragraph.
    pub fn truth(&self) -> String {
        self.lines.join("\n")
    }

    /// The number of lines expected, unknown for a free prompt.
    pub fn expected_lines(&self) -> Option<usize> {
        (!self.free).then_some(self.lines.len())
    }
}

/// The checked list.
#[derive(Clone, Debug)]
pub struct Prompts {
    pub list: String,
    pub version: u32,
    pub prompts: Vec<Prompt>,
}

impl Prompts {
    pub fn get(&self, id: &str) -> Option<&Prompt> {
        self.prompts.iter().find(|p| p.id == id)
    }
}

/// The repository list, checked by the tests.
pub fn repository() -> Prompts {
    parse(LIST).expect("data/prompts/multiline-v1.toml is checked by the tests")
}

const DESCENDERS: &str = "gjpqy";
const ASCENDERS: &str = "bdfhklt";

/// Parse and check a list. Every problem is reported, one per line.
pub fn parse(text: &str) -> Result<Prompts, Vec<String>> {
    let source: Source = toml::from_str(text).map_err(|e| vec![e.to_string()])?;
    let allowed = alphabet(ALPHABET).map_err(|e| vec![e])?;
    let mut errors = Vec::new();
    if source.list != LIST_ID {
        errors.push(format!("list must be {LIST_ID:?}"));
    }
    if source.version == 0 {
        errors.push("version must be at least 1".into());
    }
    let mut ids = BTreeSet::new();
    let mut texts = BTreeSet::new();
    let mut prompts = Vec::new();
    for e in source.prompt {
        let id = e.id.clone();
        let mut err = |m: String| errors.push(format!("{id}: {m}"));
        let digits = e.id.strip_prefix('p').unwrap_or("");
        if digits.len() != 2 || !digits.bytes().all(|b| b.is_ascii_digit()) {
            err("id must be p and two digits".into());
        }
        if !ids.insert(e.id.clone()) {
            err("duplicate id".into());
        }
        if !LANGUAGES.contains(&e.language.as_str()) {
            err(format!("unknown language {:?}", e.language));
        }
        if !SPLITS.contains(&e.split.as_str()) {
            err(format!("unknown split {:?}", e.split));
        }
        let mut features = BTreeSet::new();
        for f in &e.features {
            if !FEATURES.contains(&f.as_str()) {
                err(format!("unknown feature {f:?}"));
            }
            if !features.insert(f.as_str()) {
                err(format!("feature {f:?} twice"));
            }
        }
        let free = features.contains("free");
        let lines = match (&e.text, free) {
            (Some(t), true) if e.lines.is_empty() && e.indent.is_empty() => vec![t.clone()],
            (None, false) => e.lines.clone(),
            _ => {
                err("a free prompt has `text` only; any other has `lines`".into());
                continue;
            }
        };
        let limit = if free { MAX_FREE } else { MAX_LINE };
        for line in &lines {
            let n = line.chars().count();
            if line.nfc().collect::<String>() != *line {
                err(format!("{line:?} is not NFC"));
            }
            if line.trim() != line || line.contains("  ") || line.is_empty() {
                err(format!("{line:?} is untrimmed, empty or has double spaces"));
            }
            if n > limit {
                err(format!("{line:?} is longer than {limit} characters"));
            }
            for c in line.chars().filter(|c| !allowed.contains(c)) {
                err(format!("{c:?} is outside the model alphabet"));
            }
        }
        if !free && !LINES.contains(&lines.len()) {
            err(format!("{} lines, expected 2 to 4", lines.len()));
        }
        // The features describe the prompt; check what can be checked.
        let lengths: Vec<usize> = lines.iter().map(|l| l.chars().count()).collect();
        let (shortest, longest) = (
            lengths.iter().copied().min().unwrap_or(0),
            lengths.iter().copied().max().unwrap_or(0),
        );
        let checks: [(&str, bool, &str); 6] = [
            (
                "short",
                longest <= 22,
                "short lines have at most 22 characters",
            ),
            (
                "long",
                shortest >= 38,
                "long lines have at least 38 characters",
            ),
            (
                "unequal",
                longest >= 3 * shortest.max(1),
                "unequal lines differ at least threefold",
            ),
            (
                "close-lines",
                lines.windows(2).any(|w| {
                    w[0].chars().any(|c| DESCENDERS.contains(c))
                        && w[1].chars().any(|c| ASCENDERS.contains(c))
                }),
                "close lines put descenders over ascenders",
            ),
            (
                "digits",
                lines.iter().any(|l| l.chars().any(|c| c.is_ascii_digit()))
                    && lines
                        .iter()
                        .any(|l| l.chars().any(|c| c.is_ascii_punctuation())),
                "digits prompts have digits and punctuation",
            ),
            (
                "indent",
                !e.indent.is_empty(),
                "indent prompts list indented lines",
            ),
        ];
        for (name, holds, rule) in checks {
            if features.contains(name) && !holds {
                err(rule.into());
            }
        }
        if !e.indent.is_empty() && !features.contains("indent") {
            err("indented lines need the indent feature".into());
        }
        if e.indent.iter().any(|&i| i >= lines.len()) || e.indent.windows(2).any(|w| w[0] >= w[1]) {
            err("indent lists distinct line indices in order".into());
        }
        let truth = lines.join("\n");
        if !texts.insert(truth) {
            err("the same text twice".into());
        }
        prompts.push(Prompt {
            id: e.id,
            language: e.language,
            split: e.split,
            features: e.features,
            lines,
            indent: e.indent,
            free,
        });
    }
    // Each language and split has the same mix: 2, 3 and 4 lines, a free
    // prompt and every feature, and the two splits have the same size.
    let mut sizes = BTreeMap::new();
    for language in LANGUAGES {
        for split in SPLITS {
            let group: Vec<&Prompt> = prompts
                .iter()
                .filter(|p| p.language == language && p.split == split)
                .collect();
            sizes.insert((language, split), group.len());
            for n in LINES {
                if !group.iter().any(|p| p.expected_lines() == Some(n)) {
                    errors.push(format!("{language} {split}: no prompt of {n} lines"));
                }
            }
            for f in FEATURES {
                if !group.iter().any(|p| p.features.iter().any(|g| g == f)) {
                    errors.push(format!("{language} {split}: no {f} prompt"));
                }
            }
        }
        if sizes[&(language, "dev")] != sizes[&(language, "test")] {
            errors.push(format!("{language}: dev and test differ in size"));
        }
    }
    if errors.is_empty() {
        Ok(Prompts {
            list: source.list,
            version: source.version,
            prompts,
        })
    } else {
        Err(errors)
    }
}

/// The website's copy: the list's identifier, version and SHA-256, then
/// every prompt with its lines, indent and the truth the capture writes.
pub fn site_module(text: &str, sha256: &str) -> Result<String, Vec<String>> {
    let prompts = parse(text)?;
    let rows: Vec<String> = prompts
        .prompts
        .iter()
        .map(|p| {
            json!({
                "id": p.id, "language": p.language, "split": p.split, "features": p.features,
                "lines": p.lines, "indent": p.indent, "free": p.free, "truth": p.truth(),
            })
            .to_string()
        })
        .collect();
    let list = json!({"list": prompts.list, "version": prompts.version, "sha256": sha256});
    Ok(format!(
        "// Generated by `inkrec multiline-prompts` from data/prompts/multiline-v{}.toml in\n\
         // InkCommons/inkcommons-recognition. Do not edit by hand.\n\
         // Prompts: CC0 1.0 (https://creativecommons.org/publicdomain/zero/1.0/). Generator (inkrec): MIT.\n\
         export const list = {list};\n\
         export const prompts = [\n  {}\n];\n",
        prompts.version,
        rows.join(",\n  ")
    ))
}

/// A multi-line text in one `refs.tsv` field: `\` as `\\`, a line break as
/// `\n` and a tab as `\t`.
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

/// The inverse of [`escape`]. Any other escape is an error.
pub fn unescape(field: &str) -> Result<String, String> {
    let mut out = String::with_capacity(field.len());
    let mut chars = field.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('\\') => out.push('\\'),
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            other => {
                return Err(format!(
                    "unknown escape \\{}",
                    other.map(String::from).unwrap_or_default()
                ))
            }
        }
    }
    Ok(out)
}

/// The optional `strokeLines` of a capture sample: one list of stroke
/// indices per truth line, covering each of the `strokes` strokes exactly
/// once (docs/data/multiline-capture.md).
pub fn stroke_lines(
    value: &serde_json::Value,
    truth_lines: usize,
    strokes: usize,
) -> Result<Vec<Vec<u32>>, String> {
    let lines: Vec<Vec<u32>> = value
        .as_array()
        .filter(|a| a.len() == truth_lines)
        .and_then(|a| {
            a.iter()
                .map(|line| {
                    line.as_array()?
                        .iter()
                        .map(|s| s.as_u64().and_then(|s| u32::try_from(s).ok()))
                        .collect::<Option<Vec<u32>>>()
                })
                .collect::<Option<Vec<_>>>()
        })
        .ok_or("strokeLines: one list of stroke indices per truth line")?;
    let mut seen = vec![false; strokes];
    for &s in lines.iter().flatten() {
        match seen.get_mut(s as usize) {
            Some(slot) if !*slot => *slot = true,
            _ => return Err("strokeLines: a stroke is out of range or listed twice".into()),
        }
    }
    if seen.contains(&false) {
        return Err("strokeLines: every stroke belongs to one line".into());
    }
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_repository_list_is_valid_and_balanced() {
        let prompts = parse(LIST).unwrap_or_else(|e| panic!("{}", e.join("\n")));
        assert_eq!(prompts.prompts.len(), 32);
        for language in LANGUAGES {
            for split in SPLITS {
                let n = prompts
                    .prompts
                    .iter()
                    .filter(|p| p.language == language && p.split == split)
                    .count();
                assert_eq!(n, 8, "{language} {split}");
            }
        }
        let p06 = prompts.get("p06").unwrap();
        assert_eq!(
            p06.truth(),
            "Chère Juliette,\nje t'écris de la plage.\nÀ bientôt."
        );
        assert_eq!(p06.expected_lines(), Some(3));
        assert_eq!(p06.indent, [1]);
        let free = prompts.get("p08").unwrap();
        assert!(free.free);
        assert_eq!(free.expected_lines(), None);
        assert!(!free.truth().contains('\n'));
    }

    #[test]
    fn every_rule_is_enforced() {
        let base = LIST.replace(
            "lines = [\"Le jardin dort.\", \"La pluie tombe.\"]",
            "LINES",
        );
        let with = |lines: &str| base.replace("LINES", lines);
        let fails = |text: String, needle: &str| {
            let errors = parse(&text).unwrap_err().join("\n");
            assert!(errors.contains(needle), "{needle}: {errors}");
        };
        fails(
            with("lines = [\"Le jardin dort.\"]"),
            "1 lines, expected 2 to 4",
        );
        fails(
            with("lines = [\"Le jardin  dort.\", \"La pluie tombe.\"]"),
            "double spaces",
        );
        fails(
            with("lines = [\"Le jardin dort.\", \"La pluie tombe. @\"]"),
            "outside the model alphabet",
        );
        fails(
            with("lines = [\"Le jardin dort longtemps sous la neige.\", \"La pluie tombe.\"]"),
            "short lines",
        );
        fails(
            with("lines = [\"Le jardin dort.\", \"La pluie tombe.\"]\ntext = \"x\""),
            "free prompt has `text` only",
        );
        fails(LIST.replace("id = \"p02\"", "id = \"p01\""), "duplicate id");
        fails(
            base.replace(
                "LINES",
                "lines = [\"Le jardin dort.\", \"La pluie tombe.\"]",
            )
            .replace(
                "split = \"test\"\nfeatures = [\"free\"]",
                "split = \"dev\"\nfeatures = [\"free\"]",
            ),
            "dev and test differ in size",
        );
        fails(
            LIST.replace("indent = [1]\n", "indent = [3]\n"),
            "indent lists distinct line indices",
        );
        fails(
            LIST.replace(
                "lines = [\"Gaspard plie ses pages grises,\", \"Hélène lit dans le bureau.\"]",
                "lines = [\"Hélène lit dans le bureau.\", \"Gaspard plie ses pages grises,\"]",
            ),
            "close lines",
        );
    }

    #[test]
    fn the_site_module_carries_the_truths_and_the_hash() {
        let module = site_module(LIST, "abc").unwrap();
        assert!(module.contains(r#"export const list = {"list":"inkcommons-multiline-prompts","sha256":"abc","version":1};"#));
        assert!(module.contains(r#""truth":"Le jardin dort.\nLa pluie tombe.""#));
        assert!(module.contains("Prompts: CC0 1.0"));
    }

    #[test]
    fn stroke_lines_cover_every_stroke_once_with_one_entry_per_line() {
        assert_eq!(
            stroke_lines(&json!([[0, 2], [1, 3]]), 2, 4).unwrap(),
            vec![vec![0, 2], vec![1, 3]]
        );
        for bad in [
            json!([[0, 1, 2, 3]]),
            json!([[0, 1], [2]]),
            json!([[0, 1], [1, 2, 3]]),
            json!([[0, 1], [2, 4]]),
            json!([[0, 1], [2, -3]]),
            json!([[0, 1], "2,3"]),
            json!({"0": [0]}),
        ] {
            assert!(stroke_lines(&bad, 2, 4).is_err(), "{bad}");
        }
    }

    #[test]
    fn truths_round_trip_through_refs_escaping() {
        for text in ["a\nb", "x\\n", "tab\there", "plain"] {
            assert_eq!(unescape(&escape(text)).unwrap(), text);
            assert!(!escape(text).contains(['\n', '\t']));
        }
        assert!(unescape("bad\\x").is_err());
        assert!(unescape("end\\").is_err());
    }
}
