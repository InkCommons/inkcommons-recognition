//! Opt-in diagnostics for one line recognition (ADR 0029): what the
//! recogniser saw and decided at each stage, for debug views.
//!
//! A [DebugRun] performs the same stages as
//! [CtcRecognizer::recognize_with_beam], one call each, so a host can time
//! them, and returns the same [Recognition] together with a
//! [RecognitionDebug]. The debug object is a diagnostic format, not a
//! shared contract: it may change with [DEBUG_VERSION].
//!
//! Every stroke and point index refers to the original ink, even when
//! delayed marks were reordered.

use super::{CtcRecognizer, EncodedLine, Line};
use crate::decode::{BeamOptions, OutputType, ScoreParts};
use crate::marks::{delayed_marks_with_hosts, MarkOrder, Piece, StrokeOrder};
use crate::preprocess::{samples, Normalization, Samples};
use crate::{Error, Ink, InkRange, Options, Recognition};
use std::ops::Range;

/// Change when a field of [RecognitionDebug] changes meaning or layout.
pub const DEBUG_VERSION: u32 = 1;
/// Non-blank classes listed per frame.
pub const TOP_K: usize = 5;

/// Recognition stages, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// Delayed-mark detection and the recognition stroke order.
    Marks,
    /// Normalisation, resampling and feature rows.
    Preprocess,
    /// The BiLSTM and the per-frame log probabilities.
    Encode,
    /// Class mask, greedy or beam search, rescoring and spans.
    Decode,
    /// Debug-only work: frame summaries, alignment and score breakdowns.
    Report,
}

impl Stage {
    pub const ALL: [Self; 5] = [
        Self::Marks,
        Self::Preprocess,
        Self::Encode,
        Self::Decode,
        Self::Report,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Marks => "marks",
            Self::Preprocess => "preprocess",
            Self::Encode => "encode",
            Self::Decode => "decode",
            Self::Report => "report",
        }
    }
}

/// Everything a debug view shows next to a result v1. See
/// docs/spec/recognition-debug.md for the field semantics.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize),
    serde(rename_all = "camelCase")
)]
pub struct RecognitionDebug {
    /// [DEBUG_VERSION].
    pub version: u32,
    pub model: ModelInfo,
    pub request: RequestInfo,
    pub marks: MarksInfo,
    pub preprocess: PreprocessInfo,
    pub frames: FramesInfo,
    /// The best candidate's path, or `None` without a candidate or when
    /// its alignment fails (such as a reading of spaces only).
    pub alignment: Option<Alignment>,
    /// One entry per result candidate, in the same order.
    pub candidates: Vec<CandidateInfo>,
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize),
    serde(rename_all = "camelCase")
)]
pub struct ModelInfo {
    pub id: String,
    pub version: String,
    /// Encoder columns, including the blank.
    pub classes: usize,
    pub blank: usize,
    /// Scalar of each column, `None` for the blank.
    pub alphabet: Vec<Option<char>>,
}

