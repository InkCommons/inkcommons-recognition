//! Optional reading-order repair for insertions, stacked fractions and late radicals.
#[cfg(feature = "fraction-order")]
mod fraction_order;
#[cfg(feature = "late-fraction")]
mod late_fraction;
mod radical;
use crate::{
    math::{MathCandidate, MathRecognition},
    math_parse::candidate_graph,
    math_structure, Ink,
};
use inkcommons_math::Relation;

type Bounds = (f32, f32, f32, f32);

// A late pen stroke does not imply a reading-order error. The parser can
// already place a trailing group at the beginning of a horizontal row.
// Check the glyphs' combined bounds, not individual strokes (e.g. dots).
fn already_horizontal(c: &MathCandidate, boxes: &[Bounds]) -> bool {
    if !c.unassigned.is_empty()
        || c.symbols.len() < 2
        || c.relations.iter().any(|e| e.relation != Relation::Right)
    {
        return false;
    }
    let mut previous = f32::NEG_INFINITY;
    for symbol in &c.symbols {
        if symbol.score <= 0.5 {
            return false;
        }
        let (left, right) =
            symbol
                .ink
                .iter()
                .fold((f32::INFINITY, f32::NEG_INFINITY), |(l, r), range| {
                    let b = boxes[range.stroke as usize];
                    (l.min(b.0), r.max(b.2))
                });
        let centre = left * 0.5 + right * 0.5;
        if !centre.is_finite() || centre <= previous {
            return false;
        }
        previous = centre;
    }
    let graph = candidate_graph(c);
    math_structure::violations(&graph) == 0 && math_structure::syntax_violations(&graph) == 0
}

// When a spatial permutation changes the interpretation, reserve the
// last slot for the original first reading if the list has room for two.
fn keep_fallback(out: &mut MathRecognition, first: &MathCandidate, n: usize) {
    if n < 2 || out.candidates.iter().any(|c| c.latex == first.latex) {
        return;
    }
    out.candidates.truncate(n - 1);
    let mut fallback = first.clone();
    if let Some(last) = out.candidates.last() {
        fallback.score = fallback.score.min(last.score);
    }
    out.candidates.push(fallback);
}

struct Geometry {
    bar: Option<usize>,
    // 0 for the bar, 1 for the numerator, 2 for the denominator.
    sides: Vec<u8>,
    order: Vec<usize>,
}

// Sort only when full-height ink was inserted to the left on the same
// baseline. Treat horizontally overlapping strokes as a single column.
// Inside a column, keep capture order, including delayed dots and bars.
fn ordered(boxes: &[Bounds], row: &[usize]) -> Vec<usize> {
    let h = row
        .iter()
        .map(|&i| boxes[i].3 - boxes[i].1)
        .fold(0., f32::max);
    if h <= 0. {
        return row.to_vec();
    }
    let mut ids = row.to_vec();
    ids.sort_by(|&a, &b| boxes[a].0.total_cmp(&boxes[b].0));
    let mut start = 0;
    let mut inverted = false;
    let mut previous: Option<(usize, f32)> = None;
    while start < ids.len() {
        let mut end = start + 1;
        let mut x = boxes[ids[start]].2;
        while end < ids.len() && boxes[ids[end]].0 <= x + 0.035 * h {
            x = x.max(boxes[ids[end]].2);
            end += 1;
        }
        let block = &mut ids[start..end];
        block.sort_unstable();
        if let Some(&j) = block.iter().find(|&&j| boxes[j].3 - boxes[j].1 >= 0.64 * h) {
            let centre = (boxes[j].1 + boxes[j].3) * 0.5;
            if let Some((i, y)) = previous {
                if (y - centre).abs() > 0.35 * h {
                    return row.to_vec();
                }
                if i > j {
                    inverted = true
                }
            }
            previous = Some((j, centre));
        }
        start = end;
    }
    if inverted {
        ids
    } else {
        row.to_vec()
    }
}

fn geometry(boxes: &[Bounds]) -> Option<Geometry> {
    region_geometry(boxes).or_else(|| inserted_column(boxes))
}

