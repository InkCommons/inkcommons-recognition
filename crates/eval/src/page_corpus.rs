//! Truth of the synthetic page corpus written by `inksynth pages`, and page
//! analysis scores against it (`inkrec page-score`).
//!
//! Every page is one InkML file with a truth JSON file next to it. The truth
//! gives each stroke ordinal one class (text, drawing or maths), the text
//! lines with their words, the drawing and maths groups, and every
//! supplementary mark with the stroke of its host letter. Scores are counted
//! per page, since stroke ordinals restart at zero, then pooled.
use crate::page::{score_groups, Counts};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Version of the truth file layout.
pub const TRUTH_VERSION: u32 = 1;

/// Stroke classes of the truth, in confusion matrix order. Predictions have
/// a fourth column, unresolved (an abstention).
pub const CLASSES: [Class; 3] = [Class::Text, Class::Drawing, Class::Maths];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Class {
    Text,
    Drawing,
    Maths,
}

impl Class {
    pub fn index(self) -> usize {
        self as usize
    }

    pub fn name(self) -> &'static str {
        ["text", "drawing", "maths"][self.index()]
    }
}

/// The main baselines the host passes to page analysis: vertical distance
/// between baselines at fixed x, the baseline through `origin`, and dy/dx.
/// Kept separate from the analyser's own ruling type, so that truth files
/// stay readable when that type grows.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hint {
    pub origin: [f32; 2],
    pub slope: f32,
    pub spacing: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LineTruth {
    pub text: String,
    /// Left to right, each with its page ordinals in capture order.
    pub words: Vec<Vec<u32>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MathTruth {
    pub latex: String,
    pub strokes: Vec<u32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DrawingTruth {
    pub kind: String,
    pub strokes: Vec<u32>,
}

/// A supplementary stroke (accent, dot, t bar) and the first stroke of its
/// letter. `delayed` marks are written after the next line, or at the end of
/// the page for the last line.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mark {
    pub mark: u32,
    pub host: u32,
    pub delayed: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PageTruth {
    pub version: u32,
    pub id: String,
    pub split: String,
    pub seed: u64,
    pub hand: String,
    pub template: String,
    pub language: String,
    /// `plain`, or the id of a ruling of the notebook rulings catalogue
    /// (`schema/ruling-ids.json`).
    pub ruling: String,
    /// The baselines given to page analysis. None on plain paper.
    pub hint: Option<Hint>,
    pub lines: Vec<LineTruth>,
    pub drawings: Vec<DrawingTruth>,
    pub math: Vec<MathTruth>,
    pub marks: Vec<Mark>,
    /// One class per stroke ordinal.
    pub classes: Vec<Class>,
    /// What each stroke writes: its letters for text, `maths` for a
    /// formula stroke, the diagram kind for a drawing stroke.
    pub written: Vec<String>,
}

impl PageTruth {
    /// Check that the groups partition the strokes, agree with the classes,
    /// and that each mark shares a word with its host.
    pub fn validate(&self) -> Result<(), String> {
        let n = self.classes.len();
        if self.written.len() != n {
            return Err(format!(
                "{}: one written entry per stroke expected",
                self.id
            ));
        }
        let mut seen = vec![None; n];
        let mut put = |id: u32, class: Class| -> Result<(), String> {
            let slot = seen
                .get_mut(id as usize)
                .ok_or_else(|| format!("{}: stroke {id} out of range", self.id))?;
            if slot.replace(class).is_some() {
                return Err(format!("{}: stroke {id} in two groups", self.id));
            }
            Ok(())
        };
        for line in &self.lines {
            for &id in line.words.iter().flatten() {
                put(id, Class::Text)?;
            }
        }
        for d in &self.drawings {
            for &id in &d.strokes {
                put(id, Class::Drawing)?;
            }
        }
        for m in &self.math {
            for &id in &m.strokes {
                put(id, Class::Maths)?;
            }
        }
        for (i, (s, c)) in seen.iter().zip(&self.classes).enumerate() {
            if *s != Some(*c) {
                return Err(format!(
                    "{}: stroke {i} class disagrees with groups",
                    self.id
                ));
            }
        }
        let words = self.words();
        score_groups(&words, &words, &self.mark_pairs(false))
            .map_err(|e| format!("{}: {e}", self.id))?;
        Ok(())
    }

    pub fn words(&self) -> Vec<Vec<u32>> {
        self.lines.iter().flat_map(|l| l.words.clone()).collect()
    }

    pub fn line_groups(&self) -> Vec<Vec<u32>> {
        self.lines
            .iter()
            .map(|l| {
                let mut s = l.words.concat();
                s.sort_unstable();
                s
            })
            .collect()
    }

    /// `[mark, host]` pairs, of delayed marks only or of every mark.
    pub fn mark_pairs(&self, delayed_only: bool) -> Vec<[u32; 2]> {
        self.marks
            .iter()
            .filter(|m| m.delayed || !delayed_only)
            .map(|m| [m.mark, m.host])
            .collect()
    }
}

/// The layout proposed by page analysis, as plain groups.
#[derive(Clone, Debug, Default)]
pub struct Proposal {
    pub lines: Vec<Vec<u32>>,
    pub words: Vec<Vec<u32>>,
    pub drawings: Vec<Vec<u32>>,
    pub math: Vec<Vec<u32>>,
    pub unresolved: Vec<u32>,
    pub overflow: bool,
}

/// Pooled counts of one kind of group.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct GroupTally {
    pub reference: u64,
    pub predicted: u64,
    pub exact: u64,
    pub iou_half: u64,
    pub pairs_reference: u64,
    pub pairs_predicted: u64,
    pub pairs_matched: u64,
}

fn f1(matched: u64, reference: u64, predicted: u64) -> Option<f64> {
    Counts {
        matched,
        reference,
        predicted,
    }
    .f1()
}

impl GroupTally {
    fn add(&mut self, reference: &[Vec<u32>], predicted: &[Vec<u32>]) -> Result<(), String> {
        let g = score_groups(reference, predicted, &[]).map_err(str::to_owned)?;
        self.reference += g.exact.reference;
        self.predicted += g.exact.predicted;
        self.exact += g.exact.matched;
        self.iou_half += g.iou_half.matched;
        self.pairs_reference += g.pairs.reference;
        self.pairs_predicted += g.pairs.predicted;
        self.pairs_matched += g.pairs.matched;
        Ok(())
    }

    pub fn exact_f1(&self) -> Option<f64> {
        f1(self.exact, self.reference, self.predicted)
    }

    pub fn iou_f1(&self) -> Option<f64> {
        f1(self.iou_half, self.reference, self.predicted)
    }

    pub fn pair_f1(&self) -> Option<f64> {
        f1(
            self.pairs_matched,
            self.pairs_reference,
            self.pairs_predicted,
        )
    }

    /// Reference pairs the proposal separates.
    pub fn splits(&self) -> u64 {
        self.pairs_reference - self.pairs_matched
    }

    /// Proposed pairs the reference separates.
    pub fn merges(&self) -> u64 {
        self.pairs_predicted - self.pairs_matched
    }
}

/// Marks kept with their host in one word, and in one line.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct MarkTally {
    pub marks: u64,
    pub in_word: u64,
    pub in_line: u64,
}