/// The settings the decoder actually used, after defaults and the output
/// type were applied.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize),
    serde(rename_all = "camelCase")
)]
pub struct RequestInfo {
    pub language: String,
    /// `greedy` or `beam`.
    pub decoder: &'static str,
    pub output_type: OutputType,
    /// Columns the output type allows, in increasing order (the class mask).
    pub allowed: Vec<u32>,
    pub mark_order: MarkOrder,
    pub max_candidates: usize,
    pub beam_width: usize,
    pub lexicon: bool,
    pub lm: bool,
    /// `None` without an LM or when every available order is used.
    pub lm_order: Option<usize>,
    pub lm_weight: f32,
    pub word_bonus: f32,
    pub char_bonus: f32,
    pub numeric_log_prob: f64,
    pub unknown_word_penalty: Option<f32>,
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize),
    serde(rename_all = "camelCase")
)]
pub struct MarksInfo {
    pub mode: MarkOrder,
    /// Per original stroke: the host stroke of a detected delayed mark.
    pub hosts: Vec<Option<u32>>,
    /// Strokes detected as delayed marks, in increasing order.
    pub moved: Vec<u32>,
    /// Whether the recognition order differs from the writing order.
    pub reordered: bool,
    /// Recognition order as pieces of original strokes. The writing order
    /// is every stroke in index order.
    pub order: Vec<Piece>,
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize),
    serde(rename_all = "camelCase")
)]
pub struct PreprocessInfo {
    /// Resampling step in units of the normalised line height.
    pub step: f32,
    /// Map from input coordinates to the normalised line. `None` only for
    /// ink without points, which never reaches this stage.
    pub transform: Option<Normalization>,
    /// Normalised resampled points in feature order, one per frame,
    /// rounded to 1e-4.
    pub x: Vec<f32>,
    pub y: Vec<f32>,
    /// Indices of the points that start a stroke (pen down).
    pub starts: Vec<u32>,
    /// Original `[stroke, point]` of each resampled point.
    pub source: Vec<[u32; 2]>,
    /// Display estimates in normalised units. The model does not use them.
    pub estimate: Option<LineEstimate>,
}

/// Rough line geometry for display, in normalised coordinates (y down).
/// Feature v1 corrects only the configured baseline slope and slant, both
/// zero for the published models; these values are not model inputs.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize),
    serde(rename_all = "camelCase")
)]
pub struct LineEstimate {
    /// Baseline `y = baseline[0] + baseline[1] * x`.
    pub baseline: [f32; 2],
    /// Height of the mean line above the baseline.
    pub x_height: f32,
    /// Mean lean of steep segments from the vertical, positive to the right.
    pub slant_degrees: f32,
}

/// Compact per-frame CTC outputs. Frame `t` is resampled point `t`.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize),
    serde(rename_all = "camelCase")
)]
pub struct FramesInfo {
    pub count: usize,
    /// Entries per frame in `classes` and `probs`: [TOP_K], or fewer for
    /// tiny alphabets.
    pub top_k: usize,
    /// Blank probability per frame, rounded to 1e-4.
    pub blank: Vec<f32>,
    /// Frame-major best non-blank columns, most likely first, before the
    /// class mask.
    pub classes: Vec<u32>,
    pub probs: Vec<f32>,
    /// Original `[stroke, start, end)` points behind each frame: from its
    /// source point to the next frame's source point on the same piece.
    pub samples: Vec<[u32; 3]>,
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize),
    serde(rename_all = "camelCase")
)]
pub struct Alignment {
    pub text: String,
    /// One entry per Unicode scalar of `text`.
    pub chars: Vec<CharAlignment>,
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize),
    serde(rename_all = "camelCase")
)]
pub struct CharAlignment {
    pub char: char,
    /// Half-open non-blank run of the best (Viterbi) path.
    pub frames: Range<u32>,
    /// Points sampled by those frames, as in result v1 spans.
    pub ink: Vec<InkRange>,
    /// Dense extent with blank gaps split and delayed marks attached, as
    /// in forced alignment.
    pub extent: Vec<InkRange>,
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize),
    serde(rename_all = "camelCase")
)]
pub struct CandidateInfo {
    pub text: String,
    /// The result v1 confidence.
    pub score: f64,
    /// `optical + language.total()`: the unnormalised beam score.
    pub total: f64,
    /// CTC log likelihood under the class mask, summed over all alignments.
    pub optical: f64,
    pub language: ScoreParts,
}

/// One recognition, stage by stage. Call [Self::step] until it returns
/// `None`, or [Self::finish] directly.
pub struct DebugRun<'a> {
    recognizer: &'a CtcRecognizer,
    ink: Ink,
    options: Options,
    beam: BeamOptions<'a>,
    language: String,
    done: usize,
    order: Option<(StrokeOrder, Vec<Option<u32>>)>,
    line: Option<Line>,
    encoded: Option<EncodedLine<'a>>,
    result: Option<Recognition>,
    report: Option<RecognitionDebug>,
}

