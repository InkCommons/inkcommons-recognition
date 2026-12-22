//! Protect a visually strong subtraction from a prior-induced superscript.
use super::{MathCandidate, Region, Relation};

pub(super) fn limit(region: &Region, readings: &[MathCandidate], factors: &mut [f64]) {
    let Some((i, row)) = readings
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.score.total_cmp(&b.1.score))
    else {
        return;
    };
    if row.symbols.len() < 6
        || !row.unassigned.is_empty()
        || !row
            .relations
            .iter()
            .all(|e| e.relation == Relation::Right && e.child == e.parent + 1)
        || readings
            .iter()
            .any(|c| c.score == row.score && c.latex != row.latex)
    {
        return;
    }
    let decisions = (region.pairs.len() + row.symbols.len() + row.relations.len()) as f64;
    let ceiling = factors[i];
    for (script, factor) in readings.iter().zip(factors) {
        if script.score <= 0.
            || script.score >= row.score
            || script.score * *factor < row.score * ceiling
            || !script.unassigned.is_empty()
            || script.symbols != row.symbols
        {
            continue;
        }
        // Both canonical graphs are trees. Require the exact same chain
        // except for one Sup edge. Canonical edge order need not match.
        let mut changed = script
            .relations
            .iter()
            .filter(|e| e.relation != Relation::Right);
        let Some(edge) = changed.next() else { continue };
        if edge.relation != Relation::Sup
            || changed.next().is_some()
            || !script.relations.iter().all(|e| e.child == e.parent + 1)
        {
            continue;
        }
        // All merge, glyph and other edge scores cancel. Undo the
        // geometric mean to require at least 3:1 odds on this edge.
        if (row.score / script.score).ln() * decisions >= 3_f64.ln()
            && aligned(region, row, edge.child as usize)
        {
            *factor = ceiling;
        }
    }
}

