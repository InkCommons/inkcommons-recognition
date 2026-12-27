//! Maths prompts for volunteer contributions (M8.14): the lists in
//! `data/prompts/math-v1.toml` (M8.11 test set), `math-v2.toml` (dev set) and
//! `math-v3.toml` (M8.11b test set), `math-v4.toml` (M8.11e held-out list,
//! each prompt with its own split, dev or test), the Evaluate page's own list
//! `math-eval-v1.toml` (split `eval-extra`, never test or dev), their checks
//! and the copies used by the capture and evaluate pages of the website. See
//! `docs/data/math-capture.md`.

use inkcommons_math::{latex, LabelGraph, Version};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::BTreeSet;

/// The list in this repository, embedded so that every tool reads the same
/// bytes.
pub const LIST: &str = include_str!("../../../data/prompts/math-v1.toml");

/// List version 2, the dev set: new formulas, none of them in version 1.
pub const LIST_V2: &str = include_str!("../../../data/prompts/math-v2.toml");

/// List version 3, the M8.11b test set: new formulas, none of them in versions
/// 1 and 2.
pub const LIST_V3: &str = include_str!("../../../data/prompts/math-v3.toml");

/// List version 4, the M8.11e held-out list: new formulas, none of them in
/// versions 1 to 3 or the Evaluate list. Each prompt has its own split: `dev`
/// prompts go to `valid`, `test` prompts to `test` (see [`Prompt::split`]).
pub const LIST_V4: &str = include_str!("../../../data/prompts/math-v4.toml");

/// List version 5, quantified sentences: the first list in maths vocabulary
/// v2 (∀ ∃ ∄ ∈ ∉ ⇒ ⇔ ¬). None of them is in versions 1 to 4 or the Evaluate
/// list. Each prompt has its own split, as in version 4.
pub const LIST_V5: &str = include_str!("../../../data/prompts/math-v5.toml");

/// List version 6, the M8.17 test list: general formulas in vocabulary v1,
/// a few with z. None of them is in versions 1 to 5 or the Evaluate list.
/// Every prompt is a test prompt, read once; tagged as in version 5.
pub const LIST_V6: &str = include_str!("../../../data/prompts/math-v6.toml");

/// List version 7, the M8.18d real dev list: 300 general formulas in
/// vocabulary v1, written in six parts of 50 (`i001` to `i050`, …). None of
/// them is in versions 1 to 6 or the Evaluate list. Every prompt is a dev
/// prompt, read once after training; tagged as in version 5.
pub const LIST_V7: &str = include_str!("../../../data/prompts/math-v7.toml");

/// The Evaluate page's list, version 1: formulas writers see while testing
/// the maths reader, so never a test or dev list. None of them is in lists 1
/// to 3.
pub const EVAL_LIST_V1: &str = include_str!("../../../data/prompts/math-eval-v1.toml");

/// Identifier of the Evaluate page's list in capture manifests.
pub const EVAL_LIST_ID: &str = "inkcommons-math-eval-prompts";

/// Split of the Evaluate page's sessions: kept apart, never used for model
/// selection or testing.
pub const EVAL_SPLIT: &str = "eval-extra";

/// Source of a list version.
pub fn source(version: u32) -> Option<&'static str> {
    match version {
        1 => Some(LIST),
        2 => Some(LIST_V2),
        3 => Some(LIST_V3),
        4 => Some(LIST_V4),
        5 => Some(LIST_V5),
        6 => Some(LIST_V6),
        7 => Some(LIST_V7),
        _ => None,
    }
}

/// The split of `inkcommons-volunteer-math` that sessions of a list version
/// belong to: versions 1 and 3 are held-out test sets, version 2 the dev set
/// (`valid`, the name of the dev split in this repository). Both test lists
/// share the `test` split; readers choose one with [`version_of`] (for
/// example `inkrec math-recognize --list 3`). Version 4 has a split per
/// prompt ([`Prompt::split`]); its value here, `test`, is the split of a
/// capture with any test prompt, as for multi-line captures. Versions 5 and
/// 6 are split per prompt in the same way (every prompt of version 6 is
/// `test`); so is version 7, whose prompts are all `dev`: its captures go
/// to `valid`.
pub fn split(version: u32) -> Option<&'static str> {
    match version {
        1 => Some("test"),
        2 => Some("valid"),
        3 => Some("test"),
        4 => Some("test"),
        5 => Some("test"),
        6 => Some("test"),
        7 => Some("valid"),
        _ => None,
    }
}

/// Source of a version of a list, by its manifest identifier.
pub fn source_in(list: &str, version: u32) -> Option<&'static str> {
    match (list, version) {
        (LIST_ID, _) => source(version),
        (EVAL_LIST_ID, 1) => Some(EVAL_LIST_V1),
        _ => None,
    }
}

/// The split of a version of a list: [`split`] for the capture lists,
/// [`EVAL_SPLIT`] for the Evaluate page's list.
pub fn split_in(list: &str, version: u32) -> Option<&'static str> {
    match (list, version) {
        (LIST_ID, _) => split(version),
        (EVAL_LIST_ID, 1) => Some(EVAL_SPLIT),
        _ => None,
    }
}

