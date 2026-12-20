//! Geometry-only second opinion for a joined final letter. It does not
//! change scores, append candidates or alter the original recognition.
use super::{supports, BeamOptions, CtcRecognizer, Error, Ink, Options, OutputType, Recognition};
use crate::bowl::{Bowl, Evidence, JoinedHint, MAX_POINTS};
use crate::{InkRange, Point, Span};

/// Walk backwards from a descender. Require a reversal on both sides of
/// each turn, so a clipped leading arc cannot look like the open arm of y.
fn turn(p: &[Point], end: usize, sign: f64, threshold: f64) -> Option<usize> {
    let mut at = end;
    let height = |i: usize| sign * f64::from(p[i].y);
    for i in (0..end).rev() {
        if height(i) >= height(at) {
            at = i;
        } else if height(at) - height(i) >= threshold {
            return (height(at) - height(end) >= threshold).then_some(at);
        }
    }
    None
}

fn ending(p: &[Point]) -> Option<Evidence> {
    if p.len() > MAX_POINTS || p.iter().any(|q| !q.x.is_finite() || !q.y.is_finite()) {
        return None;
    }
    let low = (0..p.len()).max_by(|&a, &b| p[a].y.total_cmp(&p[b].y))?;
    let top = p.iter().map(|q| q.y).reduce(f32::min)?;
    let threshold = (f64::from(p[low].y) - f64::from(top)) * 0.1;
    if threshold <= 0. {
        return None;
    }
    // A forward scan can mistake the preceding letter's exit for the
    // bowl. Stop at the last upper arc that leads into the long descent.
    let tip = turn(p, low, -1., threshold)?;
    let bottom = turn(p, tip, 1., threshold)?;
    let start = turn(p, bottom, -1., threshold)?;
    let depth = f64::from(p[bottom].y) - f64::from(p[tip].y);
    if f64::from(p[low].y) - f64::from(p[bottom].y) < depth {
        return None;
    }
    let left = (start..bottom).min_by(|&a, &b| p[a].x.total_cmp(&p[b].x))?;
    if p[left].x >= p[tip].x {
        return None;
    }
    Bowl { left, bottom, tip }.measure(p, start)
}

fn alternative(text: &str) -> Option<(String, char)> {
    if text.chars().take(129).count() > 128 {
        return None;
    }
    let word = text.rsplit(char::is_whitespace).next()?;
    if word.chars().count() < 2 || !word.chars().all(|c| c.is_alphabetic() && c.is_lowercase()) {
        return None;
    }
    let mut other = text.to_owned();
    let letter = match other.pop()? {
        'g' => 'y',
        'y' => 'g',
        _ => return None,
    };
    other.push(letter);
    Some((other, letter))
}

// Dense alignments have exactly one span per scalar. The preceding letter
// must share the same stroke up to the boundary, with at most one shared point.
fn suffix(spans: &[Span]) -> Option<InkRange> {
    let [.., previous, last] = spans else {
        return None;
    };
    let [range] = last.ink.as_slice() else {
        return None;
    };
    previous
        .ink
        .iter()
        .any(|r| {
            r.stroke == range.stroke
                && r.start < range.start
                && r.end.checked_sub(range.start).is_some_and(|n| n <= 1)
        })
        .then_some(*range)
}

fn hint(ink: &Ink, best: &str, align: impl Fn(&str) -> Option<InkRange>) -> Option<JoinedHint> {
    let (text, letter) = alternative(best)?;
    // Both hypotheses must assign the same stroke ending to the
    // final letter. Only inspect the intersection of their ranges.
    let mut range = align(best)?;
    let other = align(&text)?;
    if range.stroke != other.stroke || range.end != other.end {
        return None;
    }
    range.start = range.start.max(other.start);
    let p = &ink.strokes.get(range.stroke as usize)?.points;
    if range.end as usize != p.len() {
        return None;
    }
    let evidence = ending(p.get(range.start as usize..)?)?;
    supports(evidence, letter).then_some(JoinedHint {
        text,
        range,
        evidence,
    })
}

