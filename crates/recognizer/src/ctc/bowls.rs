//! Optional isolated-stroke tie-break and joined-letter diagnostic.
mod joined;
use super::CtcRecognizer;
use crate::bowl::{detect, Evidence};
use crate::decode::{BeamOptions, OutputType};
use crate::{Candidate, Error, Ink, Options, Recognition, SpanKind};

// Conservative geometric prior. A clockwise lower loop with a substantial
// rise back towards the baseline distinguishes these cursive hands from a
// typical 9. Abstain on the middle range of upper openings.
fn supports(e: Evidence, letter: char) -> bool {
    if e.upper_area > -0.15 || e.lower_area < 0.1 || e.recovery < 0.35 {
        return false;
    }
    match letter {
        'g' => e.contact || e.gap <= 0.35,
        'y' => !e.contact && e.gap >= 0.65,
        _ => false,
    }
}

// Sparse CTC spans are emissions, not glyph outlines. Never crop to one
// emission or attribute a whole joined stroke to one of its letters.
fn stroke(c: &Candidate, at: usize) -> Option<usize> {
    let spans = || c.spans.iter().filter(|s| s.kind == SpanKind::Character);
    let s = spans().find(|s| s.chars.start as usize == at)?;
    let [range] = s.ink.as_slice() else {
        return None;
    };
    if spans().any(|other| {
        other.chars != s.chars
            && other.ink.iter().any(|r| r.stroke == range.stroke)
            && !c
                .text
                .chars()
                .nth(other.chars.start as usize)
                .is_some_and(char::is_whitespace)
    }) {
        return None;
    }
    Some(range.stroke as usize)
}

fn substitution(best: &Candidate, other: &Candidate) -> Option<(usize, char, char)> {
    if best.text.chars().count() != other.text.chars().count() {
        return None;
    }
    let mut differences = best
        .text
        .chars()
        .zip(other.text.chars())
        .enumerate()
        .filter(|(_, (a, b))| a != b);
    let (at, (from, to)) = differences.next()?;
    if differences.next().is_some() || !matches!(from, 'g' | 'y' | '9') || !matches!(to, 'g' | 'y')
    {
        return None;
    }
    // Protect numeric strings and identifiers.
    if from == '9'
        && best
            .text
            .chars()
            .enumerate()
            .any(|(i, c)| i.abs_diff(at) == 1 && !c.is_whitespace())
    {
        return None;
    }
    let id = stroke(best, at)?;
    (stroke(other, at) == Some(id)).then_some((id, from, to))
}

impl CtcRecognizer {
    /// Experimental beam search with upper-bowl evidence for ambiguous
    /// one-stroke g/y readings. A competing 9 also needs optical support
    /// for the letter. Requires at least two candidates in the beam.
    /// No new text is synthesised. Default and debug decoding are unchanged.
    pub fn recognize_with_bowls(
        &self,
        ink: &Ink,
        options: &Options,
        beam: BeamOptions<'_>,
    ) -> Result<Recognition, Error> {
        let encoded = self.encode(ink, options)?;
        let mut result = encoded.decode(ink, beam)?;
        if !matches!(options.output_type, OutputType::Auto | OutputType::Text)
            || encoded.line.features.rows.len() > 4096
            || result.candidates.len() < 2
        {
            return Ok(result);
        }
        rerank(ink, &mut result.candidates, |text| {
            self.alphabet
                .ctc_score(&encoded.log_probs, text)
                .map_err(|msg| Error::Backend(msg.into()))
        })?;
        Ok(result)
    }
}

