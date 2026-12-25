//! Compare one aligned line with a seeded Cursive layout, entirely locally.
//! The caller owns the original ink, revision and interpretation of findings.
//! See docs/spec/gesture-report.md for measurement and abstention rules.
mod alignment;
mod evidence;
mod geometry;
pub mod replay;
mod report;
mod settings;

use alignment::{layout, Alignment, Layout};
use geometry::{match_strokes, Paths, X_HEIGHT};
pub use inkcommons_cursive::FrenchHand;
use inkcommons_recognizer::marks::{early_marks, early_marks_order, StrokeOrder};
pub use inkcommons_recognizer::text_align::Thresholds;
use inkcommons_recognizer::text_align::{self, Method, Rejection};
use inkcommons_recognizer::{Candidate, CtcRecognizer, Ink, InkRange, Span, SpanKind};
pub use report::*;
pub use settings::*;
use std::collections::BTreeSet;

/// Use the original page for candidates returned by page recognition.
/// The caller selects the candidate and checks the snapshot revision.
/// For estimated dense spans use [compare_text] on the selected line.
pub fn compare_candidate(
    ink: &Ink,
    candidate: &Candidate,
    hand: FrenchHand,
    seed: u64,
    settings: &Settings,
) -> Result<Report, &'static str> {
    compare(ink, &candidate.text, &candidate.spans, hand, seed, settings)
}

/// Estimate dense source spans when only a transcript is available.
/// Pass the exact ink of one line. Keep supplied truth spans when available.
/// Abstain on a low-confidence line alignment, weak emissions, unconfirmed
/// marks and unstable boundaries. Uses the default [Thresholds].
pub fn compare_text(
    ink: &Ink,
    text: &str,
    recognizer: &CtcRecognizer,
    hand: FrenchHand,
    seed: u64,
    settings: &Settings,
) -> Result<Report, String> {
    compare_text_with(
        ink,
        text,
        recognizer,
        hand,
        seed,
        settings,
        Some(Thresholds::default()),
    )
}

/// Largest distance, in resampled frames, between a projected reference join
/// and the estimated cut once the line alignment passed its thresholds.
/// Chosen on seed 1 of `examples/gesture_eval.rs`, see
/// `eval/reports/m5.3-gesture-loop.md`.
pub const CONFIDENT_JOIN_FRAMES: usize = 2;

/// [compare_text] with explicit line acceptance thresholds.
///
/// With `Some(thresholds)`, a multi-scalar line first goes through
/// [text_align::align] (ADR 0043). A rejected alignment withholds every
/// letter ([Status::RejectedAlignment]). Horizontally separate one-stroke
/// characters are compared on their own strokes. A confident CTC alignment
/// goes through the letter checks with joins accepted within
/// [CONFIDENT_JOIN_FRAMES]. With `None`, there is no line test and joins must
/// agree within one frame (report version 2 behaviour). A single scalar always
/// owns the whole line.
pub fn compare_text_with(
    ink: &Ink,
    text: &str,
    recognizer: &CtcRecognizer,
    hand: FrenchHand,
    seed: u64,
    settings: &Settings,
    thresholds: Option<Thresholds>,
) -> Result<Report, String> {
    let reference = layout(text, hand, seed, settings)?;
    let mut join_frames = 1;
    // With the line test, align marks written before their letter as if
    // written after its stroke, then compare in the original order.
    let line_test = thresholds.filter(|_| text.chars().count() > 1);
    let (early, order) = match line_test {
        Some(_) => (early_marks(ink), early_marks_order(ink)),
        None => (vec![None; ink.strokes.len()], StrokeOrder::identity(ink)),
    };
    let reordered = (!order.is_identity()).then(|| order.apply(ink));
    let aligned_ink = reordered.as_ref().unwrap_or(ink);
    let restore = |links: &Alignment| restore(links, &order);
    if let Some(thresholds) = line_test {
        match text_align::align(recognizer, aligned_ink, text, thresholds) {
            Err(Rejection::LowConfidence) => return Ok(rejected(ink, &reference)?),
            Ok(aligned) if aligned.method == Method::StrokeGaps => {
                let spans = spans_from_letters(&aligned.letters, text);
                let source = Alignment::new(aligned_ink, text, &spans)?;
                return Ok(compare_layout(
                    ink,
                    &restore(&source),
                    &reference,
                    &[],
                    None,
                )?);
            }
            Ok(_) => join_frames = CONFIDENT_JOIN_FRAMES,
            // Keep the errors and checks below for an impossible alignment.
            Err(Rejection::Failed) => {}
        }
    }
    let evidence = evidence::check(
        aligned_ink,
        recognizer,
        &reference,
        join_frames,
        line_test.is_some(),
    )?;
    let assess = |links: &Alignment| {
        compare_layout(
            ink,
            &restore(links),
            &reference,
            &evidence.decisions,
            evidence.counted,
        )
    };
    // With the line test, stable stroke structure survives unstable geometry.
    let structure = line_test.is_some();
    let mut report = assess(&evidence.source)?;
    if evidence.control.ranges != evidence.source.ranges {
        let control = assess(&evidence.control)?;
        for (row, other) in report.characters.iter_mut().zip(control.characters) {
            row.check_stability(&other, structure);
        }
    }
    // Test surviving positive findings against a one-frame timing error.
    for later in [false, true] {
        if report.characters.iter().all(|c| c.findings.is_empty()) {
            break;
        }
        if let Some(shifted) = evidence.shifted(later) {
            for (row, other) in report
                .characters
                .iter_mut()
                .zip(assess(&shifted)?.characters)
            {
                if !row.findings.is_empty() {
                    row.check_stability(&other, structure);
                }
            }
        }
    }
    for row in &mut report.characters {
        if row
            .source
            .iter()
            .any(|r| early[r.stroke as usize].is_some())
        {
            row.stroke_evidence.push(StrokeEvidence::EarlyMark);
        }
        if evidence.counted == Some(row.index as usize) {
            row.stroke_evidence.push(StrokeEvidence::LineStrokeCount);
        }
    }
    Ok(report)
}