// Use the digits on both sides of the equality for height and baseline.
// A descending letter is an unreliable guide to the height of a row.
fn aligned(region: &Region, row: &MathCandidate, sign: usize) -> bool {
    if sign < 2 || sign + 3 >= row.symbols.len() {
        return false;
    }
    let symbols = &row.symbols[sign - 2..=sign + 3];
    let digit = |i: usize| matches!(symbols[i].label.as_bytes(), [b'0'..=b'9']);
    if !digit(0)
        || !matches!(symbols[1].label.as_bytes(), [b'a'..=b'z' | b'A'..=b'Z'])
        || symbols[2].label != "-"
        || symbols[2].ink.len() != 1
        || !digit(3)
        || symbols[4].label != "="
        || !digit(5)
    {
        return false;
    }
    let bounds = |i: usize| {
        symbols[i]
            .ink
            .iter()
            .flat_map(|r| {
                &region.ink.strokes[region.strokes[r.stroke as usize] as usize].points
                    [r.start as usize..r.end as usize]
            })
            .fold(
                (
                    f32::INFINITY,
                    f32::INFINITY,
                    f32::NEG_INFINITY,
                    f32::NEG_INFINITY,
                ),
                |(l, t, r, b), p| (l.min(p.x), t.min(p.y), r.max(p.x), b.max(p.y)),
            )
    };
    let (a, t, _, b) = bounds(0);
    let (x, v, r, w) = bounds(1);
    let (left, top, right, bottom) = bounds(2);
    let (l1, t1, r1, b1) = bounds(3);
    let (le, te, re, be) = bounds(4);
    let (l2, t2, _, b2) = bounds(5);
    let h = (b - t).min(b1 - t1).min(b2 - t2);
    let axis = (top + bottom) * 0.5;
    let width = right - left;
    h > 0.
        && a < x
        && r < left
        && right < l1
        && r1 < le
        && re < l2
        && width >= 0.2 * h
        && width <= h
        && bottom - top <= 0.2 * width
        && t.max(t1).max(t2) - t.min(t1).min(t2) <= 0.25 * h
        && b.max(b1).max(b2) - b.min(b1).min(b2) <= 0.25 * h
        && axis > v.max(t).max(t1)
        && axis < w.min(b).min(b1)
        && te < axis
        && axis < be
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        math::{MathRelation, MathSymbol},
        Ink, InkRange, Point, Stroke,
    };
    use inkcommons_math::LabelGraph;

    fn reading(latex: &str, score: f64) -> MathCandidate {
        let graph = LabelGraph::from_latex(latex).unwrap();
        MathCandidate {
            score,
            symbols: graph
                .symbols
                .iter()
                .enumerate()
                .map(|(i, s)| MathSymbol {
                    label: s.symbol.latex().into(),
                    ink: vec![InkRange {
                        stroke: i as u32,
                        start: 0,
                        end: 2,
                    }],
                    score: 0.99,
                    alternatives: vec![],
                })
                .collect(),
            relations: graph
                .edges
                .iter()
                .rev()
                .map(|e| MathRelation {
                    parent: e.parent as u32,
                    child: e.child as u32,
                    relation: e.relation,
                })
                .collect(),
            unassigned: vec![],
            latex: graph.canonical_latex().unwrap(),
            mathml: graph.mathml().unwrap(),
        }
    }

    fn ink() -> Ink {
        // Unrelated page strokes between each glyph.
        let mut ink = Ink { strokes: vec![] };
        for (x, y, u, v) in [
            (0., 0., 14., 24.),
            (12., 12., 32., 41.),
            (35., 18., 45., 18.),
            (48., 2., 62., 26.),
            (64., 16., 74., 21.),
            (78., 3., 92., 27.),
        ] {
            ink.strokes.push(Stroke {
                points: vec![Point::new(-1., -1.)],
            });
            ink.strokes.push(Stroke {
                points: vec![Point::new(x, y), Point::new(u, v)],
            });
        }
        ink
    }

    fn factors(ink: &Ink, script: MathCandidate) -> [f64; 3] {
        let row = reading("2g-4=7", 0.98);
        let other = reading("2g-4=1", 0.73);
        let mut f = [0.8, 0.5, 0.62];
        let region = Region {
            ink,
            strokes: &[1, 3, 5, 7, 9, 11],
            pairs: &[],
            scale: 1.,
        };
        limit(&region, &[script, row, other], &mut f);
        f
    }

    #[test]
    fn only_a_strong_single_edge_inversion_changes() {
        let script = reading("2g^{-4=7}", 0.84);
        assert_eq!(factors(&ink(), script.clone()), [0.5, 0.5, 0.62]);
        let mut range = script.clone();
        range.symbols[1].ink[0].end = 1;
        for other in [
            range,
            reading("2g^{-4=1}", 0.84),
            reading("2g^{-4}=7", 0.84),
            reading("2g^{-4=7}", 0.97),
            reading("2g^{-4=7}", 0.99),
        ] {
            assert_eq!(factors(&ink(), other), [0.8, 0.5, 0.62]);
        }
    }

    #[test]
    fn zero_weight_leaves_the_fixed_pool_intact() {
        let ink = ink();
        let region = Region {
            ink: &ink,
            strokes: &[1, 3, 5, 7, 9, 11],
            pairs: &[],
            scale: 1.,
        };
        let prior = crate::math_prior::LatexPrior::build(["2 g ^ { - 4 = 7 }"; 10]);
        let original = [reading("2g-4=7", 0.98), reading("2g^{-4=7}", 0.84)];
        let mut pool = original.clone();
        super::super::rescore(
            &mut pool,
            &super::super::Rescoring {
                prior: &prior,
                weight: 0.,
            },
            &region,
        );
        assert_eq!(pool, original);
    }

    #[test]
    fn identical_padding_preserves_edge_odds() {
        for terms in [0, 3, 12] {
            let mut ink = ink();
            let suffix = "+8".repeat(terms);
            for i in 0..suffix.len() {
                let x = 96. + (i as f32 * 18.);
                ink.strokes.push(Stroke {
                    points: vec![Point::new(-1., -1.)],
                });
                ink.strokes.push(Stroke {
                    points: vec![Point::new(x, 0.), Point::new(x + 12., 24.)],
                });
            }
            let ids: Vec<_> = (1..ink.strokes.len() as u32).step_by(2).collect();
            let region = Region {
                ink: &ink,
                strokes: &ids,
                pairs: &[],
                scale: 1.,
            };
            let row = reading(&format!("2g-4=7{suffix}"), 0.98);
            let n = (row.symbols.len() + row.relations.len()) as f64;
            for (odds, expected) in [(2_f64, 0.8), (4_f64, 0.5)] {
                let script = reading(
                    &format!("2g^{{-4=7{suffix}}}"),
                    row.score / odds.powf(1. / n),
                );
                let mut factors = [0.5, 0.8];
                limit(&region, &[row.clone(), script], &mut factors);
                assert_eq!(factors, [0.5, expected]);
            }
        }
    }

    #[test]
    fn preserve_raised_suffix_and_ambiguous_signs() {
        for (from, to, dy) in [(5, 11, -14.), (5, 5, -12.), (9, 9, 10.), (11, 11, 9.)] {
            let mut page = ink();
            for s in &mut page.strokes[from..=to] {
                for p in &mut s.points {
                    p.y += dy;
                }
            }
            assert_eq!(factors(&page, reading("2g^{-4=7}", 0.84)), [0.8, 0.5, 0.62]);
        }
        for end in [35.1, 48.] {
            let mut page = ink();
            page.strokes[5].points[1].x = end;
            assert_eq!(factors(&page, reading("2g^{-4=7}", 0.84)), [0.8, 0.5, 0.62]);
        }
    }
}