impl CtcRecognizer {
    /// Start a [DebugRun] with the arguments of [Self::recognize_with_beam].
    /// Checks the ink and languages first.
    pub fn debug_run<'a>(
        &'a self,
        ink: Ink,
        options: &Options,
        beam: BeamOptions<'a>,
    ) -> Result<DebugRun<'a>, Error> {
        beam.validate().map_err(super::backend)?;
        Ok(DebugRun {
            recognizer: self,
            language: self.language(&ink, options)?,
            ink,
            options: options.clone(),
            beam,
            done: 0,
            order: None,
            line: None,
            encoded: None,
            result: None,
            report: None,
        })
    }

    /// [Self::recognize_with_beam] with its diagnostics. The result is
    /// identical to the one without diagnostics.
    pub fn recognize_debug(
        &self,
        ink: &Ink,
        options: &Options,
        beam: BeamOptions<'_>,
    ) -> Result<(Recognition, RecognitionDebug), Error> {
        self.debug_run(ink.clone(), options, beam)?.finish()
    }
}

impl<'a> DebugRun<'a> {
    /// Run the next stage and return it, or `None` when all are done.
    pub fn step(&mut self) -> Result<Option<Stage>, Error> {
        let Some(&stage) = Stage::ALL.get(self.done) else {
            return Ok(None);
        };
        let model = self.recognizer;
        match stage {
            Stage::Marks => {
                self.order = Some(delayed_marks_with_hosts(&self.ink, self.options.mark_order));
            }
            Stage::Preprocess => {
                let (order, _) = self.order.as_ref().expect("marks stage");
                self.line = Some(Line::reorder(&self.ink, model.config, order.clone())?);
            }
            Stage::Encode => {
                let line = self.line.take().expect("preprocess stage");
                self.encoded = Some(EncodedLine {
                    recognizer: model,
                    language: self.language.clone(),
                    log_probs: model.log_probs(&line.features.rows)?,
                    line,
                    max_candidates: self.options.max_candidates,
                    output_type: self.options.output_type,
                });
            }
            Stage::Decode => {
                let encoded = self.encoded.as_ref().expect("encode stage");
                self.result = Some(encoded.decode(&self.ink, self.beam)?);
            }
            Stage::Report => self.report = Some(self.build()?),
        }
        self.done += 1;
        Ok(Some(stage))
    }

    /// Run the remaining stages.
    pub fn finish(mut self) -> Result<(Recognition, RecognitionDebug), Error> {
        while self.step()?.is_some() {}
        Ok((self.result.unwrap(), self.report.unwrap()))
    }