/// [compare_text] on one group of a page, such as a text line or a word
/// group of [inkcommons_recognizer::page::analyze_page]. `strokes` are page
/// ordinals in capture order (strictly increasing), as the page analysis
/// returns them. The group is compared as one line. Source ranges, stroke
/// matches and findings in the report refer to page ordinals. Model ranges
/// keep the model's own ordinals.
pub fn compare_text_in(
    page: &Ink,
    strokes: &[u32],
    text: &str,
    recognizer: &CtcRecognizer,
    hand: FrenchHand,
    seed: u64,
    settings: &Settings,
) -> Result<Report, String> {
    if strokes.windows(2).any(|w| w[0] >= w[1]) {
        return Err("page ordinals must be strictly increasing".into());
    }
    let group = Ink {
        strokes: strokes
            .iter()
            .map(|&s| page.strokes.get(s as usize).cloned())
            .collect::<Option<_>>()
            .ok_or("page ordinal out of range")?,
    };
    let mut report = compare_text(&group, text, recognizer, hand, seed, settings)?;
    let page_of = |local: u32| strokes[local as usize];
    for row in &mut report.characters {
        for r in &mut row.source {
            r.stroke = page_of(r.stroke);
        }
        for m in &mut row.matches {
            m.source_stroke = page_of(m.source_stroke);
        }
        for f in &mut row.findings {
            f.stroke = f.stroke.map(page_of);
        }
    }
    Ok(report)
}

/// Every letter with model ink withheld, without links or measurements.
fn rejected(ink: &Ink, reference: &Layout<'_>) -> Result<Report, &'static str> {
    let none = Alignment {
        ranges: vec![vec![]; reference.ranges.len()],
        complete: BTreeSet::new(),
    };
    let mut report = compare_layout(ink, &none, reference, &[], None)?;
    for row in &mut report.characters {
        if row.status == Status::Unaligned {
            row.status = Status::RejectedAlignment;
        }
    }
    Ok(report)
}

/// Links on reordered whole strokes back in the original capture order.
fn restore(links: &Alignment, order: &StrokeOrder) -> Alignment {
    if order.is_identity() {
        return links.clone();
    }
    let strokes = order.strokes();
    let ranges = links
        .ranges
        .iter()
        .map(|letter| {
            let mut letter: Vec<InkRange> = letter
                .iter()
                .map(|r| InkRange {
                    stroke: strokes[r.stroke as usize],
                    ..*r
                })
                .collect();
            letter.sort_unstable_by_key(|r| (r.stroke, r.start));
            letter
        })
        .collect();
    let complete = links
        .complete
        .iter()
        .map(|&s| strokes[s as usize])
        .collect();
    Alignment { ranges, complete }
}

/// v1 character spans from one character index per point.
fn spans_from_letters(letters: &[Vec<u32>], text: &str) -> Vec<Span> {
    let mut spans: Vec<Span> = (0..text.chars().count() as u32)
        .map(|c| Span {
            kind: SpanKind::Character,
            chars: c..c + 1,
            ink: vec![],
        })
        .collect();
    for (stroke, points) in letters.iter().enumerate() {
        let mut start = 0;
        for run in points.chunk_by(|a, b| a == b) {
            let end = start + run.len() as u32;
            if let Some(span) = spans.get_mut(run[0] as usize) {
                span.ink.push(InkRange {
                    stroke: stroke as u32,
                    start,
                    end,
                });
            }
            start = end;
        }
    }
    spans.retain(|s| !s.ink.is_empty());
    spans
}

/// Compare exact text and v1 character spans, including ground truth.
/// Word spans are validated but never substituted for character ranges.
pub fn compare(
    ink: &Ink,
    text: &str,
    spans: &[Span],
    hand: FrenchHand,
    seed: u64,
    settings: &Settings,
) -> Result<Report, &'static str> {
    let reference = layout(text, hand, seed, settings)?;
    let source = Alignment::new(ink, text, spans)?;
    compare_layout(ink, &source, &reference, &[], None)
}

