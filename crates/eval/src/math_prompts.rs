//! Maths prompts for volunteer contributions (M8.14): the lists in
//! `data/prompts/math-v1.toml` (M8.11 test set), `math-v2.toml` (dev set) and
//! `math-v3.toml` (M8.11b test set), their
//! checks and the copy used by the capture
//! page of the website. See `docs/data/math-capture.md`.

use inkcommons_math::{latex, LabelGraph};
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

/// Source of a list version.
pub fn source(version: u32) -> Option<&'static str> {
    match version {
        1 => Some(LIST),
        2 => Some(LIST_V2),
        3 => Some(LIST_V3),
        _ => None,
    }
}

/// The split of `inkcommons-volunteer-math` that sessions of a list version
/// belong to: versions 1 and 3 are held-out test sets, version 2 the dev set
/// (`valid`, the name of the dev split in this repository). Both test lists
/// share the `test` split; readers choose one with [`version_of`] (for
/// example `inkrec math-recognize --list 3`).
pub fn split(version: u32) -> Option<&'static str> {
    match version {
        1 => Some("test"),
        2 => Some("valid"),
        3 => Some("test"),
        _ => None,
    }
}

/// Identifier prefix of each list version, so identifiers never collide.
fn prefix(version: u32) -> Option<char> {
    match version {
        1 => Some('m'),
        2 => Some('d'),
        3 => Some('t'),
        _ => None,
    }
}

/// The list version of a prompt identifier, from its prefix.
pub fn version_of(id: &str) -> Option<u32> {
    (1..=3).find(|&v| prefix(v).is_some_and(|c| id.starts_with(c)))
}

/// Identifier of the list in capture manifests.
pub const LIST_ID: &str = "inkcommons-math-prompts";

/// Topics, in the order the list covers them.
pub const TOPICS: &[&str] = &[
    "equation", "fraction", "power", "root", "sum", "integral", "limit", "function", "greek",
    "physics",
];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    version: u32,
    prompt: Vec<Entry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    id: String,
    topic: String,
    latex: String,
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
}

/// A checked prompt list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Prompts {
    pub version: u32,
    pub prompts: Vec<Prompt>,
}

impl Prompts {
    pub fn get(&self, id: &str) -> Option<&Prompt> {
        self.prompts.iter().find(|p| p.id == id)
    }
}

/// Read and check a list: version 1, 2 or 3, identifiers `m` (version 1), `d`
/// (version 2) or `t` (version 3) and two or more digits,
/// unique, known topics, and LaTeX that parses into the subset of vocabulary v1
/// with a canonical form that differs between prompts.
pub fn parse(text: &str) -> Result<Prompts, Vec<String>> {
    let file: File = toml::from_str(text).map_err(|e| vec![e.to_string()])?;
    let mut errors = Vec::new();
    let initial = prefix(file.version).unwrap_or('m');
    if prefix(file.version).is_none() {
        errors.push(format!("unsupported list version {}", file.version));
    }
    if file.prompt.is_empty() {
        errors.push("no prompt".into());
    }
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
        match latex::normalize(&entry.latex) {
            Ok(canonical) => {
                if !forms.insert(canonical.clone()) {
                    errors.push(format!("{id}: same formula as an earlier prompt"));
                }
                prompts.push(Prompt {
                    id: entry.id,
                    topic: entry.topic,
                    latex: entry.latex,
                    canonical,
                });
            }
            Err(e) => errors.push(format!("{id}: {e}")),
        }
    }
    if errors.is_empty() {
        Ok(Prompts {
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
        rows.push(json!({"id": p.id, "topic": p.topic, "latex": p.canonical, "mathml": mathml}));
    }
    let list = json!({"list": LIST_ID, "version": prompts.version, "sha256": sha256});
    let lines: Vec<String> = rows.iter().map(Value::to_string).collect();
    Ok(format!(
        "// Generated by `inkrec math-prompts` from data/prompts/math-v{}.toml in\n\
         // InkCommons/inkcommons-recognition (MIT). Do not edit by hand.\n\
         export const list = {list};\n\
         export const prompts = [\n  {}\n];\n",
        prompts.version,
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
        for topic in TOPICS {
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
    fn list_two_is_new_and_covers_the_same_topics() {
        let one = parse(LIST).unwrap();
        let two = parse(LIST_V2).unwrap_or_else(|e| panic!("{}", e.join("\n")));
        assert_eq!(two.version, 2);
        assert_eq!(two.prompts.len(), 40);
        assert!(two.prompts.iter().all(|p| p.id.starts_with('d')));
        for topic in TOPICS {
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
            (split(1), split(2), split(3), split(4)),
            (Some("test"), Some("valid"), Some("test"), None)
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
        for topic in TOPICS {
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
            ["m01", "d40", "t07", "x01"].map(version_of),
            [Some(1), Some(2), Some(3), None]
        );
        assert!(parse(&LIST_V3.replacen("id = \"t01\"", "id = \"m01\"", 1)).is_err());
    }

    #[test]
    fn the_site_module_carries_canonical_latex_and_mathml() {
        let module = site_module(LIST, "abc").unwrap();
        assert!(module.contains(r#""list":"inkcommons-math-prompts""#));
        assert!(module.contains(r#""sha256":"abc""#));
        assert!(module.contains(r#""latex":"E = m c ^ { 2 }""#));
        assert!(module.contains("<math xmlns=\\\"http://www.w3.org/1998/Math/MathML\\\">"));
        assert_eq!(module.matches("\"mathml\"").count(), 40);
    }
}