    // The options decode() applies: the request's limit and type win.
    fn effective(&self) -> BeamOptions<'a> {
        BeamOptions {
            max_candidates: self.options.max_candidates,
            output_type: self.options.output_type,
            ..self.beam
        }
        .effective()
    }

    fn build(&self) -> Result<RecognitionDebug, Error> {
        let model = self.recognizer;
        let encoded = self.encoded.as_ref().expect("encode stage");
        let result = self.result.as_ref().expect("decode stage");
        let (order, hosts) = self.order.as_ref().expect("marks stage");
        let alphabet = model.alphabet();
        let classes = alphabet.classes().len();
        let beam = self.effective();
        let allowed = alphabet.allowed(beam.output_type);
        let masked = alphabet.mask(&encoded.log_probs, beam.output_type);
        let line = &encoded.line;
        let source_ink = line.ink(&self.ink);
        let index_map = &line.features.index_map;
        let original = |[stroke, point]: [u32; 2]| match &line.reordered {
            Some((_, order)) => {
                let piece = order.pieces()[stroke as usize];
                [piece.stroke, piece.start + point]
            }
            None => [stroke, point],
        };
        let restore = |ranges: &mut Vec<InkRange>| {
            if let Some((_, order)) = &line.reordered {
                order.restore_all(ranges);
            }
        };

        let points =
            samples(source_ink, model.config).map_err(|e| Error::Backend(e.to_string()))?;
        let alignment = match result.best() {
            Some(best) => self.align(&masked, &best.text, &restore),
            None => None,
        };
        let mut candidates = Vec::with_capacity(result.candidates.len());
        for candidate in &result.candidates {
            let optical = alphabet
                .ctc_score(&masked, &candidate.text)
                .map_err(super::backend)?;
            let language = beam.score_parts(&candidate.text);
            candidates.push(CandidateInfo {
                text: candidate.text.clone(),
                score: candidate.score,
                total: optical + language.total(),
                optical,
                language,
            });
        }

        let mut frames = FramesInfo {
            count: index_map.len(),
            top_k: TOP_K.min(classes - 1),
            blank: Vec::with_capacity(index_map.len()),
            classes: Vec::new(),
            probs: Vec::new(),
            samples: Vec::with_capacity(index_map.len()),
        };
        for (t, row) in encoded.log_probs.chunks_exact(classes).enumerate() {
            frames.blank.push(round(row[alphabet.blank()].exp()));
            let best = top_k(row, alphabet.blank(), frames.top_k);
            for &(v, i) in &best[..frames.top_k] {
                frames.classes.push(i as u32);
                frames.probs.push(round(v.exp()));
            }
            let [stroke, start] = index_map[t];
            let end = index_map
                .get(t + 1)
                .filter(|next| next[0] == stroke)
                .map_or(start + 1, |next| next[1].max(start + 1));
            let [stroke, start_original] = original([stroke, start]);
            frames
                .samples
                .push([stroke, start_original, start_original + (end - start)]);
        }

        Ok(RecognitionDebug {
            version: DEBUG_VERSION,
            model: ModelInfo {
                id: result.model.id.clone(),
                version: result.model.version.clone(),
                classes,
                blank: alphabet.blank(),
                alphabet: alphabet.classes().to_vec(),
            },
            request: RequestInfo {
                language: self.language.clone(),
                decoder: if beam.is_greedy() { "greedy" } else { "beam" },
                output_type: beam.output_type,
                allowed: (0..classes as u32)
                    .filter(|&i| allowed[i as usize])
                    .collect(),
                mark_order: self.options.mark_order,
                max_candidates: beam.max_candidates,
                beam_width: beam.width,
                lexicon: beam.lexicon.is_some(),
                lm: beam.lm.is_some(),
                lm_order: (beam.lm.is_some() && beam.lm_order != usize::MAX)
                    .then_some(beam.lm_order),
                lm_weight: beam.lm_weight,
                word_bonus: beam.word_bonus,
                char_bonus: beam.char_bonus,
                numeric_log_prob: beam.numeric_log_prob,
                unknown_word_penalty: beam.lexicon.and(beam.unknown_word_penalty),
            },
            marks: MarksInfo {
                mode: self.options.mark_order,
                hosts: hosts.clone(),
                moved: (0..hosts.len() as u32)
                    .filter(|&s| hosts[s as usize].is_some())
                    .collect(),
                reordered: !order.is_identity(),
                order: order.pieces().to_vec(),
            },
            preprocess: preprocess_info(model.config.step, &points, &original),
            frames,
            alignment,
            candidates,
        })
    }

    // The winning Viterbi path, as beam search traces it for its spans.
    fn align(
        &self,
        masked: &[f32],
        text: &str,
        restore: &impl Fn(&mut Vec<InkRange>),
    ) -> Option<Alignment> {
        let encoded = self.encoded.as_ref().expect("encode stage");
        let line = &encoded.line;
        let index_map = &line.features.index_map;
        let aligned = self
            .recognizer
            .alphabet()
            .force_align(masked, index_map, line.ink(&self.ink), text)
            .ok()?;
        let chars = text
            .chars()
            .zip(&aligned.frames)
            .zip(&aligned.spans)
            .map(|((c, run), span)| {
                let mut ink: Vec<InkRange> = Vec::new();
                for &[stroke, point] in &index_map[run.clone()] {
                    match ink.last_mut().filter(|r| r.stroke == stroke) {
                        Some(range) => range.end = point + 1,
                        None => ink.push(InkRange {
                            stroke,
                            start: point,
                            end: point + 1,
                        }),
                    }
                }
                restore(&mut ink);
                let mut extent = span.ink.clone();
                restore(&mut extent);
                CharAlignment {
                    char: c,
                    frames: run.start as u32..run.end as u32,
                    ink,
                    extent,
                }
            })
            .collect();
        Some(Alignment {
            text: text.into(),
            chars,
        })
    }
}