fn compare_layout(
    ink: &Ink,
    source: &Alignment,
    reference: &Layout<'_>,
    decisions: &[Status],
    counted: Option<usize>,
) -> Result<Report, &'static str> {
    let mut letters = Vec::new();
    let mut anchors = Vec::new();
    let mut fallback = Vec::new();
    let mut shears = Vec::new();
    for (index, ((character, merged), target)) in reference
        .text
        .chars()
        .zip(&source.ranges)
        .zip(&reference.ranges)
        .enumerate()
    {
        let written = Paths::from_ranges(ink, merged)?;
        let expected = Paths::from_ranges(&reference.ink, target)?;
        let a = written.body();
        let b = expected.body();
        let status = if target.is_empty() {
            Status::NoModelInk
        } else if merged.is_empty() {
            Status::Unaligned
        } else if merged.windows(2).any(|w| w[0].stroke == w[1].stroke) {
            Status::Fragmented
        } else if a.height == 0. && a.width == 0. {
            Status::InsufficientInk
        } else if merged.iter().any(|r| !source.complete.contains(&r.stroke)) {
            Status::PartialTrace
        } else {
            decisions.get(index).copied().unwrap_or(Status::Compared)
        };
        let mut row = Character {
            index: index as u32,
            character,
            status,
            source: merged.clone(),
            model: target.clone(),
            height_ratio: None,
            slant_delta: None,
            shape_distance: None,
            matches: vec![],
            findings: vec![],
            stroke_evidence: vec![],
        };
        // A letter with a stroke counted in or out of the line keeps out of
        // the fit: a missing dot shortens it, an extra lift shortens its body.
        if status == Status::Compared && counted != Some(index) {
            let comparable = row.source.len() == row.model.len();
            if !comparable && expected.height() > 0. && written.height() > 0. {
                fallback.push(written.height() / expected.height());
            } else if b.height >= 0.5 * X_HEIGHT && a.height > 0. {
                let ratio = a.height / b.height;
                fallback.push(ratio);
                if comparable {
                    if "aceimnorsuvwxàâäéèêëîïôöùûüæœ".contains(character) {
                        anchors.push(ratio);
                    }
                    if a.width <= 4. * a.height {
                        let delta = a.slant - b.slant;
                        shears.push(delta);
                        row.slant_delta = Some(delta);
                    }
                }
            } else if b.width > 0. && a.width > 0. {
                fallback.push(a.width / b.width);
            }
        }
        letters.push((row, written, expected));
    }
    let scale = median(anchors).or_else(|| median(fallback));
    let slant_delta = median(shears);
    let none = BTreeSet::new();
    let mut characters = Vec::new();
    for (mut row, written, expected) in letters {
        if row.status == Status::Compared {
            if let Some(scale) = scale {
                // With an automatic crossbar either direction of the t bar is correct.
                let either = row.character == 't' && reference.settings.either_t_bar();
                let accepted = if either { &reference.marks } else { &none };
                row.assess(
                    written,
                    expected,
                    scale,
                    slant_delta.unwrap_or(0.),
                    accepted,
                );
            } else {
                row.status = Status::InsufficientInk;
            }
        }
        characters.push(row);
    }
    Ok(Report {
        version: REPORT_VERSION,
        text: reference.text.into(),
        hand: reference.hand.name(),
        seed: reference.seed.to_string(),
        settings: reference.settings.resolve(reference.hand),
        scale,
        slant_delta,
        characters,
    })
}

fn median(mut values: Vec<f64>) -> Option<f64> {
    values.sort_unstable_by(f64::total_cmp);
    let n = values.len();
    (n > 0).then(|| (values[(n - 1) / 2] + values[n / 2]) / 2.)
}

impl Character {
    /// With `structure`, a letter whose geometry changes under the alternative
    /// split keeps the stroke count, order and lift findings found under both
    /// splits ([Status::StructureOnly]), if any.
    fn check_stability(&mut self, other: &Self, structure: bool) {
        let kept = [Status::Compared, Status::StructureOnly];
        if !kept.contains(&self.status) {
            return;
        }
        if self.status == Status::Compared
            && other.status == Status::Compared
            && self.findings == other.findings
        {
            return;
        }
        let structural = |c: &Self| -> Vec<Finding> {
            c.findings
                .iter()
                .filter(|f| f.kind.is_structural())
                .copied()
                .collect()
        };
        let theirs = structural(other);
        let stable: Vec<Finding> = structural(self)
            .into_iter()
            .filter(|f| theirs.contains(f))
            .collect();
        let keep = structure && !stable.is_empty() && kept.contains(&other.status);
        self.status = if keep {
            Status::StructureOnly
        } else {
            Status::BoundarySensitive
        };
        self.height_ratio = None;
        self.slant_delta = None;
        self.shape_distance = None;
        self.matches.clear();
        self.findings = if keep { stable } else { vec![] };
    }

