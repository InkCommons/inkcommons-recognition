use super::Alphabet;
use crate::{Candidate, InkRange, Span, SpanKind};
use std::slice::ChunksExact;

pub(super) fn log_add(a: f64, b: f64) -> f64 {
    if a == f64::NEG_INFINITY {
        return b;
    }
    if b == f64::NEG_INFINITY {
        return a;
    }
    a.max(b) + (-(a - b).abs()).exp().ln_1p()
}

impl Alphabet {
    // Both algorithms traverse the same states: blank, first scalar, blank,
    // second scalar, ..., blank. Forward sums all paths to each state.
    // Viterbi keeps the best predecessor for traceback instead.
    pub(super) fn trellis(
        &self,
        rows: ChunksExact<'_, f32>,
        text: &str,
        path: Option<&mut [usize]>,
    ) -> Result<f64, &'static str> {
        let mut states = vec![self.blank];
        for c in text.chars() {
            let class = *self
                .indices
                .get(&c)
                .ok_or("character absent from CTC alphabet")?;
            states.extend([class, self.blank]);
        }
        let n = states.len();
        let frames = rows.len();
        let mut back = Vec::new();
        if path.is_some() {
            let size = n.checked_mul(frames).ok_or("alignment too large")?;
            back.try_reserve_exact(size)
                .map_err(|_| "alignment too large")?;
            back.resize(size, 0u8);
        }

        let mut scores = vec![f64::NEG_INFINITY; n];
        scores[0] = 0.0;
        for (t, row) in rows.enumerate() {
            // Right to left so all predecessors still hold the previous row.
            for s in (0..n).rev() {
                let mut score = scores[s];
                // Skip an intervening blank only between distinct letters.
                let skip = s >= 2 && states[s] != self.blank && states[s] != states[s - 2];
                let steps = if skip { 2 } else { s.min(1) };
                for step in 1..=steps {
                    let prev = scores[s - step];
                    if path.is_none() {
                        score = log_add(score, prev);
                    } else if prev > score {
                        score = prev;
                        back[t * n + s] = step as u8;
                    }
                }
                scores[s] = score + f64::from(row[states[s]]);
            }
        }
        let last = n - 1;
        let Some(path) = path else {
            return Ok(if last == 0 {
                scores[0]
            } else {
                log_add(scores[last], scores[last - 1])
            });
        };

        let mut s = last;
        if s > 0 && scores[s - 1] > scores[s] {
            s -= 1;
        }
        let score = scores[s];
        if !score.is_finite() {
            return Err("no possible CTC alignment");
        }
        for t in (0..frames).rev() {
            path[t] = states[s];
            s -= usize::from(back[t * n + s]);
        }
        Ok(score)
    }

    pub(super) fn collapse(
        &self,
        path: impl IntoIterator<Item = usize>,
        index_map: &[[u32; 2]],
        score: f64,
    ) -> Candidate {
        let mut previous = self.blank;
        let mut text = String::new();
        let mut spans = Vec::new();
        for (class, &[stroke, point]) in path.into_iter().zip(index_map) {
            if let Some(c) = self.classes[class] {
                if class != previous {
                    text.push(c);
                    let start = spans.len() as u32;
                    spans.push(Span {
                        kind: SpanKind::Character,
                        chars: start..start + 1,
                        ink: Vec::new(),
                    });
                }
                // A run can cross a pen lift. Within one stroke, include the
                // points between samples and coalesce repeated source indices.
                let ranges = &mut spans.last_mut().unwrap().ink;
                if let Some(range) = ranges.last_mut().filter(|r| r.stroke == stroke) {
                    range.end = point + 1;
                } else {
                    ranges.push(InkRange {
                        stroke,
                        start: point,
                        end: point + 1,
                    });
                }
            }
            previous = class;
        }
        Candidate { text, score, spans }
    }
}