/// Short name of a list version, as in folder names: `math-v2`, `math-eval-v1`.
pub fn name_in(list: &str, version: u32) -> Option<String> {
    source_in(list, version)?;
    Some(match list {
        EVAL_LIST_ID => format!("math-eval-v{version}"),
        _ => format!("math-v{version}"),
    })
}

/// The licence of a list's prompts, as its TOML header states: the capture
/// lists math-v1 to math-v3 are part of this repository under MIT, list
/// math-v4 and the Evaluate page's list are CC0 1.0.
pub fn licence_in(list: &str, version: u32) -> Option<&'static str> {
    source_in(list, version)?;
    Some(match list {
        EVAL_LIST_ID => CC0,
        _ if version >= 4 => CC0,
        _ => "MIT",
    })
}

const CC0: &str = "CC0 1.0 (https://creativecommons.org/publicdomain/zero/1.0/)";

/// The maths vocabulary a list version was written for. Its formulas are
/// normalised under that version (ADR 0039): the capture lists math-v1 to
/// math-v4, the M8.17 test list math-v6, the M8.18d dev list math-v7 and the
/// Evaluate page's list are vocabulary v1; list 5 is v2.
pub fn vocabulary_in(list: &str, version: u32) -> Version {
    match (list, version) {
        (LIST_ID, 1..=4 | 6 | 7) | (EVAL_LIST_ID, 1) => Version::V1,
        _ => Version::V2,
    }
}

/// Every list of this repository, as `(identifier, version)`.
pub const LISTS: [(&str, u32); 8] = [
    (LIST_ID, 1),
    (LIST_ID, 2),
    (LIST_ID, 3),
    (LIST_ID, 4),
    (LIST_ID, 5),
    (LIST_ID, 6),
    (LIST_ID, 7),
    (EVAL_LIST_ID, 1),
];

/// The list of a prompt identifier, from its prefix.
pub fn list_of(id: &str) -> Option<(&'static str, u32)> {
    LISTS
        .into_iter()
        .find(|&(list, version)| prefix_in(list, version).is_some_and(|c| id.starts_with(c)))
}

fn prefix_in(list: &str, version: u32) -> Option<char> {
    match (list, version) {
        (LIST_ID, _) => prefix(version),
        (EVAL_LIST_ID, 1) => Some('e'),
        _ => None,
    }
}

/// A checked version of a list by its manifest identifier.
pub fn list_in(list: &str, version: u32) -> Option<Prompts> {
    source_in(list, version)
        .map(|text| parse(text).expect("the prompt lists are checked by the tests"))
}

/// Identifier prefix of each list version, so identifiers never collide.
fn prefix(version: u32) -> Option<char> {
    match version {
        1 => Some('m'),
        2 => Some('d'),
        3 => Some('t'),
        4 => Some('u'),
        5 => Some('g'),
        6 => Some('h'),
        7 => Some('i'),
        _ => None,
    }
}

/// The list version of a prompt identifier, from its prefix.
pub fn version_of(id: &str) -> Option<u32> {
    (1..=7).find(|&v| prefix(v).is_some_and(|c| id.starts_with(c)))
}

/// Identifier of the list in capture manifests.
pub const LIST_ID: &str = "inkcommons-math-prompts";

/// Topics, in the order the list covers them.
pub const TOPICS: &[&str] = &[
    "equation", "fraction", "power", "root", "sum", "integral", "limit", "function", "greek",
    "physics", "logic",
];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    /// The list identifier; capture lists leave it out.
    #[serde(default)]
    list: Option<String>,
    version: u32,
    prompt: Vec<Entry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    id: String,
    /// List version 4 only: `dev` or `test`.
    #[serde(default)]
    split: Option<String>,
    topic: String,
    /// List version 5 (the diagnostic list) only: category, writing-path
    /// step and vocabulary version.
    #[serde(default)]
    category: Option<String>,
    #[serde(default)]
    step: Option<u8>,
    #[serde(default)]
    vocabulary: Option<String>,
    latex: String,
}

/// Categories of the diagnostic list (version 5), each with the step of the
/// contributor's writing path it belongs to: 5 simple formulas, 6 structured
/// formulas, 7 mathematical sentences.
pub const CATEGORIES: &[(&str, u8)] = &[
    ("lookalikes", 5),
    ("exponents", 5),
    ("relations", 5),
    ("functions", 5),
    ("physics", 5),
    ("fractions-roots", 6),
    ("big-operators", 6),
    ("control", 6),
    ("logic", 7),
    ("vectors-sets", 7),
];

/// The diagnostic tags of a prompt of list version 5.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    /// One of [`CATEGORIES`].
    pub category: String,
    /// Writing-path step: 5, 6 or 7, fixed by the category.
    pub step: u8,
    /// `v1` when vocabulary v1 reads the formula, else `v2`.
    pub vocabulary: &'static str,
}

/// One prompt with its canonical reference.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Prompt {
    pub id: String,
    pub topic: String,
    /// LaTeX as written in the list, for display.
    pub latex: String,
    /// Canonical LaTeX of vocabulary v1: the reference of the written formula.
    pub canonical: String,
    /// Corpus split of the prompt's samples: the list's split for versions 1
    /// to 3 and the Evaluate list; for version 4 the prompt's own split, `dev`
    /// prompts `valid` and `test` prompts `test`.
    pub split: &'static str,
    /// List version 5 only: category, step and vocabulary.
    pub diagnostic: Option<Diagnostic>,
}