/// Pooled scores of a set of pages.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Tally {
    pub pages: u64,
    pub strokes: u64,
    /// Rows: truth class. Columns: predicted text, drawing, maths, unresolved.
    pub confusion: [[u64; 4]; 3],
    pub lines: GroupTally,
    pub words: GroupTally,
    pub drawings: GroupTally,
    pub math: GroupTally,
    pub delayed_marks: MarkTally,
    pub all_marks: MarkTally,
    pub overflow_pages: u64,
}

/// Precision, recall and F1 of one class.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct ClassScore {
    pub precision: Option<f64>,
    pub recall: Option<f64>,
    pub f1: Option<f64>,
}

fn ratio(a: u64, b: u64) -> Option<f64> {
    (b > 0).then_some(a as f64 / b as f64)
}

impl Tally {
    /// Score one page. Empty traces are left out of class counts.
    pub fn add(
        &mut self,
        truth: &PageTruth,
        guess: &Proposal,
        empty: &[bool],
    ) -> Result<(), String> {
        if empty.len() != truth.classes.len() {
            return Err(format!("{}: stroke count differs from the truth", truth.id));
        }
        let mut predicted = vec![3usize; empty.len()];
        for (column, groups) in [&guess.lines, &guess.drawings, &guess.math]
            .into_iter()
            .enumerate()
        {
            for &id in groups.iter().flatten() {
                let slot = predicted
                    .get_mut(id as usize)
                    .ok_or_else(|| format!("{}: predicted stroke {id} out of range", truth.id))?;
                *slot = column;
            }
        }
        for ((class, column), empty) in truth.classes.iter().zip(predicted).zip(empty) {
            if !empty {
                self.confusion[class.index()][column] += 1;
                self.strokes += 1;
            }
        }
        self.lines.add(&truth.line_groups(), &guess.lines)?;
        self.words.add(&truth.words(), &guess.words)?;
        let drawings: Vec<_> = truth.drawings.iter().map(|d| d.strokes.clone()).collect();
        self.drawings.add(&drawings, &guess.drawings)?;
        let math: Vec<_> = truth.math.iter().map(|m| m.strokes.clone()).collect();
        self.math.add(&math, &guess.math)?;
        for (tally, delayed) in [
            (&mut self.delayed_marks, true),
            (&mut self.all_marks, false),
        ] {
            let pairs = truth.mark_pairs(delayed);
            let w = score_groups(&truth.words(), &guess.words, &pairs).map_err(str::to_owned)?;
            let l =
                score_groups(&truth.line_groups(), &guess.lines, &pairs).map_err(str::to_owned)?;
            tally.marks += pairs.len() as u64;
            tally.in_word += w.attached as u64;
            tally.in_line += l.attached as u64;
        }
        self.pages += 1;
        self.overflow_pages += u64::from(guess.overflow);
        Ok(())
    }

