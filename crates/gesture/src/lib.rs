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
    if let Some(thresholds) = thresholds.filter(|_| text.chars().count() > 1) {
        match text_align::align(recognizer, ink, text, thresholds) {
            Err(Rejection::LowConfidence) => return Ok(rejected(ink, &reference)?),
            Ok(aligned) if aligned.method == Method::StrokeGaps => {
                let spans = spans_from_letters(&aligned.letters, text);
                let source = Alignment::new(ink, text, &spans)?;
                return Ok(compare_layout(ink, &source, &reference, &[])?);
            }
            Ok(_) => join_frames = CONFIDENT_JOIN_FRAMES,
            // Keep the errors and checks below for an impossible alignment.
            Err(Rejection::Failed) => {}
        }
    }
    let evidence = evidence::check(ink, recognizer, &reference, join_frames)?;
    let assess = |links: &Alignment| compare_layout(ink, links, &reference, &evidence.decisions);
    let mut report = assess(&evidence.source)?;
    if evidence.control.ranges != evidence.source.ranges {
        let control = assess(&evidence.control)?;
        for (row, other) in report.characters.iter_mut().zip(control.characters) {
            row.check_stability(&other);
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
                    row.check_stability(&other);
                }
            }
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
    let mut report = compare_layout(ink, &none, reference, &[])?;
    for row in &mut report.characters {
        if row.status == Status::Unaligned {
            row.status = Status::RejectedAlignment;
        }
    }
    Ok(report)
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
    compare_layout(ink, &source, &reference, &[])
}

fn compare_layout(
    ink: &Ink,
    source: &Alignment,
    reference: &Layout<'_>,
    decisions: &[Status],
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
        };
        if status == Status::Compared {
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
    fn check_stability(&mut self, other: &Self) {
        if self.status == Status::Compared
            && (other.status != Status::Compared || self.findings != other.findings)
        {
            self.status = Status::BoundarySensitive;
            self.height_ratio = None;
            self.slant_delta = None;
            self.shape_distance = None;
            self.matches.clear();
            self.findings.clear();
        }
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