// The k best columns other than the blank, best first, by insertion into a
// short list (no sort, to keep the WebAssembly package small). Ties keep the
// lower column first. Requires k <= TOP_K and k < row.len().
fn top_k(row: &[f32], blank: usize, k: usize) -> [(f32, usize); TOP_K] {
    let mut best = [(f32::NEG_INFINITY, 0); TOP_K];
    let mut filled = 0;
    for (i, &v) in row.iter().enumerate() {
        if i == blank || (filled == k && v <= best[k - 1].0) {
            continue;
        }
        filled = (filled + 1).min(k);
        let mut j = filled - 1;
        while j > 0 && v > best[j - 1].0 {
            best[j] = best[j - 1];
            j -= 1;
        }
        best[j] = (v, i);
    }
    best
}

fn round(v: f32) -> f32 {
    (v * 1e4).round() / 1e4
}

fn preprocess_info(
    step: f32,
    points: &Samples,
    original: &impl Fn([u32; 2]) -> [u32; 2],
) -> PreprocessInfo {
    PreprocessInfo {
        step,
        transform: points.transform,
        x: points.points.iter().map(|p| round(p[0])).collect(),
        y: points.points.iter().map(|p| round(p[1])).collect(),
        starts: (0..points.starts.len() as u32)
            .filter(|&i| points.starts[i as usize])
            .collect(),
        source: points.index_map.iter().map(|&s| original(s)).collect(),
        estimate: estimate(points),
    }
}

// A quantile from a histogram of 1024 bins over the value range: no sort,
// which keeps the WebAssembly package small. Accurate to 0.1% of the range.
fn quantile(values: &[f32], q: f32) -> f32 {
    const BINS: usize = 1024;
    let (lo, hi) = values
        .iter()
        .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), &v| {
            (lo.min(v), hi.max(v))
        });
    if hi <= lo {
        return lo;
    }
    let width = (hi - lo) / (BINS - 1) as f32;
    let mut counts = [0u32; BINS];
    for &v in values {
        counts[(((v - lo) / width) as usize).min(BINS - 1)] += 1;
    }
    let rank = (q * (values.len() - 1) as f32).round() as u32;
    let mut seen = 0;
    for (bin, &count) in counts.iter().enumerate() {
        seen += count;
        if seen > rank {
            return lo + width * bin as f32;
        }
    }
    hi
}

// Least squares y = a + b x.
fn fit(points: &[[f32; 2]]) -> Option<[f32; 2]> {
    let n = points.len() as f64;
    if n < 2.0 {
        return None;
    }
    let mx = points.iter().map(|p| f64::from(p[0])).sum::<f64>() / n;
    let my = points.iter().map(|p| f64::from(p[1])).sum::<f64>() / n;
    let sxx: f64 = points.iter().map(|p| (f64::from(p[0]) - mx).powi(2)).sum();
    let sxy: f64 = points
        .iter()
        .map(|p| (f64::from(p[0]) - mx) * (f64::from(p[1]) - my))
        .sum();
    let b = if sxx > 1e-9 { sxy / sxx } else { 0.0 };
    Some([(my - b * mx) as f32, b as f32])
}