    fn flag(&mut self, kind: Kind, major: bool, stroke: Option<u32>) {
        self.findings.push(Finding {
            kind,
            severity: if major {
                Severity::Major
            } else {
                Severity::Minor
            },
            stroke,
        });
    }

    /// A reversed match on an `accepted` model stroke is a legitimate variant.
    fn assess(
        &mut self,
        written: Paths,
        expected: Paths,
        scale: f64,
        shear: f64,
        accepted: &BTreeSet<u32>,
    ) {
        let count = self.source.len();
        if count != self.model.len() {
            self.flag(Kind::StrokeCount, true, None);
            if let Some(i) = geometry::changed_lift(&written, &expected, scale, shear) {
                if count > self.model.len() {
                    self.flag(Kind::ExtraLift, true, Some(self.source[i + 1].stroke));
                } else {
                    self.flag(Kind::MissingLift, true, Some(self.source[i].stroke));
                }
            }
            return;
        }

        let height = expected.body().height;
        if height >= 0.5 * X_HEIGHT {
            let ratio = written.body().height / (height * scale);
            self.height_ratio = Some(ratio);
            let error = (ratio - 1.).abs();
            if error > 0.20 {
                self.flag(Kind::Proportions, error > 0.4, None);
            }
        }
        if let Some(delta) = self.slant_delta {
            if delta.abs() > 0.2 {
                self.flag(Kind::Slant, delta.abs() > 0.4, None);
            }
        }
        // Keep the assignment bounded even if future hands add strokes.
        if count > 8 {
            return;
        }
        let matches = match_strokes(
            (&written, &self.source),
            (&expected, &self.model),
            scale,
            shear,
        );
        if matches
            .windows(2)
            .any(|w| w[0].model_stroke > w[1].model_stroke)
        {
            self.flag(Kind::StrokeOrder, true, None);
        }
        for m in &matches {
            if m.reversed && !accepted.contains(&m.model_stroke) {
                self.flag(Kind::StrokeDirection, true, Some(m.source_stroke));
            }
        }
        let distance = matches.iter().map(|m| m.distance).sum::<f64>() / count as f64;
        self.shape_distance = Some(distance);
        if distance > 0.18 {
            self.flag(Kind::Shape, distance > 0.35, None);
        }
        self.matches = matches;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(findings: &[Kind]) -> Character {
        Character {
            index: 0,
            character: 'l',
            status: Status::Compared,
            source: vec![],
            model: vec![],
            height_ratio: Some(1.),
            slant_delta: Some(0.),
            shape_distance: Some(0.1),
            matches: vec![],
            findings: findings
                .iter()
                .map(|&kind| Finding {
                    kind,
                    severity: Severity::Major,
                    stroke: None,
                })
                .collect(),
            stroke_evidence: vec![],
        }
    }

    #[test]
    fn only_structure_found_under_every_split_survives_unstable_geometry() {
        let mut a = row(&[Kind::StrokeOrder, Kind::Slant]);
        a.check_stability(&row(&[Kind::StrokeOrder]), true);
        assert_eq!(a.status, Status::StructureOnly);
        assert_eq!(a.findings, row(&[Kind::StrokeOrder]).findings);
        assert_eq!((a.height_ratio, a.shape_distance), (None, None));
        // A later split keeps the common structural findings only.
        let mut b = row(&[Kind::StrokeCount]);
        b.check_stability(&row(&[Kind::StrokeCount, Kind::ExtraLift]), true);
        assert_eq!(b.status, Status::StructureOnly);
        b.check_stability(&row(&[Kind::Shape]), true);
        assert_eq!(b.status, Status::BoundarySensitive);
        assert!(b.findings.is_empty());
        // Geometry alone, or without the line test, is withheld as before.
        for (findings, structure) in [(&[Kind::Slant][..], true), (&[Kind::StrokeOrder], false)] {
            let mut c = row(&[Kind::StrokeOrder, Kind::Slant]);
            c.check_stability(&row(findings), structure);
            assert_eq!(c.status, Status::BoundarySensitive);
        }
        let mut same = row(&[Kind::Slant]);
        same.check_stability(&row(&[Kind::Slant]), true);
        assert_eq!(same, row(&[Kind::Slant]));
    }
}
