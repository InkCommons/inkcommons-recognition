//! Truth of the synthetic document corpus written by `inksynth documents`
//! (ADR 0051, issue #388).
//!
//! A document truth is its own format, versioned apart from the page truth
//! (`page_corpus`), whose version 1 and fixed test split stay as they are.
//! It keeps the three stroke classes of page analysis (text, drawing,
//! maths) and the same partition rule: line words, drawing groups and
//! maths groups cover every stroke ordinal exactly once. On top it gives:
//!
//! - regions in reading order (heading, paragraph, list, display formula,
//!   system, table, margin note, diagram), each with its lines, formulas
//!   and drawings;
//! - a role per line (heading, paragraph, list item, table cell, margin
//!   note);
//! - formulas marked inline, displayed or as a braced system;
//! - drawing groups of their own kind for underlines, crossings-out,
//!   arrows, table rules and diagrams, with the words they touch;
//! - a fine kind per stroke (letter, mark, rule, arrow, brace, ...).
//!
//! [`DocumentTruth::page`] projects a document onto the page truth, so that
//! `inkrec page-score` scores page analysis on documents too.
use crate::page_corpus::{Class, DrawingTruth, Hint, LineTruth, Mark, MathTruth, PageTruth};
use serde::{Deserialize, Serialize};

/// Version of the document truth layout.
pub const DOCUMENT_TRUTH_VERSION: u32 = 1;

/// Region kinds, in the order the generator may use them.
pub const REGION_KINDS: [&str; 8] = [
    "heading",
    "paragraph",
    "list",
    "display-formula",
    "system",
    "table",
    "margin-note",
    "diagram",
];

/// Line roles.
pub const LINE_ROLES: [&str; 5] = [
    "heading",
    "paragraph",
    "list-item",
    "table-cell",
    "margin-note",
];

/// Drawing kinds of documents, beside the diagram kinds of the page corpus.
pub const MARKUP_KINDS: [&str; 4] = ["underline", "crossing-out", "arrow", "table-rules"];

