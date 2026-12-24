//! Separate the CTC evidence from the estimated extent of each gesture.
use super::Alphabet;
use crate::{Ink, InkRange, Span, SpanKind};
use std::ops::Range;

/// Both arrays are in exact Unicode scalar order, including whitespace.
#[derive(Clone, Debug, PartialEq)]
pub struct ForcedAlignment {
    /// Half-open non-blank runs in the optimal CTC path, before gap filling.
    pub frames: Vec<Range<usize>>,
    /// Dense v1 character links to the original ink, including delayed marks.
    pub spans: Vec<Span>,
    /// How well the model supports this text, when the log probabilities
    /// are known ([Alphabet::force_align]); `None` for a path traced by beam search.
    pub confidence: Option<AlignmentConfidence>,
}

/// Model support for a forced alignment. Callers choose their own thresholds.
#[derive(Clone, Debug, PartialEq)]
pub struct AlignmentConfidence {
    /// Mean over frames of the forced path's log probability minus that of
    /// the best class of the frame: at most 0, and 0 when the model's own
    /// frame-wise reading follows the text everywhere.
    pub frame_margin: f32,
    /// Per scalar: mean probability of its class over its non-blank run.
    pub characters: Vec<f32>,
}

impl Alphabet {
    // Nonblank runs are shared by dense ink alignment and image highlights.
    pub(crate) fn runs<'a>(
        &'a self,
        path: &'a [usize],
    ) -> impl Iterator<Item = (char, Range<usize>)> + 'a {
        let mut start = 0;
        path.chunk_by(|a, b| a == b).filter_map(move |run| {
            let frames = start..start + run.len();
            start = frames.end;
            self.classes[run[0]].map(|c| (c, frames))
        })
    }

    /// Align exact, non-empty text to row-major natural log probabilities.
    /// Use the same map and ink as for [super::Decoder::greedy]. Unknown
    /// scalars, impossible paths and tracebacks above 64 MiB are errors.
    /// See docs/architecture.md for how blank frames are assigned to ink.
    pub fn force_align(
        &self,
        log_probs: &[f32],
        index_map: &[[u32; 2]],
        ink: &Ink,
        text: &str,
    ) -> Result<ForcedAlignment, &'static str> {
        let rows = self.rows(log_probs, index_map, ink)?;
        if text.is_empty() {
            return Err("expected non-empty alignment text");
        }
        let count = text.chars().count();
        let repeats = text
            .chars()
            .zip(text.chars().skip(1))
            .filter(|(a, b)| a == b)
            .count();
        if count + repeats > rows.len() {
            return Err("too few frames for CTC target");
        }
        check_size(rows.len(), count)?;
        let mut path = vec![self.blank; rows.len()];
        let score = self.trellis(rows.clone(), text, Some(&mut path))?;
        let mut aligned = self.align_path(&path, index_map, ink, text)?;
        let best: f64 = rows
            .clone()
            .map(|row| f64::from(row.iter().copied().fold(f32::NEG_INFINITY, f32::max)))
            .sum();
        let frames: Vec<&[f32]> = rows.collect();
        let characters = text
            .chars()
            .zip(&aligned.frames)
            .map(|(c, run)| {
                let class = self.indices[&c];
                let sum: f32 = frames[run.clone()].iter().map(|row| row[class].exp()).sum();
                sum / run.len() as f32
            })
            .collect();
        aligned.confidence = Some(AlignmentConfidence {
            frame_margin: ((score - best) / frames.len() as f64) as f32,
            characters,
        });
        Ok(aligned)
    }

    // Beam search has already traced the same path for the winning text.
    pub(super) fn align_path(
        &self,
        path: &[usize],
        index_map: &[[u32; 2]],
        ink: &Ink,
        text: &str,
    ) -> Result<ForcedAlignment, &'static str> {
        let frames: Vec<_> = self.runs(path).map(|(_, frames)| frames).collect();
        let spans = dense_spans(ink, index_map, text, &frames)?;
        Span::validate_all(&spans, text, Some(ink))?;
        Ok(ForcedAlignment {
            frames,
            spans,
            confidence: None,
        })
    }
}