/// Rough baseline, x-height and slant for display. Resampled points are
/// equally spaced along the pen path, so plain counts weigh ink by length.
fn estimate(samples: &Samples) -> Option<LineEstimate> {
    let points = &samples.points;
    if points.len() < 3 {
        return None;
    }
    let ys: Vec<f32> = points.iter().map(|p| p[1]).collect();
    let body = quantile(&ys, 0.9) - quantile(&ys, 0.1);
    // Interior local extrema of y on each stroke: bottoms touch the
    // baseline or a descender, tops reach the mean line or an ascender.
    let same = |i: usize| !samples.starts[i];
    let mut bottoms = Vec::new();
    let mut tops = Vec::new();
    for i in 1..points.len() - 1 {
        if !same(i) || !same(i + 1) {
            continue;
        }
        let (a, y, b) = (points[i - 1][1], points[i][1], points[i + 1][1]);
        if y >= a && y >= b && (y > a || y > b) {
            bottoms.push(points[i]);
        } else if y <= a && y <= b && (y < a || y < b) {
            tops.push(points[i]);
        }
    }
    let flat = [quantile(&ys, 0.9), 0.0];
    let mut baseline = fit(&bottoms).unwrap_or(flat);
    // Refit without descenders and other far bottoms.
    let near: Vec<_> = bottoms
        .iter()
        .copied()
        .filter(|p| (p[1] - baseline[0] - baseline[1] * p[0]).abs() <= 0.35 * body)
        .collect();
    if let Some(refit) = fit(&near) {
        baseline = refit;
    }
    let heights: Vec<f32> = tops
        .iter()
        .map(|p| baseline[0] + baseline[1] * p[0] - p[1])
        .filter(|&h| h > 0.2 * body)
        .collect();
    let x_height = if heights.is_empty() {
        body
    } else {
        quantile(&heights, 0.5)
    };
    // Lean of steep segments, weighted by length.
    let (mut sum, mut weight) = (0.0_f64, 0.0_f64);
    for i in 1..points.len() {
        if !same(i) {
            continue;
        }
        let dx = f64::from(points[i][0] - points[i - 1][0]);
        let dy = f64::from(points[i][1] - points[i - 1][1]);
        if dy.abs() > dx.abs() {
            let length = dx.hypot(dy);
            sum += (-dx / dy).atan() * length;
            weight += length;
        }
    }
    let slant = if weight > 0.0 {
        (sum / weight).to_degrees()
    } else {
        0.0
    };
    Some(LineEstimate {
        baseline: [round(baseline[0]), round(baseline[1])],
        x_height: round(x_height),
        slant_degrees: (slant * 10.0).round() as f32 / 10.0,
    })
}

#[cfg(test)]
mod tests {
    use super::{quantile, top_k, TOP_K};

    #[test]
    fn top_k_matches_a_stable_sort() {
        let mut seed = 5u32;
        for len in [3, 6, 9, 40] {
            for _ in 0..50 {
                let row: Vec<f32> = (0..len)
                    .map(|_| {
                        seed ^= seed << 13;
                        seed ^= seed >> 17;
                        seed ^= seed << 5;
                        -((seed % 7) as f32) // many ties
                    })
                    .collect();
                let blank = (seed as usize) % len;
                let k = TOP_K.min(len - 1);
                let mut sorted: Vec<(f32, usize)> = row
                    .iter()
                    .enumerate()
                    .filter(|&(i, _)| i != blank)
                    .map(|(i, &v)| (v, i))
                    .collect();
                sorted.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
                assert_eq!(top_k(&row, blank, k)[..k], sorted[..k], "{row:?}");
            }
        }
    }

    #[test]
    fn histogram_quantiles() {
        let values: Vec<f32> = (0..=1000).map(|i| i as f32 / 1000.0).collect();
        for q in [0.0, 0.1, 0.5, 0.9, 1.0] {
            assert!((quantile(&values, q) - q).abs() < 2e-3, "{q}");
        }
        assert_eq!(quantile(&[0.25; 4], 0.5), 0.25);
    }
}