/// A checked prompt list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Prompts {
    /// Manifest identifier: [`LIST_ID`] or [`EVAL_LIST_ID`].
    pub list: &'static str,
    pub version: u32,
    pub prompts: Vec<Prompt>,
}

impl Prompts {
    pub fn get(&self, id: &str) -> Option<&Prompt> {
        self.prompts.iter().find(|p| p.id == id)
    }
}

/// Read and check a list: version 1 to 4, identifiers `m` (version 1), `d`
/// (version 2), `t` (version 3) or `u` (version 4) and two or more digits,
/// unique, known topics, a `split` of `dev` or `test` on every prompt of
/// version 4 and on no other, and LaTeX that parses into the subset of vocabulary v1
/// with a canonical form that differs between prompts.
pub fn parse(text: &str) -> Result<Prompts, Vec<String>> {
    let file: File = toml::from_str(text).map_err(|e| vec![e.to_string()])?;
    let mut errors = Vec::new();
    let list = match file.list.as_deref() {
        None | Some(LIST_ID) => LIST_ID,
        Some(EVAL_LIST_ID) => EVAL_LIST_ID,
        Some(other) => {
            errors.push(format!("unknown list {other}"));
            LIST_ID
        }
    };
    let initial = prefix_in(list, file.version).unwrap_or('m');
    if prefix_in(list, file.version).is_none() {
        errors.push(format!("unsupported list version {}", file.version));
    }
    if file.prompt.is_empty() {
        errors.push("no prompt".into());
    }
    let per_prompt = list == LIST_ID && file.version >= 4;
    let list_split = split_in(list, file.version).unwrap_or("test");
    let (mut ids, mut forms) = (BTreeSet::new(), BTreeSet::new());
    let mut prompts = Vec::new();
    for entry in file.prompt {
        let id = &entry.id;
        if !(id.len() >= 3
            && id.starts_with(initial)
            && id[1..].bytes().all(|b| b.is_ascii_digit()))
        {
            errors.push(format!("{id}: expected {initial} and digits"));
        }
        if !ids.insert(id.clone()) {
            errors.push(format!("{id}: duplicate id"));
        }
        if !TOPICS.contains(&entry.topic.as_str()) {
            errors.push(format!("{id}: unknown topic {}", entry.topic));
        }
        // Version 4 prompts carry their own split; earlier lists take the
        // list's split and must not name one.
        let split = match (per_prompt, entry.split.as_deref()) {
            (true, Some("dev")) => "valid",
            (true, Some("test")) => "test",
            (true, other) => {
                errors.push(format!("{id}: split must be dev or test, not {other:?}"));
                "test"
            }
            (false, None) => list_split,
            (false, Some(_)) => {
                errors.push(format!("{id}: only list version 4 has a split per prompt"));
                list_split
            }
        };
        // Version 5, the diagnostic list: category, step and vocabulary on
        // every prompt, checked; refused elsewhere.
        let tagged = list == LIST_ID && file.version >= 5;
        let diagnostic = match (tagged, &entry.category, entry.step, &entry.vocabulary) {
            (true, Some(category), Some(step), Some(vocabulary)) => {
                match CATEGORIES.iter().find(|(c, _)| c == category) {
                    None => errors.push(format!("{id}: unknown category {category}")),
                    Some((_, s)) if *s != step => {
                        errors.push(format!("{id}: {category} is step {s}, not {step}"))
                    }
                    _ => {}
                }
                let needed = if latex::normalize_version(&entry.latex, Version::V1).is_ok() {
                    "v1"
                } else {
                    "v2"
                };
                if vocabulary != needed {
                    errors.push(format!(
                        "{id}: vocabulary {vocabulary}, the formula needs {needed}"
                    ));
                }
                Some(Diagnostic {
                    category: category.clone(),
                    step,
                    vocabulary: needed,
                })
            }
            (true, ..) => {
                errors.push(format!("{id}: category, step and vocabulary are required"));
                None
            }
            (false, None, None, None) => None,
            (false, ..) => {
                errors.push(format!(
                    "{id}: only list version 5 has category, step and vocabulary"
                ));
                None
            }
        };
        match latex::normalize_version(&entry.latex, vocabulary_in(list, file.version)) {
            Ok(canonical) => {
                if !forms.insert(canonical.clone()) {
                    errors.push(format!("{id}: same formula as an earlier prompt"));
                }
                prompts.push(Prompt {
                    id: entry.id,
                    topic: entry.topic,
                    latex: entry.latex,
                    canonical,
                    split,
                    diagnostic,
                });
            }
            Err(e) => errors.push(format!("{id}: {e}")),
        }
    }
    if errors.is_empty() {
        Ok(Prompts {
            list,
            version: file.version,
            prompts,
        })
    } else {
        Err(errors)
    }
}

/// The checked list of this repository.
pub fn list() -> Prompts {
    parse(LIST).expect("data/prompts/math-v1.toml is checked by the tests")
}

/// A checked list of this repository by version.
pub fn list_version(version: u32) -> Option<Prompts> {
    source(version).map(|text| parse(text).expect("the prompt lists are checked by the tests"))
}