// A tall delimiter, fraction or script elsewhere can invalidate a global
// baseline. In that case consider a single splice, never a global sort.
fn inserted_column(boxes: &[Bounds]) -> Option<Geometry> {
    let last = boxes.last()?;
    let (mut left, mut right) = (last.0, last.2);
    // Find the connected component in x containing the last pen stroke.
    // Reject a component spanning an earlier glyph or a delayed mark.
    for _ in 0..boxes.len() {
        let before = (left, right);
        for b in boxes {
            if b.0 <= right && b.2 >= left {
                left = left.min(b.0);
                right = right.max(b.2);
            }
        }
        if before == (left, right) {
            break;
        }
    }
    let cut = boxes.iter().take_while(|b| b.2 < left).count();
    let start = cut + boxes[cut..].iter().take_while(|b| b.0 > right).count();
    let suffix = &boxes[start..];
    if cut == 0
        || cut == start
        || suffix.len() > crate::symbol::SYMBOL_MAX_STROKES
        || suffix.iter().any(|b| b.0 < left || b.2 > right)
    {
        return None;
    }

    // Reuse the row tolerances at a local scale. Compare with a body
    // stroke rather than two tiny dots or a fraction rule.
    let mut heights: Vec<_> = boxes[..start]
        .iter()
        .map(|b| b.3 - b.1)
        .filter(|&h| h > 0.)
        .collect();
    let median = heights.len().saturating_sub(1) / 2;
    if heights.is_empty() {
        return None;
    }
    let typical = *heights.select_nth_unstable_by(median, f32::total_cmp).1;
    let body = suffix
        .iter()
        .max_by(|a, b| (a.3 - a.1).total_cmp(&(b.3 - b.1)))?;
    let h = body.3 - body.1;
    if h < 0.64 * typical
        || right - left > 1.8 * h
        || !boxes[..start].iter().any(|b| {
            let other = b.3 - b.1;
            let scale = h.max(other);
            h.min(other) >= 0.64 * scale
                && ((body.1 - b.1) + (body.3 - b.3)).abs() * 0.5 <= 0.35 * scale
        })
    {
        return None;
    }
    let mut order: Vec<_> = (0..boxes.len()).collect();
    order[cut..].rotate_right(suffix.len());
    Some(Geometry {
        order,
        bar: None,
        sides: Vec::new(),
    })
}

fn region_geometry(boxes: &[Bounds]) -> Option<Geometry> {
    let h = boxes.iter().map(|b| b.3 - b.1).fold(0., f32::max);
    if h <= 0. {
        return None;
    }
    let mut bars = boxes
        .iter()
        .enumerate()
        .filter(|(_, b)| b.2 - b.0 > 1.8 * h && b.3 - b.1 <= 0.18 * (b.2 - b.0));
    let mut order: Vec<usize> = (0..boxes.len()).collect();
    let mut sides = vec![0; boxes.len()];
    let Some((bar, b)) = bars.next() else {
        // A flat line can also receive a forgotten leading character.
        let y = boxes.iter().map(|b| b.1).fold(f32::MAX, f32::min);
        if boxes.iter().any(|b| b.3 - y > 1.45 * h) {
            return None;
        }
        let sorted = ordered(boxes, &order);
        return (sorted != order).then_some(Geometry {
            bar: None,
            order: sorted,
            sides,
        });
    };
    if bars.next().is_some() {
        return None;
    }
    let y = (b.1 + b.3) * 0.5;
    for (i, c) in boxes.iter().enumerate() {
        if i == bar {
            continue;
        }
        let cx = (c.0 + c.2) * 0.5;
        if cx < b.0 - 0.1 * h || cx > b.2 + 0.1 * h {
            return None;
        }
        sides[i] = if c.3 <= y + 0.04 * h && c.1 < y - 0.1 * h {
            1
        } else if c.1 >= y - 0.04 * h && c.3 > y + 0.1 * h {
            2
        } else {
            return None;
        };
    }
    for side in [1, 2] {
        let row: Vec<_> = (0..boxes.len()).filter(|&i| sides[i] == side).collect();
        if row.is_empty() {
            return None;
        }
        for (&slot, id) in row.iter().zip(ordered(boxes, &row)) {
            order[slot] = id
        }
    }
    Some(Geometry {
        bar: Some(bar),
        order,
        sides,
    })
}