    pub fn merge(&mut self, other: &Tally) {
        self.pages += other.pages;
        self.strokes += other.strokes;
        for (a, b) in self.confusion.iter_mut().zip(&other.confusion) {
            for (x, y) in a.iter_mut().zip(b) {
                *x += y;
            }
        }
        for (a, b) in [
            (&mut self.lines, &other.lines),
            (&mut self.words, &other.words),
            (&mut self.drawings, &other.drawings),
            (&mut self.math, &other.math),
        ] {
            a.reference += b.reference;
            a.predicted += b.predicted;
            a.exact += b.exact;
            a.iou_half += b.iou_half;
            a.pairs_reference += b.pairs_reference;
            a.pairs_predicted += b.pairs_predicted;
            a.pairs_matched += b.pairs_matched;
        }
        for (a, b) in [
            (&mut self.delayed_marks, &other.delayed_marks),
            (&mut self.all_marks, &other.all_marks),
        ] {
            a.marks += b.marks;
            a.in_word += b.in_word;
            a.in_line += b.in_line;
        }
        self.overflow_pages += other.overflow_pages;
    }

    pub fn class(&self, class: Class) -> ClassScore {
        let c = class.index();
        let tp = self.confusion[c][c];
        let predicted: u64 = self.confusion.iter().map(|row| row[c]).sum();
        let reference: u64 = self.confusion[c].iter().sum();
        let precision = ratio(tp, predicted);
        let recall = ratio(tp, reference);
        ClassScore {
            precision,
            recall,
            f1: f1(tp, reference, predicted),
        }
    }

    /// Mean F1 over the classes present in the reference. A class never
    /// predicted has F1 0.
    pub fn macro_f1(&self) -> Option<f64> {
        let scores: Vec<f64> = CLASSES
            .iter()
            .filter(|c| self.confusion[c.index()].iter().sum::<u64>() > 0)
            .map(|&c| self.class(c).f1.unwrap_or(0.))
            .collect();
        (!scores.is_empty()).then(|| scores.iter().sum::<f64>() / scores.len() as f64)
    }

    /// Non-empty strokes left unresolved.
    pub fn abstentions(&self) -> u64 {
        self.confusion.iter().map(|row| row[3]).sum()
    }
}

/// Tallies by group key: `all`, `language=fr`, `ruling=plain`, ...
pub type Breakdown = BTreeMap<String, Tally>;

/// The keys a page counts under.
pub fn keys(truth: &PageTruth) -> Vec<String> {
    vec![
        "all".into(),
        format!("language={}", truth.language),
        format!("ruling={}", truth.ruling),
        format!("language={} ruling={}", truth.language, truth.ruling),
        format!("template={}", truth.template),
        format!("hand={}", truth.hand),
    ]
}

fn cell(v: Option<f64>) -> String {
    v.map_or("-".to_owned(), |v| format!("{v:.3}"))
}