impl CtcRecognizer {
    /// Ordinary beam result plus an optional geometric hint for a joined
    /// terminal g or y, even if its alternative was pruned. A hint is for
    /// user review, never a calibrated probability. Auto or Text only.
    pub fn recognize_with_joined_hint(
        &self,
        ink: &Ink,
        options: &Options,
        beam: BeamOptions<'_>,
    ) -> Result<(Recognition, Option<JoinedHint>), Error> {
        let encoded = self.encode(ink, options)?;
        let result = encoded.decode(ink, beam)?;
        if !matches!(options.output_type, OutputType::Auto | OutputType::Text)
            || beam.lexicon.is_some()
            || encoded.line.features.rows.len() > 4096
        {
            return Ok((result, None));
        }
        let suggestion = result.best().and_then(|best| {
            hint(ink, &best.text, |target| {
                let mut a = self
                    .alphabet
                    .force_align(
                        &encoded.log_probs,
                        &encoded.line.features.index_map,
                        encoded.line.ink(ink),
                        target,
                    )
                    .ok()?;
                encoded.line.restore(&mut a.spans);
                suffix(&a.spans)
            })
        });
        Ok((result, suggestion))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SpanKind;

    // Vary only the upper opening, keeping the join and lower loop fixed.
    fn joined(reach: f32) -> Vec<Point> {
        [
            (-4., 0.),
            (-3., 1.),
            (-2., 0.),
            (-1., 2.),
            (reach, 0.),
            (0., 0.),
            (0., 1.),
            (1., 2.),
            (2., 0.),
            (2., 5.),
            (1., 6.),
            (0., 5.),
            (2., 3.),
        ]
        .map(|(x, y)| Point::new(x, y))
        .to_vec()
    }

    #[test]
    fn ignore_the_previous_arch_and_measure_the_last_one() {
        for (reach, closed, open) in [
            (2., true, false),
            (1.6, true, false),
            (1., false, false),
            (0., false, true),
        ] {
            let p = joined(reach);
            let scaled: Vec<_> = p
                .iter()
                .flat_map(|q| [Point::new(q.x * 4. + 8., q.y * 4. - 10.); 2])
                .collect();
            for points in [&p, &scaled] {
                let e = ending(points).unwrap();
                assert_eq!(supports(e, 'g'), closed);
                assert_eq!(supports(e, 'y'), open);
                assert_eq!(e.contact, reach == 2.);
                assert!(!supports(e, '9'));
            }
        }
    }

    #[test]
    fn incomplete_or_unsafe_arcs_cannot_vote() {
        let mut p = joined(2.);
        assert!(ending(&p[4..]).is_none()); // no reversal before the start
        let mut crossing = p.clone();
        crossing.last_mut().unwrap().x = 3.;
        let weak = ending(&crossing).unwrap();
        assert!(!supports(weak, 'g') && !supports(weak, 'y'));
        let nine = ending(&p[..11]).unwrap(); // no return
        assert!(!supports(nine, 'g') && !supports(nine, 'y'));
        assert!(ending(&[]).is_none());
        assert!(ending(&[p[0]; 10]).is_none());
        p[0].y = f32::NAN;
        assert!(ending(&p).is_none());
        let mut many = vec![Point::new(0., 0.); MAX_POINTS];
        many.extend(joined(2.));
        assert!(ending(&many).is_none());
    }

    #[test]
    fn replace_only_a_joined_word_ending_even_without_a_beam_runner_up() {
        assert_eq!(alternative("9 ky"), Some(("9 kg".into(), 'g')));
        assert_eq!(alternative("ékg"), Some(("éky".into(), 'y')));
        for text in [
            "", "g", "a y", "kg ", "kg.", "99", "k9", "9g", "k_y", "a9y", "Ky", "kg2",
        ] {
            assert_eq!(alternative(text), None);
        }
        assert!(alternative(&"gy".repeat(65)).is_none());
    }

    #[test]
    fn require_adjacent_ranges_on_one_physical_stroke() {
        let range = InkRange {
            stroke: 1,
            start: 5,
            end: 15,
        };
        let check = |stroke, end, ink| {
            suffix(&[
                Span {
                    kind: SpanKind::Character,
                    chars: 0..1,
                    ink: vec![InkRange {
                        stroke,
                        start: 0,
                        end,
                    }],
                },
                Span {
                    kind: SpanKind::Character,
                    chars: 1..2,
                    ink,
                },
            ])
        };
        assert_eq!(check(1, 5, vec![range]), Some(range));
        assert_eq!(check(1, 6, vec![range]), Some(range));
        assert_eq!(check(0, 5, vec![range]), None);
        assert_eq!(check(1, 4, vec![range]), None);
        assert_eq!(check(1, 7, vec![range]), None);
        assert_eq!(check(1, 5, vec![]), None);
        assert_eq!(check(1, 5, vec![range, range]), None);
    }

    #[test]
    fn both_alignments_must_cover_the_complete_ending() {
        let ink = Ink {
            strokes: vec![crate::Stroke { points: joined(2.) }],
        };
        let winner = InkRange {
            stroke: 0,
            start: 1,
            end: 13,
        };
        let second = InkRange { start: 3, ..winner };
        let check = |other| {
            hint(&ink, "9 ky", |s| match s {
                "9 ky" => Some(winner),
                "9 kg" => other,
                _ => panic!("unexpected alignment"),
            })
        };
        let h = check(Some(second)).unwrap();
        assert_eq!(h.text, "9 kg");
        assert_eq!(h.range, second);
        assert!(check(None).is_none());
        assert!(check(Some(InkRange {
            stroke: 1,
            ..second
        }))
        .is_none());
        assert!(check(Some(InkRange { end: 12, ..second })).is_none());
        assert!(check(Some(InkRange { start: 4, ..second })).is_none());
        assert!(hint(&ink, "kg", |_| Some(second)).is_none());
        assert!(hint(&ink, "ky", |_| Some(InkRange { end: 12, ..second })).is_none());
        let open = Ink {
            strokes: vec![crate::Stroke { points: joined(0.) }],
        };
        assert_eq!(hint(&open, "kg", |_| Some(second)).unwrap().text, "ky");
    }
}