fn rerank(
    ink: &Ink,
    candidates: &mut [Candidate],
    optical: impl Fn(&str) -> Result<f64, Error>,
) -> Result<(), Error> {
    let best = &candidates[0];
    if best.text.chars().count() > 128 {
        return Ok(());
    }
    for (i, candidate) in candidates.iter().enumerate().skip(1).take(3) {
        if candidate.score * 2. <= best.score {
            break;
        }
        let Some((id, from, to)) = substitution(best, candidate) else {
            continue;
        };
        let points = &ink.strokes[id].points;
        let Some(e) = detect(points).and_then(|b| b.measure(points, 0)) else {
            continue;
        };
        if !supports(e, to) {
            continue;
        }
        if from == '9' && optical(&candidate.text)? <= optical(&best.text)? {
            continue;
        }
        // At most a twofold odds change. Keep spans with their text
        // and renormalise the candidate distribution.
        let norm = 1. + candidate.score;
        candidates[i].score *= 2.;
        candidates[..=i].rotate_right(1);
        for c in candidates {
            c.score /= norm;
        }
        break;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{InkRange, Point, Span, Stroke};

    // The same descender, with a closed, nearly closed, or open upper arc.
    fn sample(start: f32) -> Ink {
        let points = [
            (start, 0.),
            (0., 0.),
            (0., 1.),
            (1., 2.),
            (2., 0.),
            (2., 4.),
            (1., 6.),
            (0., 5.),
            (2., 3.),
        ]
        .into_iter()
        .map(|(x, y)| Point::new(x, y))
        .collect();
        Ink {
            strokes: vec![Stroke { points }],
        }
    }
    fn candidate(text: &str, score: f64) -> Candidate {
        let spans = (0..text.chars().count() as u32)
            .map(|i| Span {
                kind: SpanKind::Character,
                chars: i..i + 1,
                ink: vec![InkRange {
                    stroke: 0,
                    start: i,
                    end: i + 1,
                }],
            })
            .collect();
        Candidate {
            text: text.into(),
            score,
            spans,
        }
    }

    #[test]
    fn ambiguous_g_and_y_follow_the_upper_bowl() {
        for (start, first, second, expected) in [
            (2., "y", "g", "g"),
            (1.6, "y", "g", "g"),
            (1., "y", "g", "y"),
            (0., "g", "y", "y"),
        ] {
            let ink = sample(start);
            let mut list = [candidate(first, 0.55), candidate(second, 0.45)];
            rerank(&ink, &mut list, |_| panic!("no digit")).unwrap();
            assert_eq!(list[0].text, expected);
            assert!(list[0].score >= list[1].score);
            assert!((list[0].score + list[1].score - 1.).abs() < 1e-12);
        }
    }

    #[test]
    fn use_character_offsets_and_move_the_whole_candidate() {
        let mut ink = sample(2.);
        ink.strokes.push(ink.strokes[0].clone());
        let mut list = [
            candidate("é y", 0.4),
            candidate("é v", 0.35),
            candidate("é g", 0.25),
        ];
        for c in &mut list {
            c.spans[0].ink[0].stroke = 1;
        }
        list[2].spans[2].ink[0].end += 1;
        let expected = list[2].spans.clone();
        rerank(&ink, &mut list, |_| panic!("no digit")).unwrap();
        assert_eq!(list[0].text, "é g");
        assert_eq!(list[0].spans, expected);
        assert!(list.windows(2).all(|pair| pair[0].score >= pair[1].score));
        assert!((list.iter().map(|c| c.score).sum::<f64>() - 1.).abs() < 1e-12);
    }

    #[test]
    fn guard_the_digit_even_when_geometry_favours_g() {
        let ink = sample(2.);
        let baseline = [candidate("9", 0.55), candidate("g", 0.45)];
        let mut list = baseline.clone();
        rerank(&ink, &mut list, |t| Ok(if t == "9" { -1. } else { -3. })).unwrap();
        assert_eq!(list, baseline);
        rerank(&ink, &mut list, |t| Ok(if t == "9" { -3. } else { -1. })).unwrap();
        assert_eq!(list[0].text, "g");
        let digit = Ink {
            strokes: vec![Stroke {
                points: ink.strokes[0].points[..7].to_vec(),
            }],
        };
        let mut list = baseline.clone();
        rerank(&digit, &mut list, |_| panic!("no lower return")).unwrap();
        assert_eq!(list, baseline);
    }

    #[test]
    fn abstain_on_joined_letters_numbers_unclear_alignment_or_strong_readings() {
        let ink = sample(2.);
        for (a, b) in [
            ("ay", "ag"),
            ("99", "9g"),
            ("y", "gy"),
            ("z", "g"),
            ("9", "8"),
        ] {
            let mut list = [candidate(a, 0.51), candidate(b, 0.49)];
            // Even separate emissions must not turn a numeric string into letters.
            if a == "99" {
                for c in &mut list {
                    c.spans[0].ink[0].stroke = 1;
                }
            }
            let original = list.clone();
            rerank(&ink, &mut list, |_| panic!("ineligible")).unwrap();
            assert_eq!(list, original);
        }
        let mut list = [candidate("y", 0.9), candidate("g", 0.1)];
        rerank(&ink, &mut list, |_| panic!()).unwrap();
        assert_eq!(list[0].score, 0.9);
        list[0].score = 0.11;
        list[1].spans.clear();
        rerank(&ink, &mut list, |_| panic!()).unwrap();
        assert_eq!(list[0].score, 0.11);
    }
}