/// Markdown tables of a breakdown, for the keys selected by `filter`.
pub fn markdown(breakdown: &Breakdown, filter: impl Fn(&str) -> bool) -> String {
    let mut out = String::new();
    out.push_str("| Group | Pages | Strokes | Text P/R/F1 | Drawing P/R/F1 | Maths P/R/F1 | Macro-F1 | Abstentions |\n");
    out.push_str("| --- | ---: | ---: | --- | --- | --- | ---: | ---: |\n");
    let prf = |s: ClassScore| format!("{}/{}/{}", cell(s.precision), cell(s.recall), cell(s.f1));
    let selected: Vec<_> = breakdown.iter().filter(|(k, _)| filter(k)).collect();
    for (key, t) in &selected {
        out.push_str(&format!(
            "| {key} | {} | {} | {} | {} | {} | {} | {} |\n",
            t.pages,
            t.strokes,
            prf(t.class(Class::Text)),
            prf(t.class(Class::Drawing)),
            prf(t.class(Class::Maths)),
            cell(t.macro_f1()),
            t.abstentions()
        ));
    }
    out.push('\n');
    out.push_str("| Group | Line F1 exact/IoU | Word F1 exact/IoU | Drawing F1 exact/IoU | Maths F1 exact/IoU | Line splits/merges | Word splits/merges | Delayed marks in word/line | All marks in word |\n");
    out.push_str("| --- | --- | --- | --- | --- | --- | --- | --- | --- |\n");
    let g = |t: &GroupTally| format!("{}/{}", cell(t.exact_f1()), cell(t.iou_f1()));
    for (key, t) in &selected {
        out.push_str(&format!(
            "| {key} | {} | {} | {} | {} | {}/{} | {}/{} | {}/{} of {} | {} of {} |\n",
            g(&t.lines),
            g(&t.words),
            g(&t.drawings),
            g(&t.math),
            t.lines.splits(),
            t.lines.merges(),
            t.words.splits(),
            t.words.merges(),
            t.delayed_marks.in_word,
            t.delayed_marks.in_line,
            t.delayed_marks.marks,
            t.all_marks.in_word,
            t.all_marks.marks,
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn truth() -> PageTruth {
        PageTruth {
            version: TRUTH_VERSION,
            id: "p".into(),
            split: "dev".into(),
            seed: 1,
            hand: "connected".into(),
            template: "t".into(),
            language: "fr".into(),
            ruling: "plain".into(),
            hint: None,
            lines: vec![
                LineTruth {
                    text: "ab c".into(),
                    words: vec![vec![0, 1, 5], vec![2]],
                },
                LineTruth {
                    text: "d".into(),
                    words: vec![vec![3]],
                },
            ],
            drawings: vec![DrawingTruth {
                kind: "box".into(),
                strokes: vec![4],
            }],
            math: vec![MathTruth {
                latex: "x".into(),
                strokes: vec![6],
            }],
            marks: vec![Mark {
                mark: 5,
                host: 1,
                delayed: true,
            }],
            classes: vec![
                Class::Text,
                Class::Text,
                Class::Text,
                Class::Text,
                Class::Drawing,
                Class::Text,
                Class::Maths,
            ],
            written: ["a", "b", "c", "d", "box", "\u{301}", "x"]
                .map(String::from)
                .to_vec(),
        }
    }

    #[test]
    fn validation_catches_overlaps_and_wrong_classes() {
        let t = truth();
        t.validate().unwrap();
        let mut bad = t.clone();
        bad.math[0].strokes.push(4);
        assert!(bad.validate().is_err());
        let mut bad = t.clone();
        bad.classes[6] = Class::Text;
        assert!(bad.validate().is_err());
        let mut bad = t;
        bad.marks[0].host = 3;
        assert!(bad.validate().is_err());
    }

    #[test]
    fn a_perfect_proposal_scores_one_and_a_detached_mark_is_counted() {
        let t = truth();
        let perfect = Proposal {
            lines: t.line_groups(),
            words: t.words(),
            drawings: vec![vec![4]],
            math: vec![vec![6]],
            ..Default::default()
        };
        let mut tally = Tally::default();
        tally.add(&t, &perfect, &[false; 7]).unwrap();
        assert_eq!(tally.macro_f1(), Some(1.));
        assert_eq!(tally.words.exact_f1(), Some(1.));
        assert_eq!(tally.delayed_marks.in_word, 1);
        assert_eq!(tally.abstentions(), 0);

        // The mark is left unresolved and the drawing is read as text.
        let guess = Proposal {
            lines: vec![vec![0, 1, 2, 4], vec![3]],
            words: vec![vec![0, 1], vec![2, 4], vec![3]],
            drawings: vec![],
            math: vec![vec![6]],
            unresolved: vec![5],
            overflow: false,
        };
        let mut tally = Tally::default();
        tally.add(&t, &guess, &[false; 7]).unwrap();
        assert_eq!(tally.confusion[0], [4, 0, 0, 1]);
        assert_eq!(tally.confusion[1], [1, 0, 0, 0]);
        assert_eq!(tally.abstentions(), 1);
        assert_eq!(tally.delayed_marks.in_word, 0);
        let text = tally.class(Class::Text);
        assert_eq!(text.precision, Some(0.8));
        assert_eq!(text.recall, Some(0.8));
        assert_eq!(tally.class(Class::Drawing).f1, Some(0.));
        // Text .8, drawing 0, maths 1.
        assert!((tally.macro_f1().unwrap() - 0.6).abs() < 1e-12);
        // Word {0,1,5} lost the pairs with 5; {2,4} adds one extra pair.
        assert_eq!(tally.words.splits(), 2);
        assert_eq!(tally.words.merges(), 1);
        let mut pooled = Tally::default();
        pooled.merge(&tally);
        pooled.merge(&tally);
        assert_eq!(pooled.pages, 2);
        assert_eq!(pooled.words.splits(), 4);
        assert!(
            markdown(&BTreeMap::from([("all".into(), pooled)]), |_| true).contains("| all | 2 |")
        );
    }
}
