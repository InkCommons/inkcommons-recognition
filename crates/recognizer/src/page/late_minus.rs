//! A minus added after a digit can be mistaken for a crossbar.
//! Try reading that isolated sign before the digit without changing the ink.
use super::{signed_power, Node};
use crate::math::MathCandidate;
use crate::Ink;
use inkcommons_math::Relation;

pub(super) fn attachment(ink: &Ink) -> Option<Relation> {
    let [base, digit, sign] = ink.strokes.as_slice() else {
        return None;
    };
    let a = Node::new(base).ok()?;
    let b = Node::new(digit).ok()?;
    let bar = Node::new(sign).ok()?;
    // A drifting dot and a crossbar touching a digit are not detached signs.
    if bar.w() < b.h() / 3. {
        return None;
    }
    if signed_power::raised_boxes(a, bar, b) {
        return Some(Relation::Sup);
    }
    #[cfg(feature = "math-late-row")]
    if super::row::aligned_boxes(a, bar, b)
        && bar.w() <= 1.5 * b.h()
        && a.gap(bar) <= 1.5 * b.h()
        && bar.gap(b) <= b.h()
    {
        return Some(Relation::Right);
    }
    None
}

pub(super) fn matches(ink: &Ink, c: &MathCandidate, edge: Relation) -> bool {
    if c.symbols.len() != 3 || !signed_power::chain(c, edge) {
        return false;
    }
    match edge {
        Relation::Sup => signed_power::raised(ink, &c.symbols),
        #[cfg(feature = "math-late-row")]
        Relation::Right => {
            matches!(c.symbols[0].label.as_bytes(), [b] if b.is_ascii_alphanumeric())
                && super::row::aligned(ink, c)
        }
        _ => false,
    }
}