impl Geometry {
    fn accepts(&self, c: &MathCandidate) -> bool {
        let Some(bar) = self.bar else { return true };
        let Some(root) = c
            .symbols
            .iter()
            .position(|s| s.label == "-" && s.ink.len() == 1 && s.ink[0].stroke as usize == bar)
        else {
            return false;
        };
        let inline = self.sides.iter().filter(|&&s| s == 0).count() > 1;
        if !inline && root != 0 {
            return false;
        }
        let mut side = vec![0; c.symbols.len()];
        // The layout is a validated canonical tree. Propagate each branch
        // through its descendants, including scripts within either row.
        let mut children = vec![Vec::new(); c.symbols.len()];
        for e in &c.relations {
            children[e.parent as usize].push((e.child as usize, e.relation));
        }
        let mut todo = vec![0];
        while let Some(i) = todo.pop() {
            for &(j, r) in &children[i] {
                side[j] = if i != root {
                    side[i]
                } else {
                    match r {
                        Relation::Above => 1,
                        Relation::Below => 2,
                        Relation::Right if inline => 0,
                        _ => return false,
                    }
                };
                todo.push(j);
            }
        }
        c.unassigned.is_empty()
            && c.symbols
                .iter()
                .zip(side)
                .all(|(s, d)| s.ink.iter().all(|r| self.sides[r.stroke as usize] == d))
            && math_structure::syntax_violations(&candidate_graph(c)) == 0
    }

    fn rank(&self, out: &mut MathRecognition) -> bool {
        // Keep the relative order and original scores of compliant readings.
        // Penalize inconsistent alternatives only if a compliant one exists.
        let Some(floor) = out
            .candidates
            .iter()
            .rev()
            .find(|c| self.accepts(c))
            .map(|c| c.score)
        else {
            return false;
        };
        for c in &mut out.candidates {
            if !self.accepts(c) {
                c.score *= floor * 0.5
            }
        }
        out.candidates.sort_by(|a, b| b.score.total_cmp(&a.score));
        true
    }
}