/// Formula kinds.
pub const MATH_KINDS: [&str; 3] = ["inline", "display", "system"];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocumentLine {
    pub text: String,
    /// Left to right, each with its page ordinals in capture order.
    pub words: Vec<Vec<u32>>,
    pub role: String,
    pub region: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocumentMath {
    pub latex: String,
    pub strokes: Vec<u32>,
    /// `inline` (on a text line, after its words), `display` or `system`.
    pub kind: String,
    pub region: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocumentDrawing {
    /// A diagram kind of the page corpus, or one of [`MARKUP_KINDS`].
    pub kind: String,
    pub strokes: Vec<u32>,
    /// `[line, word]` of the words an underline or a crossing-out touches,
    /// or the line an arrow points at (word 0). Empty for diagrams.
    pub targets: Vec<[usize; 2]>,
    pub region: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Region {
    pub kind: String,
    /// Indices into `lines`, `math` and `drawings`.
    pub lines: Vec<usize>,
    pub math: Vec<usize>,
    pub drawings: Vec<usize>,
}

/// Who wrote the document.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocumentWriter {
    /// `engine` (a Cursive school hand) or `population` (a writer drawn
    /// from a population file of groups of at least 5 writers).
    pub source: String,
    /// The engine hand, or the school hand a population writer starts from.
    pub hand: String,
    /// The population group, for population writers.
    pub group: Option<usize>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocumentTruth {
    pub version: u32,
    pub id: String,
    pub split: String,
    pub seed: u64,
    pub writer: DocumentWriter,
    pub template: String,
    pub language: String,
    /// `plain`, or the id of a ruling of the notebook rulings catalogue.
    pub ruling: String,
    pub hint: Option<Hint>,
    /// The realism controls drawn for this document (slant drift, size
    /// drift, line wander, pressure, sampling rate, layout).
    pub knobs: serde_json::Value,
    /// Reading order.
    pub regions: Vec<Region>,
    pub lines: Vec<DocumentLine>,
    pub math: Vec<DocumentMath>,
    pub drawings: Vec<DocumentDrawing>,
    pub marks: Vec<Mark>,
    pub classes: Vec<Class>,
    /// Fine kind of each stroke: `letter`, `mark`, `maths`, `brace`,
    /// `underline`, `crossing-out`, `arrow`, `table-rules` or a diagram kind.
    pub kinds: Vec<String>,
    /// What each stroke writes, as in the page truth.
    pub written: Vec<String>,
}

impl DocumentTruth {
    /// The page truth of this document: same strokes, classes, lines,
    /// groups and marks, without regions, roles and kinds.
    pub fn page(&self) -> PageTruth {
        PageTruth {
            version: crate::page_corpus::TRUTH_VERSION,
            id: self.id.clone(),
            split: self.split.clone(),
            seed: self.seed,
            hand: self.writer_label(),
            template: self.template.clone(),
            language: self.language.clone(),
            ruling: self.ruling.clone(),
            hint: self.hint,
            lines: self
                .lines
                .iter()
                .map(|l| LineTruth {
                    text: l.text.clone(),
                    words: l.words.clone(),
                })
                .collect(),
            drawings: self
                .drawings
                .iter()
                .map(|d| DrawingTruth {
                    kind: d.kind.clone(),
                    strokes: d.strokes.clone(),
                })
                .collect(),
            math: self
                .math
                .iter()
                .map(|m| MathTruth {
                    latex: m.latex.clone(),
                    strokes: m.strokes.clone(),
                })
                .collect(),
            marks: self.marks.clone(),
            classes: self.classes.clone(),
            written: self.written.clone(),
        }
    }

    /// `hand` for engine writers, `population-<group>` for population ones.
    pub fn writer_label(&self) -> String {
        match self.writer.group {
            Some(g) if self.writer.source == "population" => format!("population-{g}"),
            _ => self.writer.hand.clone(),
        }
    }

    /// The page truth checks, then the document's own: one kind per stroke,
    /// known region kinds and line roles, every line, formula and drawing
    /// in exactly the region that lists it, targets inside the document,
    /// and stroke kinds that agree with the groups.
    pub fn validate(&self) -> Result<(), String> {
        if self.version != DOCUMENT_TRUTH_VERSION {
            return Err(format!(
                "{}: document truth version {}",
                self.id, self.version
            ));
        }
        self.page().validate()?;
        let n = self.classes.len();
        if self.kinds.len() != n {
            return Err(format!("{}: one kind per stroke expected", self.id));
        }
        let err = |what: String| Err(format!("{}: {what}", self.id));
        let mut owner = (
            vec![None; self.lines.len()],
            vec![None; self.math.len()],
            vec![None; self.drawings.len()],
        );
        for (r, region) in self.regions.iter().enumerate() {
            if !REGION_KINDS.contains(&region.kind.as_str()) {
                return err(format!("unknown region kind {:?}", region.kind));
            }
            for (list, slots) in [
                (&region.lines, &mut owner.0),
                (&region.math, &mut owner.1),
                (&region.drawings, &mut owner.2),
            ] {
                for &i in list {
                    let slot = slots
                        .get_mut(i)
                        .ok_or_else(|| format!("{}: region {r} lists {i} out of range", self.id))?;
                    if slot.replace(r).is_some() {
                        return err(format!("item {i} in two regions"));
                    }
                }
            }
        }
        for (i, l) in self.lines.iter().enumerate() {
            if !LINE_ROLES.contains(&l.role.as_str()) {
                return err(format!("line {i}: unknown role {:?}", l.role));
            }
            if owner.0[i] != Some(l.region) {
                return err(format!("line {i} is not in region {}", l.region));
            }
            for &s in l.words.iter().flatten() {
                if !matches!(self.kinds[s as usize].as_str(), "letter" | "mark") {
                    return err(format!(
                        "text stroke {s} of kind {}",
                        self.kinds[s as usize]
                    ));
                }
            }
        }
        for (i, m) in self.math.iter().enumerate() {
            if !MATH_KINDS.contains(&m.kind.as_str()) {
                return err(format!("formula {i}: unknown kind {:?}", m.kind));
            }
            if owner.1[i] != Some(m.region) {
                return err(format!("formula {i} is not in region {}", m.region));
            }
            for &s in &m.strokes {
                if !matches!(self.kinds[s as usize].as_str(), "maths" | "brace") {
                    return err(format!(
                        "maths stroke {s} of kind {}",
                        self.kinds[s as usize]
                    ));
                }
            }
        }
        for (i, d) in self.drawings.iter().enumerate() {
            if owner.2[i] != Some(d.region) {
                return err(format!("drawing {i} is not in region {}", d.region));
            }
            for &[line, word] in &d.targets {
                if self.lines.get(line).is_none_or(|l| word >= l.words.len()) {
                    return err(format!("drawing {i} targets [{line}, {word}]"));
                }
            }
            if MARKUP_KINDS.contains(&d.kind.as_str()) == d.targets.is_empty()
                && d.kind != "table-rules"
            {
                return err(format!("drawing {i} ({}) and its targets disagree", d.kind));
            }
            for &s in &d.strokes {
                if self.kinds[s as usize] != d.kind {
                    return err(format!(
                        "drawing stroke {s} of kind {}",
                        self.kinds[s as usize]
                    ));
                }
            }
        }
        if owner
            .0
            .iter()
            .chain(&owner.1)
            .chain(&owner.2)
            .any(Option::is_none)
        {
            return err("an item outside every region".into());
        }
        for m in &self.marks {
            if self.kinds[m.mark as usize] != "mark" {
                return err(format!(
                    "mark {} of kind {}",
                    m.mark, self.kinds[m.mark as usize]
                ));
            }
        }
        Ok(())
    }

    /// The text a reader should give for line `i`: its words, without the
    /// words a crossing-out strikes.
    pub fn reading(&self, i: usize) -> String {
        let struck: Vec<usize> = self
            .drawings
            .iter()
            .filter(|d| d.kind == "crossing-out")
            .flat_map(|d| d.targets.iter())
            .filter(|t| t[0] == i)
            .map(|t| t[1])
            .collect();
        self.lines[i]
            .text
            .split(' ')
            .enumerate()
            .filter(|(w, _)| !struck.contains(w))
            .map(|(_, w)| w)
            .collect::<Vec<_>>()
            .join(" ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tiny() -> DocumentTruth {
        DocumentTruth {
            version: DOCUMENT_TRUTH_VERSION,
            id: "t".into(),
            split: "train".into(),
            seed: 1,
            writer: DocumentWriter {
                source: "population".into(),
                hand: "traditionnelle".into(),
                group: Some(3),
            },
            template: "memo".into(),
            language: "fr".into(),
            ruling: "plain".into(),
            hint: None,
            knobs: serde_json::json!({}),
            regions: vec![
                Region {
                    kind: "paragraph".into(),
                    lines: vec![0],
                    math: vec![0],
                    drawings: vec![0],
                },
                Region {
                    kind: "system".into(),
                    lines: vec![],
                    math: vec![1],
                    drawings: vec![],
                },
            ],
            lines: vec![DocumentLine {
                text: "un mot".into(),
                words: vec![vec![0, 1], vec![2]],
                role: "paragraph".into(),
                region: 0,
            }],
            math: vec![
                DocumentMath {
                    latex: "x".into(),
                    strokes: vec![3],
                    kind: "inline".into(),
                    region: 0,
                },
                DocumentMath {
                    latex: "\\begin{cases} x=1 \\\\ y=2 \\end{cases}".into(),
                    strokes: vec![5, 6],
                    kind: "system".into(),
                    region: 1,
                },
            ],
            drawings: vec![DocumentDrawing {
                kind: "crossing-out".into(),
                strokes: vec![4],
                targets: vec![[0, 1]],
                region: 0,
            }],
            marks: vec![],
            classes: vec![
                Class::Text,
                Class::Text,
                Class::Text,
                Class::Maths,
                Class::Drawing,
                Class::Maths,
                Class::Maths,
            ],
            kinds: [
                "letter",
                "letter",
                "letter",
                "maths",
                "crossing-out",
                "brace",
                "maths",
            ]
            .map(String::from)
            .to_vec(),
            written: ["u", "n", "mot", "maths", "crossing-out", "brace", "maths"]
                .map(String::from)
                .to_vec(),
        }
    }

    #[test]
    fn a_valid_document_projects_onto_a_valid_page() {
        let t = tiny();
        t.validate().unwrap();
        let page = t.page();
        page.validate().unwrap();
        assert_eq!(page.hand, "population-3");
        assert_eq!(t.reading(0), "un");
        let json = serde_json::to_string(&t).unwrap();
        assert_eq!(serde_json::from_str::<DocumentTruth>(&json).unwrap(), t);
    }

    #[test]
    fn broken_documents_are_refused() {
        let mut t = tiny();
        t.regions[1].math.clear();
        assert!(t.validate().is_err(), "a formula outside every region");
        let mut t = tiny();
        t.kinds[3] = "letter".into();
        assert!(t.validate().is_err(), "a maths stroke of kind letter");
        let mut t = tiny();
        t.drawings[0].targets = vec![[0, 5]];
        assert!(t.validate().is_err(), "a target out of range");
        let mut t = tiny();
        t.lines[0].role = "caption".into();
        assert!(t.validate().is_err(), "an unknown role");
        let mut t = tiny();
        t.version = 2;
        assert!(t.validate().is_err());
    }
}