// One byte per state and frame. Bound allocations including on wasm32.
pub(super) fn check_size(frames: usize, count: usize) -> Result<(), &'static str> {
    if frames.saturating_mul(2 * count + 1) > 64 << 20 {
        return Err("alignment too large");
    }
    Ok(())
}

// Split each blank gap halfway in frame time, then split the original
// points skipped by resampling. Both neighbours keep a shared source point.
fn boundary(map: &[[u32; 2]], left: usize, right: usize) -> (u32, u32) {
    let cut = left + (right - left).div_ceil(2);
    let a = map[cut - 1][1];
    let b = map[cut][1];
    let middle = a + (b - a).div_ceil(2);
    (middle.max(a + 1), middle)
}

fn middle_x(ink: &Ink, samples: &[[u32; 2]]) -> Result<f64, &'static str> {
    let [stroke, point] = samples[samples.len() / 2];
    let x = ink.strokes[stroke as usize].points[point as usize].x;
    if !x.is_finite() {
        return Err("non-finite horizontal position");
    }
    Ok(f64::from(x))
}

fn dense_spans(
    ink: &Ink,
    map: &[[u32; 2]],
    text: &str,
    frames: &[Range<usize>],
) -> Result<Vec<Span>, &'static str> {
    let mut spans: Vec<_> = (0..frames.len() as u32)
        .map(|i| Span {
            kind: SpanKind::Character,
            chars: i..i + 1,
            ink: vec![],
        })
        .collect();
    let only_spaces = text.chars().all(char::is_whitespace);
    let mut anchors = Vec::with_capacity(frames.len());
    for (c, run) in text.chars().zip(frames) {
        anchors.push(if c.is_whitespace() && !only_spaces {
            None
        } else {
            Some(middle_x(ink, &map[run.clone()])?)
        });
    }
    let mut first = 0;
    let mut begin = 0;
    for samples in map.chunk_by(|a, b| a[0] == b[0]) {
        let stroke = samples[0][0];
        let points = &ink.strokes[stroke as usize].points;
        let length = u32::try_from(points.len()).map_err(|_| "stroke too long")?;
        let limit = first + samples.len();
        let mut start = 0;
        let mut previous: Option<usize> = None;
        while frames.get(begin).is_some_and(|r| r.end <= first) {
            begin += 1;
        }
        for i in begin..frames.len() {
            let run = &frames[i];
            if run.start >= limit {
                break;
            }
            // A word gap has no body. Keep its actual emission, allowing
            // overlap with the neighbouring letter instead of taking its ink.
            if anchors[i].is_none() {
                spans[i].ink.push(InkRange {
                    stroke,
                    start: map[run.start.max(first)][1],
                    end: map[run.end.min(limit) - 1][1] + 1,
                });
                continue;
            }
            if let Some(j) = previous {
                let (end, next) = boundary(map, frames[j].end, run.start);
                spans[j].ink.push(InkRange { stroke, start, end });
                start = next;
            }
            previous = Some(i);
        }
        let last = if let Some(i) = previous {
            i
        } else {
            // A whole blank stroke may be a dot or crossbar drawn after
            // the word. Use horizontal proximity on this single line.
            let x = middle_x(ink, samples)?;
            anchors
                .iter()
                .enumerate()
                .filter_map(|(i, anchor)| anchor.map(|a| (i, (x - a).abs())))
                .min_by(|(_, a), (_, b)| a.total_cmp(b))
                .ok_or("no character to align")?
                .0
        };
        spans[last].ink.push(InkRange {
            stroke,
            start,
            end: length,
        });
        first = limit;
    }
    Ok(spans)
}