pub(super) fn repair(
    ink: &Ink,
    strokes: &[u32],
    n: usize,
    original: &mut MathRecognition,
    mut decode: impl FnMut(&[u32], usize) -> Option<MathRecognition>,
) {
    if !(3..=128).contains(&strokes.len()) || n == 0 {
        return;
    }
    let boxes: Vec<_> = strokes
        .iter()
        .map(|&s| {
            ink.strokes[s as usize]
                .points
                .iter()
                .fold((f32::MAX, f32::MAX, f32::MIN, f32::MIN), |b, p| {
                    (b.0.min(p.x), b.1.min(p.y), b.2.max(p.x), b.3.max(p.y))
                })
        })
        .collect();
    let last = strokes.len() - 1;
    let late = radical::encloses(&ink.strokes[strokes[last] as usize].points, &boxes);
    #[cfg(feature = "late-fraction")]
    let trailing = original
        .best()
        .and_then(|first| late_fraction::detect(&boxes, first));
    #[cfg(not(feature = "late-fraction"))]
    let trailing: Option<Geometry> = None;
    #[cfg(feature = "fraction-order")]
    let rows = fraction_order::plan(&boxes, |i| &ink.strokes[strokes[i] as usize].points);
    #[cfg(not(feature = "fraction-order"))]
    let rows: Option<Geometry> = None;
    let retry_bar = trailing.is_some() && !late && rows.is_none();
    let g = if late {
        if radical::already_read(original, last as u32) {
            return;
        }
        let mut order: Vec<_> = (0..strokes.len()).collect();
        order.rotate_right(1);
        Geometry {
            order,
            bar: None,
            sides: Vec::new(),
        }
    } else if let Some(g) = rows {
        g
    } else if let Some(g) = trailing {
        g
    } else {
        let Some(g) = geometry(&boxes) else { return };
        g
    };
    if !late
        && g.bar.is_none()
        && original
            .best()
            .is_some_and(|c| already_horizontal(c, &boxes))
    {
        return;
    }
    let moved = g.order.iter().enumerate().any(|(i, &s)| s != i);
    if !moved && (g.rank(original) || n >= 4) {
        return;
    }
    let ids: Vec<_> = g.order.iter().map(|&i| strokes[i]).collect();
    if let Some(mut out) = decode(&ids, n.max(4)) {
        for c in &mut out.candidates {
            for r in c
                .symbols
                .iter_mut()
                .flat_map(|s| &mut s.ink)
                .chain(&mut c.unassigned)
            {
                r.stroke = g.order[r.stroke as usize] as u32;
            }
        }
        let accepted = if late {
            radical::rank(&mut out, original, last as u32)
        } else {
            g.rank(&mut out)
        };
        #[cfg(feature = "late-fraction")]
        if retry_bar
            && (!accepted
                || !original
                    .best()
                    .zip(out.best())
                    .is_some_and(|(a, b)| g.accepts(b) && late_fraction::same_symbols(a, b)))
        {
            return;
        }
        if accepted {
            out.candidates.truncate(n);
            if moved {
                if let Some(first) = original.candidates.first() {
                    keep_fallback(&mut out, first, n);
                }
            }
            *original = out;
            return;
        }
    }
    if !late && !retry_bar {
        g.rank(original);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn insert_one_connected_column_without_sorting_the_rest() {
        let tall = (0., -30., 8., 50.);
        let body = (12., 0., 22., 20.);
        let right = (58., 0., 73., 20.);
        let cross = (60., 9., 70., 10.);
        let added = (33., 1., 43., 21.);
        let added_cross = (30., 11., 41., 12.);
        let g = geometry(&[tall, body, right, cross, added, added_cross]).unwrap();
        assert_eq!(g.order, [0, 1, 4, 5, 2, 3]);
        assert!(g.bar.is_none());
        for mark in [
            (35., -3., 35., -3.),
            (35., 7., 36., 8.),
            (31., 8., 49., 9.),
            (33., -15., 43., -2.),
            (33., 24., 43., 39.),
            (22., 0., 33., 20.),
        ] {
            assert!(geometry(&[tall, body, right, mark]).is_none());
        }
        assert!(geometry(&[tall, right, body, added]).is_none());
        assert!(geometry(&[tall, body, added, right, added_cross]).is_none());
        assert!(geometry(&[tall, body, added, right]).is_none());
    }

    #[test]
    fn repair_uses_global_input_ids_and_returns_local_ownership() {
        use crate::{Point, Stroke};
        let ink = Ink {
            strokes: [(55., 20.), (100., 12.), (30., 20.), (0., 65.)]
                .into_iter()
                .map(|(x, h)| Stroke {
                    points: vec![Point::new(x, 0.), Point::new(x + 10., h)],
                })
                .collect(),
        };
        let mut out = example();
        let mut called = 0;
        repair(&ink, &[3, 0, 2], 1, &mut out, |ids, limit| {
            called += 1;
            assert_eq!(ids, &[3, 2, 0]);
            assert_eq!(limit, 4);
            Some(flat_example())
        });
        assert_eq!(called, 1);
        assert_eq!(
            out.best()
                .unwrap()
                .symbols
                .iter()
                .map(|s| s.ink[0].stroke)
                .collect::<Vec<_>>(),
            [1, 0, 2]
        );
    }

    #[test]
    fn prepend_and_insert_whole_glyphs_only() {
        let right = (50., 0., 60., 20.);
        let mid = (25., 0., 40., 20.);
        let left = (5., 1., 14., 21.);
        let dot = (6., -5., 7., -4.);
        let cross = (5., 6., 14., 7.);
        let row = |b: &[_]| ordered(b, &(0..b.len()).collect::<Vec<_>>());
        assert_eq!(row(&[mid, right, left]), [2, 0, 1]);
        assert_eq!(row(&[left, right, mid]), [0, 2, 1]);
        assert_eq!(row(&[left, right, dot, cross]), [0, 1, 2, 3]);
        assert_eq!(row(&[mid, right, (8., -10., 10., -3.)]), [0, 1, 2]);
        assert_eq!(row(&[left, mid, right]), [0, 1, 2]);
    }
    #[test]
    fn split_reversed_rows_even_with_a_slanted_bar() {
        let bar = (0., 40., 100., 47.);
        let high = (60., 12., 76., 43.);
        let low = (21., 56., 41., 89.);
        let extra = (19., 15., 32., 41.);
        let g = geometry(&[bar, low, high, extra]).unwrap();
        assert_eq!(g.bar, Some(0));
        assert_eq!(g.order, [0, 1, 3, 2]);
        assert_eq!(g.sides, [0, 2, 1, 1]);
        assert!(geometry(&[bar, low, high, (-40., 0., -23., 30.)]).is_none());
        assert!(geometry(&[bar, low, high, (33., 20., 37., 73.)]).is_none());
        assert!(geometry(&[bar, (0., 50., 100., 55.)]).is_none());
    }
    fn enclosing_ink() -> Ink {
        use crate::{Point, Stroke};
        Ink {
            strokes: [
                vec![(25., 30.), (30., 60.)],
                vec![(60., 25.), (65., 70.)],
                vec![(0., 40.), (10., 85.), (20., 5.), (80., 5.)],
            ]
            .into_iter()
            .map(|points| Stroke {
                points: points.into_iter().map(|(x, y)| Point::new(x, y)).collect(),
            })
            .collect(),
        }
    }

    fn rooted() -> MathRecognition {
        let mut out = flat_example();
        let c = &mut out.candidates[0];
        c.symbols[0].label = r"\sqrt".into();
        for (i, s) in c.symbols.iter_mut().enumerate() {
            s.ink[0].stroke = i as u32;
        }
        c.symbols[0].ink[0].end = 4;
        c.relations[0].relation = Relation::Inside;
        let g = candidate_graph(c);
        c.latex = g.canonical_latex().unwrap();
        c.mathml = g.mathml().unwrap();
        out
    }

    #[test]
    fn late_root_remaps_the_region_without_a_global_sort() {
        let mut ink = enclosing_ink();
        let copy = ink.clone();
        ink.strokes.swap(0, 1);
        let mut original = flat_example();
        let before = original.best().unwrap().latex.clone();
        let mut calls = 0;
        repair(&ink, &[1, 0, 2], 2, &mut original, |ids, _| {
            calls += 1;
            assert_eq!(ids, [2, 1, 0]);
            Some(rooted())
        });
        assert_eq!(calls, 1);
        assert_eq!(
            original.best().unwrap().latex,
            rooted().best().unwrap().latex
        );
        assert_eq!(
            original
                .best()
                .unwrap()
                .symbols
                .iter()
                .map(|s| s.ink[0].stroke)
                .collect::<Vec<_>>(),
            [2, 0, 1]
        );
        assert_eq!(original.candidates[1].latex, before);
        original.best().unwrap().symbols.iter().for_each(|s| {
            assert!(s
                .ink
                .iter()
                .all(|i| i.end as usize == copy.strokes[i.stroke as usize].points.len()))
        });
        repair(&ink, &[1, 0, 2], 2, &mut original, |_, _| {
            panic!("already correct")
        });
    }

    #[test]
    fn late_root_abstains_on_wrong_scope_and_plain_marks() {
        let ink = enclosing_ink();
        for trial in [None, Some(flat_example())] {
            let mut out = flat_example();
            let original = out.clone();
            repair(&ink, &[0, 1, 2], 1, &mut out, |_, _| trial.clone());
            assert_eq!(out, original);
        }
        let mut mark = ink.clone();
        mark.strokes[2].points.remove(1);
        repair(&mark, &[0, 1, 2], 1, &mut flat_example(), |_, _| {
            panic!("no hook")
        });
        let mut outside = ink;
        outside.strokes[1].points[0].x = 110.;
        repair(&outside, &[0, 1, 2], 1, &mut flat_example(), |_, _| {
            panic!("partial scope")
        });
    }
    #[test]
    fn late_root_ties_use_only_matching_capture_evidence() {
        let mut old = flat_example();
        old.candidates[0].symbols[2].score = 0.99;
        let mut fresh = rooted();
        let top = &mut fresh.candidates[0];
        top.score = 0.8;
        top.symbols[2].label = "3".into();
        top.symbols[2].score = 0.75;
        let graph = candidate_graph(top);
        top.latex = graph.canonical_latex().unwrap();
        top.mathml = graph.mathml().unwrap();
        let mut alternative = rooted().candidates.remove(0);
        alternative.score = 0.79;
        assert_ne!(top.latex, alternative.latex);
        let variant = alternative.latex.clone();
        fresh.candidates.push(alternative);
        for c in &mut fresh.candidates {
            for s in &mut c.symbols {
                s.ink[0].stroke = (s.ink[0].stroke + 2) % 3;
            }
        }
        let mut out = fresh.clone();
        assert!(radical::rank(&mut out, &old, 2));
        assert_eq!(out.best().unwrap().latex, variant);
        assert!(out.validate().is_ok());
        let mut weak = old.clone();
        weak.candidates[0].symbols[2].score = 0.6;
        let mut wrong_ink = old.clone();
        wrong_ink.candidates[0].symbols[2].ink[0].stroke = 0;
        for previous in [weak, wrong_ink] {
            let mut out = fresh.clone();
            assert!(radical::rank(&mut out, &previous, 2));
            assert_eq!(out, fresh);
        }
        fresh.candidates[1].score = 0.5;
        let mut out = fresh.clone();
        assert!(radical::rank(&mut out, &old, 2));
        assert_eq!(out, fresh);
    }
    fn example() -> MathRecognition {
        use crate::math::{MathRelation, MathSymbol, MATH_RESULT_VERSION, MATH_VOCABULARY};
        use crate::{InkRange, Model};
        let mut c = MathCandidate {
            score: 0.6,
            symbols: ["-", "2", "7"]
                .into_iter()
                .enumerate()
                .map(|(i, name)| MathSymbol {
                    label: name.into(),
                    score: 0.9,
                    ink: vec![InkRange {
                        stroke: i as u32,
                        start: 0,
                        end: 2,
                    }],
                    alternatives: vec![],
                })
                .collect(),
            relations: vec![
                MathRelation {
                    parent: 0,
                    child: 1,
                    relation: Relation::Above,
                },
                MathRelation {
                    parent: 0,
                    child: 2,
                    relation: Relation::Below,
                },
            ],
            latex: String::new(),
            mathml: String::new(),
            unassigned: vec![],
        };
        let graph = candidate_graph(&c);
        c.latex = graph.canonical_latex().unwrap();
        c.mathml = graph.mathml().unwrap();
        MathRecognition {
            version: MATH_RESULT_VERSION,
            vocabulary: MATH_VOCABULARY.into(),
            partial: false,
            model: Model {
                id: "example".into(),
                version: "1".into(),
            },
            candidates: vec![c],
        }
    }
    #[test]
    fn prefer_consistent_stroke_ownership_without_repeating_the_same_search() {
        use crate::{Point, Stroke};
        let ink = Ink {
            strokes: [
                (0., 30., 70., 31.),
                (20., 0., 30., 20.),
                (27., 40., 38., 60.),
            ]
            .into_iter()
            .map(|(x, y, u, v)| Stroke {
                points: vec![Point::new(x, y), Point::new(u, v)],
            })
            .collect(),
        };
        let mut out = example();
        let mut inverted = out.candidates[0].clone();
        inverted.symbols[1].ink[0].stroke = 2;
        inverted.symbols[2].ink[0].stroke = 1;
        inverted.score = 0.8;
        out.candidates.insert(0, inverted.clone());
        repair(&ink, &[0, 1, 2], 4, &mut out, |_, _| {
            panic!("unnecessary decode")
        });
        assert_eq!(out.candidates[0].symbols[1].ink[0].stroke, 1);
        out.validate_for(&ink).unwrap();
        out.candidates = vec![inverted];
        let before = out.clone();
        repair(&ink, &[0, 1, 2], 4, &mut out, |_, _| {
            panic!("identical decode")
        });
        assert_eq!(out, before);
    }
    #[test]
    fn retain_the_previous_top_when_capture_order_changes() {
        let mut output = example();
        let mut original = output.candidates[0].clone();
        original.latex = "previous".into();
        original.score = 0.99;
        let mut second = output.candidates[0].clone();
        second.latex = "second".into();
        output.candidates.push(second);
        keep_fallback(&mut output, &original, 2);
        assert_eq!(output.candidates.len(), 2);
        assert_eq!(output.candidates[1].latex, "previous");
        assert!(output.candidates[1].score <= output.candidates[0].score);
        keep_fallback(&mut output, &original, 3);
        assert_eq!(output.candidates.len(), 2);
        output.candidates.truncate(1);
        keep_fallback(&mut output, &original, 1);
        assert_eq!(output.candidates.len(), 1);
    }
    fn flat_example() -> MathRecognition {
        let mut out = example();
        let c = &mut out.candidates[0];
        c.symbols[0].label = "8".into();
        for (symbol, stroke) in c.symbols.iter_mut().zip([2, 0, 1]) {
            symbol.ink[0].stroke = stroke;
        }
        c.relations[0].relation = Relation::Right;
        c.relations[1].parent = 1;
        c.relations[1].relation = Relation::Right;
        let g = candidate_graph(c);
        c.latex = g.canonical_latex().unwrap();
        c.mathml = g.mathml().unwrap();
        out
    }

    fn flat_ink() -> Ink {
        use crate::{Point, Stroke};
        Ink {
            strokes: [30., 60., 0.]
                .into_iter()
                .map(|x| Stroke {
                    points: vec![Point::new(x, 0.), Point::new(x + 10., 20.)],
                })
                .collect(),
        }
    }

    #[test]
    fn horizontal_reading_already_accounts_for_the_late_digit() {
        let mut out = flat_example();
        let ink = flat_ink();
        out.validate_for(&ink).unwrap();
        let before = out.clone();
        repair(&ink, &[0, 1, 2], 4, &mut out, |_, _| {
            panic!("the first reading already accounts for the insertion")
        });
        assert_eq!(out, before);
    }

    #[test]
    fn reconsider_uncertain_unbalanced_or_reversed_readings() {
        let ink = flat_ink();
        for kind in ["uncertain", "reversed", "bracket", "operator", "script"] {
            let mut out = flat_example();
            let c = &mut out.candidates[0];
            match kind {
                "uncertain" => c.symbols[0].score = 0.5,
                "reversed" => {
                    c.symbols[0].ink[0].stroke = 0;
                    c.symbols[1].ink[0].stroke = 2;
                }
                "bracket" => c.symbols[0].label = "(".into(),
                "operator" => c.symbols[2].label = "+".into(),
                "script" => c.relations[1].relation = Relation::Sup,
                _ => unreachable!(),
            }
            let g = candidate_graph(c);
            c.latex = g.canonical_latex().unwrap();
            c.mathml = g.mathml().unwrap();
            out.validate_for(&ink).unwrap();
            let before = out.clone();
            let mut retried = false;
            repair(&ink, &[0, 1, 2], 4, &mut out, |ids, _| {
                assert_eq!(ids, [2, 0, 1]);
                retried = true;
                None
            });
            assert!(retried, "{kind}");
            assert_eq!(out, before);
        }
    }
}