pub(super) fn recover(
    ink: &Ink,
    strokes: &[u32],
    n: usize,
    prior_weight: Option<f32>,
    list: &mut Vec<MathCandidate>,
    decode: impl FnOnce(&[u32]) -> Option<Vec<MathCandidate>>,
) {
    let [base, digit, sign] = strokes else { return };
    let limit = n.min(16);
    if !prior_weight.is_some_and(|w| w > 0.) || list.is_empty() || list.len() >= limit {
        return;
    }
    let Some(edge) = attachment(ink) else { return };
    if list.iter().any(|c| matches(ink, c, edge)) {
        return;
    }
    // The decoder consumes page indices and returns indices in its own
    // order. Only whole, assigned symbols can contribute an alternative.
    let Some(replay) = decode(&[*base, *sign, *digit]) else {
        return;
    };
    let mut slot = 1;
    for mut c in replay {
        if list.len() >= limit || slot > 2 {
            break;
        }
        if c.score <= 0. || !c.unassigned.is_empty() {
            continue;
        }
        for r in c.symbols.iter_mut().flat_map(|s| &mut s.ink) {
            r.stroke = match r.stroke {
                1 => 2,
                2 => 1,
                other => other,
            };
        }
        if !matches(ink, &c, edge)
            || c.symbols[1].score < 0.5
            || c.symbols[2].score < f64::from(crate::math_parse::COMBINED_FLOOR)
            || list.iter().any(|old| old.latex == c.latex)
        {
            continue;
        }
        // Keep the original leader and all scores. Only the new aggregate
        // score is bounded by the two surrounding readings.
        let lower = list.get(slot).map_or(0., |next| next.score);
        c.score = c.score.clamp(lower, list[slot - 1].score);
        list.insert(slot, c);
        slot += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::{MathRelation, MathSymbol};
    use crate::{InkRange, Point, Stroke};

    fn sample() -> Ink {
        let path = |xy: &[(f32, f32)]| Stroke {
            points: xy.iter().map(|&(x, y)| Point::new(x, y)).collect(),
        };
        Ink {
            strokes: vec![
                path(&[(0., 10.), (4., 20.)]),
                path(&[(10., 5.), (11., 4.), (11., 6.), (11., 8.)]),
                path(&[(6., 6.), (7., 6.), (9., 6.)]),
            ],
        }
    }

    fn reading(base: &str, score: f64, raised: bool) -> MathCandidate {
        let mut c = MathCandidate {
            score,
            symbols: [base, "-", "1"]
                .iter()
                .enumerate()
                .map(|(i, label)| MathSymbol {
                    label: label.to_string(),
                    score: 0.9,
                    alternatives: vec![],
                    ink: vec![InkRange {
                        stroke: if raised { i as u32 } else { [0, 2, 1][i] },
                        start: 0,
                        end: [2, 3, 4][i],
                    }],
                })
                .collect(),
            relations: vec![
                MathRelation {
                    parent: 0,
                    child: 1,
                    relation: if raised {
                        Relation::Sup
                    } else {
                        Relation::Right
                    },
                },
                MathRelation {
                    parent: 1,
                    child: 2,
                    relation: Relation::Right,
                },
            ],
            unassigned: vec![],
            latex: String::new(),
            mathml: String::new(),
        };
        let graph = crate::math_parse::candidate_graph(&c);
        c.latex = graph.canonical_latex().unwrap();
        c.mathml = graph.mathml().unwrap();
        c
    }

    #[test]
    fn replays_non_contiguous_page_ids_and_keeps_region_local_ownership() {
        let ink = sample();
        let original = vec![reading("g", 0.8, false), reading("y", 0.4, false)];
        let mut list = original.clone();
        recover(&ink, &[2, 5, 8], 16, Some(0.25), &mut list, |ids| {
            assert_eq!(ids, &[2, 8, 5]);
            let power = reading("g", 0.99, true);
            Some(vec![
                power.clone(),
                power,
                reading("y", 0.1, true),
                reading("9", 0.05, true),
            ])
        });
        assert_eq!(list.len(), 4);
        assert_eq!(list[0], original[0]);
        assert_eq!(list[3], original[1]);
        assert_eq!(list[1].score, 0.8);
        assert_eq!(list[2].score, 0.4);
        for c in &list[1..3] {
            assert!(matches(&ink, c, Relation::Sup));
            for (s, i) in c.symbols.iter().zip([0, 2, 1]) {
                assert_eq!(s.ink[0].stroke, i as u32);
                assert_eq!(s.ink[0].end as usize, ink.strokes[i].points.len());
            }
        }
        recover(&ink, &[2, 5, 8], 16, Some(0.25), &mut list, |_| {
            panic!("already present")
        });
    }

    #[test]
    fn no_replay_for_unranked_full_or_non_separated_input() {
        let ink = sample();
        let mut list = vec![reading("x", 0.8, false)];
        for weight in [None, Some(0.), Some(-0.2)] {
            recover(&ink, &[0, 1, 2], 16, weight, &mut list, |_| {
                panic!("no positive prior")
            });
        }
        for limit in [0, 1, 16, 20] {
            let mut full = vec![list[0].clone(); limit.clamp(1, 16)];
            recover(&ink, &[0, 1, 2], limit, Some(0.25), &mut full, |_| {
                panic!("full list")
            });
        }
        for case in 0..5 {
            let mut changed = sample();
            let sign = &mut changed.strokes[2].points;
            match case {
                0 => {
                    for (i, p) in sign.iter_mut().enumerate() {
                        p.x = 7. + i as f32 * 0.1;
                    }
                }
                1 => sign[2].x = 10.,
                2 => sign[2].y = 7.,
                3 => changed.strokes[1].points[3].y = 10.,
                _ => changed.strokes.swap(1, 2),
            }
            recover(&changed, &[0, 1, 2], 16, Some(0.25), &mut list, |_| {
                panic!("bad geometry")
            });
        }
    }

    #[test]
    fn only_a_supported_whole_power_can_fill_the_last_slot() {
        let ink = sample();
        let mut list = vec![reading("x", 0.8, false)];
        for case in 0..6 {
            let mut c = reading("x", 0.5, true);
            match case {
                0 => c.symbols[1].score = 0.49,
                1 => c.symbols[2].score = 0.001,
                2 => c.symbols[0].ink[0].start = 1,
                3 => c.relations[1].relation = Relation::Sub,
                4 => c.unassigned.push(c.symbols[1].ink[0]),
                _ => c.score = 0.,
            }
            recover(&ink, &[2, 5, 8], 2, Some(0.25), &mut list, |_| {
                Some(vec![c])
            });
            assert_eq!(list.len(), 1);
        }
        recover(&ink, &[2, 5, 8], 2, Some(0.25), &mut list, |_| {
            Some(vec![reading("x", 0.5, true), reading("y", 0.4, true)])
        });
        assert_eq!(list.len(), 2);
    }

    #[cfg(feature = "math-late-row")]
    #[test]
    fn a_full_size_aligned_digit_accepts_a_row_and_rejects_a_power() {
        let mut ink = sample();
        ink.strokes[1].points = [(10., 12.), (11., 10.), (11., 15.), (11., 20.)]
            .into_iter()
            .map(|(x, y)| Point::new(x, y))
            .collect();
        ink.strokes[2].points = [5., 7., 9.]
            .into_iter()
            .map(|x| Point::new(x, 15.))
            .collect();
        assert_eq!(attachment(&ink), Some(Relation::Right));
        let mut other = reading("x", 0.9, false);
        other.symbols[1].label = "+".into();
        let graph = crate::math_parse::candidate_graph(&other);
        other.latex = graph.canonical_latex().unwrap();
        other.mathml = graph.mathml().unwrap();
        let mut list = vec![other.clone()];
        let mut row = reading("x", 0.6, false);
        row.symbols[1].ink[0].stroke = 1;
        row.symbols[2].ink[0].stroke = 2;
        recover(&ink, &[8, 3, 5], 16, Some(0.25), &mut list, |order| {
            assert_eq!(order, &[8, 5, 3]);
            Some(vec![reading("x", 0.8, true), row])
        });
        assert_eq!(list, [other, reading("x", 0.6, false)]);
        recover(&ink, &[8, 3, 5], 16, Some(0.25), &mut list, |_| {
            panic!("already present")
        });
        for stroke in &mut ink.strokes[1..] {
            for p in &mut stroke.points {
                p.x += 30.;
            }
        }
        assert_eq!(attachment(&ink), None);
    }

    #[cfg(feature = "math-late-rank")]
    mod ranking {
        use super::*;
        use crate::page::late_rank::prefer;

        fn nine() -> (Ink, Vec<MathCandidate>) {
            let mut ink = sample();
            ink.strokes[0].points = [
                (4., 11.),
                (2., 10.),
                (0., 11.),
                (2., 13.),
                (4., 11.),
                (4., 16.),
                (2., 19.),
                (0., 20.),
            ]
            .into_iter()
            .map(|(x, y)| Point::new(x, y))
            .collect();
            let make = |label, score| {
                let mut c = reading(label, score, true);
                c.symbols[0].ink[0].end = ink.strokes[0].points.len() as u32;
                c.symbols[1].ink[0].stroke = 2;
                c.symbols[2].ink[0].stroke = 1;
                c
            };
            let mut first = make("g", 0.9);
            let mut digit = first.symbols.pop().unwrap();
            digit.label = "7".into();
            digit.ink.append(&mut first.symbols[1].ink);
            first.symbols[1] = digit;
            first.relations.pop();
            let graph = crate::math_parse::candidate_graph(&first);
            first.latex = graph.canonical_latex().unwrap();
            first.mathml = graph.mathml().unwrap();
            let list = vec![first, make("g", 0.8), make("9", 0.7), make("y", 0.5)];
            (ink, list)
        }

        #[test]
        fn move_only_the_supported_graph_and_a_replayed_rival() {
            let (ink, mut list) = nine();
            let original = list.clone();
            prefer(&ink, Some(0.25), 2, &mut list);
            let mut best = original[2].clone();
            best.score = 0.9;
            let mut rival = original[1].clone();
            rival.score = 0.5;
            assert_eq!(
                list,
                [best, original[0].clone(), original[3].clone(), rival]
            );
            let mut old = original.clone();
            prefer(&ink, Some(0.25), old.len(), &mut old);
            assert_eq!(old[1], original[0]);
            assert_eq!(old[2..], [original[1].clone(), original[3].clone()]);
        }

        #[test]
        fn a_weak_nine_can_reach_second_but_never_first() {
            let (ink, mut list) = nine();
            list[2].symbols[0].score = 0.001;
            let first = list[0].clone();
            prefer(&ink, Some(0.25), 2, &mut list);
            assert_eq!(list[0], first);
            assert_eq!(list[1].symbols[0].label, "9");
            assert_eq!(list[1].symbols[0].score, 0.001);
            assert_eq!(list[2].symbols[0].label, "g");
        }

        #[test]
        fn reject_ambiguous_gaps_attachments_ranges_and_weak_suffixes() {
            for case in 0..10 {
                let (mut ink, mut list) = nine();
                let mut weight = Some(0.25);
                match case {
                    0 => weight = None,
                    1 => weight = Some(0.),
                    2 => ink.strokes[2].points[2].x = 9.99,
                    3 => list[0].relations[0].relation = Relation::Above,
                    4 => list[0].symbols[1].ink[0].start = 1,
                    5 => list[2].symbols[1].score = 0.49,
                    6 => list[2].symbols[2].score = 0.49,
                    7 => list[2].symbols[2].ink[0].end -= 1,
                    8 => list[2].relations[0].relation = Relation::Right,
                    _ => {
                        ink.strokes[0].points.push(Point::new(-1., 19.5));
                        for c in &mut list {
                            c.symbols[0].ink[0].end += 1;
                        }
                    }
                }
                let old = list.clone();
                prefer(&ink, weight, 2, &mut list);
                assert_eq!(list, old, "case {case}");
            }
        }
    }
}