/// The site copy: a JavaScript module with the list identifier, version, the
/// SHA-256 of the TOML source and, per prompt, its id, topic, canonical
/// LaTeX and presentation MathML.
pub fn site_module(text: &str, sha256: &str) -> Result<String, Vec<String>> {
    let prompts = parse(text)?;
    let mut rows = Vec::new();
    for p in &prompts.prompts {
        let graph = LabelGraph::from_latex(&p.canonical).map_err(|e| vec![e.to_string()])?;
        let mathml = graph.mathml().map_err(|e| vec![e.to_string()])?;
        let mut row = json!({"id": p.id, "topic": p.topic, "latex": p.canonical, "mathml": mathml});
        // Version 4: the prompt's own split, as written in the list.
        if prompts.list == LIST_ID && prompts.version >= 4 {
            row["split"] = json!(if p.split == "valid" { "dev" } else { "test" });
        }
        // Version 5: the diagnostic tags, so the site can offer one step.
        if let Some(d) = &p.diagnostic {
            row["category"] = json!(d.category);
            row["step"] = json!(d.step);
            row["vocabulary"] = json!(d.vocabulary);
        }
        rows.push(row);
    }
    let list = json!({"list": prompts.list, "version": prompts.version, "sha256": sha256});
    let lines: Vec<String> = rows.iter().map(Value::to_string).collect();
    let name = name_in(prompts.list, prompts.version)
        .unwrap_or_else(|| format!("math-v{}", prompts.version));
    let licence = licence_in(prompts.list, prompts.version).unwrap_or("MIT");
    Ok(format!(
        "// Generated by `inkrec math-prompts` from data/prompts/{name}.toml in\n\
         // InkCommons/inkcommons-recognition. Do not edit by hand.\n\
         // Prompts: {licence}. Generator (inkrec): MIT.\n\
         export const list = {list};\n\
         export const prompts = [\n  {}\n];\n",
        lines.join(",\n  ")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_repository_list_is_valid_and_covers_every_topic() {
        let prompts = parse(LIST).unwrap_or_else(|e| panic!("{}", e.join("\n")));
        assert_eq!(prompts.prompts.len(), 40);
        for topic in TOPICS.iter().filter(|&&t| t != "logic") {
            assert!(prompts.prompts.iter().any(|p| p.topic == *topic), "{topic}");
        }
        let units = prompts.get("m40").unwrap();
        assert_eq!(
            units.canonical, r"g \approx 9 . 8 1 m / s ^ { 2 }",
            "the space before a unit is layout only"
        );
        assert_eq!(prompts.get("m24").unwrap().canonical, r"\int f ( x ) d x");
    }

    #[test]
    fn invalid_lists_are_rejected_with_every_error() {
        let bad = "version = 1\n\
            [[prompt]]\nid = \"m01\"\ntopic = \"equation\"\nlatex = \"x = 1\"\n\
            [[prompt]]\nid = \"m01\"\ntopic = \"poetry\"\nlatex = \"x=1\"\n\
            [[prompt]]\nid = \"q3\"\ntopic = \"root\"\nlatex = \"\\\\vec{x}\"\n";
        let errors = parse(bad).unwrap_err();
        assert!(
            errors.iter().any(|e| e.contains("duplicate id")),
            "{errors:?}"
        );
        assert!(errors.iter().any(|e| e.contains("unknown topic")));
        assert!(errors.iter().any(|e| e.contains("same formula")));
        assert!(errors.iter().any(|e| e.contains("q3: expected m")));
        assert!(errors
            .iter()
            .any(|e| e.starts_with("q3: ") && !e.contains("expected")));
        assert!(parse("version = 2\nprompt = []\n").is_err());
    }

    #[test]
    fn existing_lists_are_vocabulary_v1() {
        // List 5 is the first list of vocabulary v2.
        for (list, version) in LISTS.into_iter().filter(|&l| l != (LIST_ID, 5)) {
            assert_eq!(
                vocabulary_in(list, version),
                Version::V1,
                "{list} {version}"
            );
            // Their canonical forms are the same under v2: none has a prime
            // superscript, the only canonical change of v2. Lists 6 and 7
            // have some (g'(x), f'(x)) and are read with v1 readers only.
            if matches!((list, version), (LIST_ID, 6 | 7)) {
                continue;
            }
            for p in list_in(list, version).unwrap().prompts {
                assert_eq!(latex::normalize(&p.latex).unwrap(), p.canonical, "{}", p.id);
            }
        }
        assert_eq!(vocabulary_in(LIST_ID, 5), Version::V2);
    }

    #[test]
    fn list_two_is_new_and_covers_the_same_topics() {
        let one = parse(LIST).unwrap();
        let two = parse(LIST_V2).unwrap_or_else(|e| panic!("{}", e.join("\n")));
        assert_eq!(two.version, 2);
        assert_eq!(two.prompts.len(), 40);
        assert!(two.prompts.iter().all(|p| p.id.starts_with('d')));
        for topic in TOPICS.iter().filter(|&&t| t != "logic") {
            let count = |l: &Prompts| l.prompts.iter().filter(|p| p.topic == *topic).count();
            assert!(count(&two) > 0, "{topic}");
            assert!(count(&two).abs_diff(count(&one)) <= 1, "{topic}");
        }
        for p in &two.prompts {
            assert!(
                one.prompts.iter().all(|q| q.canonical != p.canonical),
                "{} repeats list 1",
                p.id
            );
        }
        assert_eq!(
            (
                split(1),
                split(2),
                split(3),
                split(4),
                split(5),
                split(6),
                split(7),
                split(8)
            ),
            (
                Some("test"),
                Some("valid"),
                Some("test"),
                Some("test"),
                Some("test"),
                Some("test"),
                Some("valid"),
                None
            )
        );
        // A list 2 id in a list 1 file, and the reverse, are refused.
        assert!(parse(&LIST.replacen("id = \"m01\"", "id = \"d01\"", 1)).is_err());
        assert!(parse(&LIST_V2.replacen("id = \"d01\"", "id = \"m01\"", 1)).is_err());
    }
    #[test]
    fn list_three_is_new_and_covers_the_same_topics_as_list_two() {
        let one = parse(LIST).unwrap();
        let two = parse(LIST_V2).unwrap();
        let three = parse(LIST_V3).unwrap_or_else(|e| panic!("{}", e.join("\n")));
        assert_eq!(three.version, 3);
        assert_eq!(three.prompts.len(), 40);
        assert!(three.prompts.iter().all(|p| p.id.starts_with('t')));
        for topic in TOPICS.iter().filter(|&&t| t != "logic") {
            let count = |l: &Prompts| l.prompts.iter().filter(|p| p.topic == *topic).count();
            assert_eq!(count(&three), count(&two), "{topic}");
        }
        for p in &three.prompts {
            assert!(
                [&one, &two]
                    .iter()
                    .all(|l| l.prompts.iter().all(|q| q.canonical != p.canonical)),
                "{} repeats list 1 or 2",
                p.id
            );
        }
        assert_eq!(
            ["m01", "d40", "t07", "u12", "x01"].map(version_of),
            [Some(1), Some(2), Some(3), Some(4), None]
        );
        assert!(parse(&LIST_V3.replacen("id = \"t01\"", "id = \"m01\"", 1)).is_err());
    }

    /// Whether a canonical form has a capital letter in the numerator or
    /// denominator of a fraction.
    fn capital_in_fraction(canonical: &str) -> bool {
        let t: Vec<&str> = canonical.split_whitespace().collect();
        (0..t.len()).filter(|&i| t[i] == r"\frac").any(|i| {
            let (mut depth, mut groups, mut j) = (0, 0, i + 1);
            while j < t.len() && groups < 2 {
                match t[j] {
                    "{" => depth += 1,
                    "}" => {
                        depth -= 1;
                        if depth == 0 {
                            groups += 1;
                        }
                    }
                    s if s.len() == 1 && s.as_bytes()[0].is_ascii_uppercase() => return true,
                    _ => {}
                }
                j += 1;
            }
            false
        })
    }

    #[test]
    fn list_five_is_the_tagged_diagnostic_list() {
        let five = parse(LIST_V5).unwrap_or_else(|e| panic!("{}", e.join("\n")));
        assert_eq!((five.list, five.version), (LIST_ID, 5));
        assert_eq!(five.prompts.len(), 59);
        let tags = |p: &Prompt| p.diagnostic.clone().expect("tagged");
        // g01 to g59 in writing order: steps 5, 6, then 7.
        let mut last_step = 5;
        for (i, p) in five.prompts.iter().enumerate() {
            assert_eq!(p.id, format!("g{:02}", i + 1));
            let d = tags(p);
            assert!(d.step >= last_step, "{} goes back to step {}", p.id, d.step);
            last_step = d.step;
        }
        // Every category in both splits, about a third dev; control a small
        // share; logic and vectors in vocabulary v2, the rest v1.
        for (category, _) in CATEGORIES {
            let n = |split: &str| {
                five.prompts
                    .iter()
                    .filter(|p| p.split == split && tags(p).category == *category)
                    .count()
            };
            assert!(n("valid") >= 1 && n("test") >= 2, "{category}");
        }
        let dev = five.prompts.iter().filter(|p| p.split == "valid").count();
        assert_eq!((dev, five.prompts.len() - dev), (21, 38));
        let control = five
            .prompts
            .iter()
            .filter(|p| tags(p).category == "control")
            .count();
        assert!(control * 100 <= 6 * five.prompts.len());
        for p in &five.prompts {
            let d = tags(p);
            let v2 = matches!(d.category.as_str(), "logic" | "vectors-sets");
            assert_eq!(d.vocabulary, if v2 { "v2" } else { "v1" }, "{}", p.id);
            for out in [r"\mathbb", r"\ell", r"\text", "*"] {
                assert!(!p.latex.contains(out), "{} writes {out}", p.id);
            }
        }
        // A wrong tag is refused.
        assert!(parse(&LIST_V5.replacen("vocabulary = \"v1\"", "vocabulary = \"v2\"", 1)).is_err());
        assert!(parse(&LIST_V5.replacen("step = 5", "step = 6", 1)).is_err());
        assert!(parse(&LIST_V5.replacen("category = \"lookalikes\"\n", "", 1)).is_err());
        assert!(parse(&LIST_V4.replacen("topic = ", "category = \"logic\"\ntopic = ", 1)).is_err());
        // No formula of list 5 is in any other list of this repository.
        let mut repeats = Vec::new();
        for (list, version) in LISTS.into_iter().filter(|&l| l != (LIST_ID, 5)) {
            let other = list_in(list, version).unwrap();
            for p in &five.prompts {
                if let Some(q) = other.prompts.iter().find(|q| q.canonical == p.canonical) {
                    repeats.push(format!("{} = {}", p.id, q.id));
                }
            }
        }
        assert!(repeats.is_empty(), "repeated formulas: {repeats:?}");
        assert_eq!(licence_in(LIST_ID, 5), Some(CC0));
        assert_eq!(name_in(LIST_ID, 5).as_deref(), Some("math-v5"));
        assert_eq!(list_of("g17"), Some((LIST_ID, 5)));
        assert_eq!(version_of("g01"), Some(5));
        let module = site_module(LIST_V5, "abc").unwrap();
        assert!(module.contains(r#""split":"dev""#) && module.contains(r#""split":"test""#));
        assert!(module.contains(r#""category":"logic""#) && module.contains(r#""step":7"#));
        assert!(module.contains(r#""vocabulary":"v2""#));
    }

    #[test]
    fn list_six_is_the_tagged_m8_17_test_list() {
        let six = parse(LIST_V6).unwrap_or_else(|e| panic!("{}", e.join("\n")));
        assert_eq!((six.list, six.version), (LIST_ID, 6));
        assert_eq!(six.prompts.len(), 40);
        assert_eq!(vocabulary_in(LIST_ID, 6), Version::V1);
        for (i, p) in six.prompts.iter().enumerate() {
            assert_eq!(p.id, format!("h{:02}", i + 1));
            // Every prompt is a test prompt, in vocabulary v1, outside
            // logic and vectors-sets.
            assert_eq!(p.split, "test", "{}", p.id);
            let d = p.diagnostic.clone().expect("tagged");
            assert_eq!(d.vocabulary, "v1", "{}", p.id);
            assert!(d.step <= 6, "{}", p.id);
        }
        // z is a minority: 7 formulas of 40, h01 to h07.
        let z: Vec<&str> = six
            .prompts
            .iter()
            .filter(|p| p.canonical.split(' ').any(|t| t == "z"))
            .map(|p| p.id.as_str())
            .collect();
        assert_eq!(z, ["h01", "h02", "h03", "h04", "h05", "h06", "h07"]);
        let control = six
            .prompts
            .iter()
            .filter(|p| p.diagnostic.as_ref().unwrap().category == "control")
            .count();
        assert!(control * 100 <= 6 * six.prompts.len());
        // No formula of list 6 is in any other list of this repository,
        // under either vocabulary's canonical form.
        let mut repeats = Vec::new();
        for (list, version) in LISTS.into_iter().filter(|&l| l != (LIST_ID, 6)) {
            let other = list_in(list, version).unwrap();
            for p in &six.prompts {
                let v2 = latex::normalize(&p.latex).unwrap();
                if let Some(q) = other.prompts.iter().find(|q| {
                    q.canonical == p.canonical
                        || q.canonical == v2
                        || latex::normalize(&q.latex).ok().as_deref() == Some(v2.as_str())
                }) {
                    repeats.push(format!("{} = {}", p.id, q.id));
                }
            }
        }
        assert!(repeats.is_empty(), "repeated formulas: {repeats:?}");
        assert_eq!(licence_in(LIST_ID, 6), Some(CC0));
        assert_eq!(name_in(LIST_ID, 6).as_deref(), Some("math-v6"));
        assert_eq!(list_of("h17"), Some((LIST_ID, 6)));
        assert_eq!(version_of("h01"), Some(6));
        let module = site_module(LIST_V6, "abc").unwrap();
        assert!(module.contains(r#""split":"test""#) && !module.contains(r#""split":"dev""#));
    }

    #[test]
    fn list_seven_is_the_m8_18d_dev_list_in_six_balanced_parts() {
        let seven = parse(LIST_V7).unwrap_or_else(|e| panic!("{}", e.join("\n")));
        assert_eq!((seven.list, seven.version), (LIST_ID, 7));
        assert_eq!(seven.prompts.len(), 300);
        assert_eq!(vocabulary_in(LIST_ID, 7), Version::V1);
        assert_eq!(split(7), Some("valid"));
        // The categories of the M8.18d pre-registration, each a multiple of
        // six, so that every part of 50 holds a sixth of each.
        let shares = [
            ("lookalikes", 48),
            ("exponents", 36),
            ("relations", 36),
            ("functions", 48),
            ("physics", 30),
            ("fractions-roots", 48),
            ("big-operators", 42),
            ("control", 12),
        ];
        for (i, p) in seven.prompts.iter().enumerate() {
            assert_eq!(p.id, format!("i{:03}", i + 1));
            assert_eq!(p.split, "valid", "{}", p.id);
            let d = p.diagnostic.clone().expect("tagged");
            assert_eq!(d.vocabulary, "v1", "{}", p.id);
            assert!(d.step <= 6, "{}", p.id);
        }
        for part in seven.prompts.chunks(50) {
            for (category, n) in shares {
                let k = part
                    .iter()
                    .filter(|p| p.diagnostic.as_ref().unwrap().category == category)
                    .count();
                assert_eq!(k * 6, n, "{category} in part from {}", part[0].id);
            }
            // Step 5 first, then step 6, within each part.
            let steps: Vec<u8> = part
                .iter()
                .map(|p| p.diagnostic.as_ref().unwrap().step)
                .collect();
            assert!(steps.windows(2).all(|w| w[0] <= w[1]), "{}", part[0].id);
        }
        // French school writing, one form per symbol: the slanted relations
        // only (never \leq or \geq), +\infty or -\infty (never a bare
        // \infty), × and never ·, e^{…} and never \exp, and one-letter units
        // written upright after a thin space (`\,\mathrm{s}`), never `~`.
        for p in &seven.prompts {
            let l = p.latex.as_str();
            assert!(!l.contains(r"\leq ") && !l.contains(r"\geq "), "{}", p.id);
            assert!(
                !l.contains(r"\cdot") && !l.contains(r"\exp") && !l.contains('~'),
                "{}",
                p.id
            );
            assert_eq!(
                l.matches(r"\infty").count(),
                l.matches(r"+\infty").count() + l.matches(r"-\infty").count(),
                "{}",
                p.id
            );
            for (i, _) in l.match_indices(r"\mathrm{") {
                let unit = &l[i + 8..];
                assert!(
                    unit.chars().nth(1) == Some('}'),
                    "{}: one-letter unit",
                    p.id
                );
                assert!(
                    l[..i].ends_with(r"\,") || l[..i].ends_with('/'),
                    "{}: thin space before a unit",
                    p.id
                );
            }
        }
        // No formula of list 7 is in any other list of this repository,
        // under either vocabulary's canonical form.
        let mut repeats = Vec::new();
        for (list, version) in LISTS.into_iter().filter(|&l| l != (LIST_ID, 7)) {
            let other = list_in(list, version).unwrap();
            for p in &seven.prompts {
                let v2 = latex::normalize(&p.latex).unwrap();
                if let Some(q) = other.prompts.iter().find(|q| {
                    q.canonical == p.canonical
                        || q.canonical == v2
                        || latex::normalize(&q.latex).ok().as_deref() == Some(v2.as_str())
                }) {
                    repeats.push(format!("{} = {}", p.id, q.id));
                }
            }
        }
        assert!(repeats.is_empty(), "repeated formulas: {repeats:?}");
        assert_eq!(licence_in(LIST_ID, 7), Some(CC0));
        assert_eq!(name_in(LIST_ID, 7).as_deref(), Some("math-v7"));
        assert_eq!(list_of("i123"), Some((LIST_ID, 7)));
        assert_eq!(version_of("i001"), Some(7));
        let module = site_module(LIST_V7, "abc").unwrap();
        assert!(module.contains(r#""split":"dev""#) && !module.contains(r#""split":"test""#));
    }

    #[test]
    fn list_four_is_new_has_a_split_per_prompt_and_covers_the_targets() {
        let four = parse(LIST_V4).unwrap_or_else(|e| panic!("{}", e.join("\n")));
        assert_eq!((four.list, four.version), (LIST_ID, 4));
        assert_eq!(four.prompts.len(), 60);
        assert!(four.prompts.iter().all(|p| p.id.starts_with('u')));
        // u01 to u20 are dev (valid), u21 to u60 test.
        for (i, p) in four.prompts.iter().enumerate() {
            assert_eq!(p.id, format!("u{:02}", i + 1));
            assert_eq!(p.split, if i < 20 { "valid" } else { "test" }, "{}", p.id);
        }
        // No formula of list 4 is in any other list of this repository.
        let mut repeats = Vec::new();
        for (list, version) in LISTS.into_iter().filter(|&l| l != (LIST_ID, 4)) {
            let other = list_in(list, version).unwrap();
            for p in &four.prompts {
                if let Some(q) = other.prompts.iter().find(|q| q.canonical == p.canonical) {
                    repeats.push(format!("{} = {}", p.id, q.id));
                }
            }
        }
        assert!(repeats.is_empty(), "repeated formulas: {repeats:?}");
        // The targeted categories, per split, at least (dev, test).
        let functions = [r"\sin", r"\cos", r"\tan", r"\ln", r"\log", r"\exp"];
        let greek = |c: &str| {
            c.split_whitespace().any(|s| {
                inkcommons_math::VOCABULARY
                    .iter()
                    .any(|y| y.latex == s && y.class == inkcommons_math::SymbolClass::Greek)
            })
        };
        let has = |c: &str, set: &[&str]| c.split_whitespace().any(|s| set.contains(&s));
        type Test<'a> = Box<dyn Fn(&str) -> bool + 'a>;
        let categories: [(&str, Test, usize, usize); 4] = [
            ("integral", Box::new(|c: &str| has(c, &[r"\int"])), 4, 8),
            (
                "function",
                Box::new(move |c: &str| has(c, &functions)),
                5,
                10,
            ),
            ("greek", Box::new(greek), 4, 8),
            ("capital in fraction", Box::new(capital_in_fraction), 3, 6),
        ];
        for (name, test, dev_min, test_min) in &categories {
            let count = |split: &str| {
                four.prompts
                    .iter()
                    .filter(|p| p.split == split && test(&p.canonical))
                    .count()
            };
            assert!(count("valid") >= *dev_min, "{name} dev {}", count("valid"));
            assert!(count("test") >= *test_min, "{name} test {}", count("test"));
        }
        for f in functions {
            assert!(
                four.prompts
                    .iter()
                    .any(|p| p.split == "test" && has(&p.canonical, &[f])),
                "{f} in test"
            );
        }
        assert!(capital_in_fraction(r"f = \frac { 1 } { T }"));
        assert!(!capital_in_fraction(r"T = \frac { 1 } { f }"));
        // A split is required in list 4 and refused in the others.
        assert!(parse(&LIST_V4.replacen("split = \"dev\"\n", "", 1)).is_err());
        assert!(parse(&LIST_V4.replacen("split = \"dev\"", "split = \"train\"", 1)).is_err());
        assert!(
            parse(&LIST_V3.replacen("id = \"t01\"\n", "id = \"t01\"\nsplit = \"dev\"\n", 1))
                .is_err()
        );
        assert_eq!(licence_in(LIST_ID, 4), Some(CC0));
        assert_eq!(name_in(LIST_ID, 4).as_deref(), Some("math-v4"));
        assert_eq!(list_of("u31"), Some((LIST_ID, 4)));
        // The site copy names each prompt's split; earlier lists' copies do not.
        let module = site_module(LIST_V4, "abc").unwrap();
        assert_eq!(module.matches(r#""split":"dev""#).count(), 20);
        assert_eq!(module.matches(r#""split":"test""#).count(), 40);
        assert!(module.contains("// Prompts: CC0 1.0"));
        assert!(!site_module(LIST_V3, "abc").unwrap().contains("\"split\""));
    }

    #[test]
    fn the_evaluate_list_is_new_and_goes_to_its_own_split() {
        let eval = parse(EVAL_LIST_V1).unwrap_or_else(|e| panic!("{}", e.join("\n")));
        assert_eq!((eval.list, eval.version), (EVAL_LIST_ID, 1));
        assert_eq!(eval.prompts.len(), 40);
        assert!(eval.prompts.iter().all(|p| p.id.starts_with('e')));
        // Logic is in vocabulary v2 only: the Evaluate list (v1) has none.
        for topic in TOPICS.iter().filter(|&&t| t != "logic") {
            assert!(eval.prompts.iter().any(|p| p.topic == *topic), "{topic}");
        }
        // Prompts seen on the Evaluate page never appear in a test or dev list.
        for version in 1..=5 {
            let other = list_version(version).unwrap();
            for p in &eval.prompts {
                assert!(
                    other.prompts.iter().all(|q| q.canonical != p.canonical),
                    "{} repeats list {version}",
                    p.id
                );
            }
        }
        assert_eq!(split_in(EVAL_LIST_ID, 1), Some(EVAL_SPLIT));
        assert_eq!(split_in(EVAL_LIST_ID, 2), None);
        assert_eq!(split_in(LIST_ID, 2), Some("valid"));
        assert_eq!(split_in("other", 1), None);
        assert_eq!(name_in(EVAL_LIST_ID, 1).as_deref(), Some("math-eval-v1"));
        assert_eq!(name_in(LIST_ID, 3).as_deref(), Some("math-v3"));
        assert_eq!(list_of("e07"), Some((EVAL_LIST_ID, 1)));
        assert_eq!(list_of("d07"), Some((LIST_ID, 2)));
        assert_eq!(version_of("e07"), None, "never read as a capture list");
        assert_eq!(
            list_in(EVAL_LIST_ID, 1)
                .unwrap()
                .get("e03")
                .unwrap()
                .canonical,
            r"2 y + 5 \leq 1 3"
        );
        // An evaluate id in a capture list, an unknown list, and the reverse.
        assert!(parse(&EVAL_LIST_V1.replacen("id = \"e01\"", "id = \"m01\"", 1)).is_err());
        assert!(parse(&EVAL_LIST_V1.replacen(
            "list = \"inkcommons-math-eval-prompts\"",
            "list = \"inkcommons-math-other\"",
            1
        ))
        .is_err());
        let module = site_module(EVAL_LIST_V1, "abc").unwrap();
        assert!(module.contains(r#""list":"inkcommons-math-eval-prompts""#));
        assert!(module.contains("data/prompts/math-eval-v1.toml"));
        // The prompts' own licence, then the generator's.
        assert!(module.contains(
            "// Prompts: CC0 1.0 (https://creativecommons.org/publicdomain/zero/1.0/). Generator (inkrec): MIT.\n"
        ));
    }

    #[test]
    fn the_site_module_carries_canonical_latex_and_mathml() {
        let module = site_module(LIST, "abc").unwrap();
        assert!(module.contains(r#""list":"inkcommons-math-prompts""#));
        assert!(module.contains(r#""sha256":"abc""#));
        assert!(module.contains("// Prompts: MIT. Generator (inkrec): MIT.\n"));
        assert!(module.contains(r#""latex":"E = m c ^ { 2 }""#));
        assert!(module.contains("<math xmlns=\\\"http://www.w3.org/1998/Math/MathML\\\">"));
        assert_eq!(module.matches("\"mathml\"").count(), 40);
    }
}
