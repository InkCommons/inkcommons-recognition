//! M8.12 writing-order variations of synthetic formula lines.
//!
//! The engine writes every formula left to right, in reading order. Real
//! writers do not: a fraction bar drawn after its numerator and denominator
//! (or before them), the right-hand member written before the left one, a
//! script written before its base, a stroke added at the end (the dot of an
//! i, the bar of a 5, a correction). [`apply`] reorders the strokes of one
//! laid-out line in one of these ways, then rebuilds the times so that the
//! line stays in increasing time order. Shapes, labels and relations do not
//! change: only the writing order and the times move, and the reference
//! numbers strokes in the new order (see `math::truth`).
//!
//! Draws come from their own stream (`math::sample`), so a corpus with
//! `[order]` is a paired twin of the same corpus without it: the same pages,
//! writers and shapes, in another order on the reordered lines.

use crate::config::Bounds;
use fastrand::Rng;
use inkcommons_cursive::PenPoint;
use inkcommons_math::{LabelGraph, Relation};
use serde::{Deserialize, Serialize};

/// Share of reordered lines and relative weights of the variations. A line
/// draws among the variations that apply to it (a fraction for the bar, a
/// relation on the main baseline for the member, a script for the script,
/// a symbol of two strokes or more for a delayed stroke); a line where none
/// applies stays in order.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Order {
    /// Probability that a formula line is reordered at all.
    pub probability: f64,
    /// The bar of one fraction after its numerator and denominator.
    pub bar_late: f64,
    /// The bar of one fraction before its numerator.
    pub bar_first: f64,
    /// The part after one relation of the main baseline (=, <, ⩽, ...)
    /// first, then the part before it, then the relation.
    pub member_first: f64,
    /// One superscript or subscript, with its own scripts, before its base.
    pub script_first: f64,
    /// The last stroke of one or two multi-stroke symbols at the end of the
    /// line, as a late dot, bar or correction.
    pub delayed: f64,
    /// Pause before a stroke that no longer follows its original
    /// predecessor (the pen travels back or ahead), in milliseconds.
    pub jump_pause_ms: Bounds,
}

/// The variations, in the order of their weights.
pub const KINDS: [&str; 5] = [
    "bar_late",
    "bar_first",
    "member_first",
    "script_first",
    "delayed",
];

/// Relations of the main baseline that split a line into two members.
const RELATIONS: [&str; 12] = [
    "=",
    "<",
    ">",
    "\\leqslant",
    "\\geqslant",
    "\\leq",
    "\\geq",
    "\\neq",
    "\\approx",
    "\\equiv",
    "\\Leftrightarrow",
    "\\Rightarrow",
];

impl Order {
    fn weights(&self) -> [f64; 5] {
        [
            self.bar_late,
            self.bar_first,
            self.member_first,
            self.script_first,
            self.delayed,
        ]
    }

    pub fn validate(&self) -> Result<(), String> {
        let w = self.weights();
        let [lo, hi] = self.jump_pause_ms;
        if !(0.0..=1.0).contains(&self.probability)
            || w.iter().any(|x| !x.is_finite() || *x < 0.0)
            || w.iter().sum::<f64>() <= 0.0
            || !(0.0 <= lo && lo <= hi && hi <= 10_000.0)
        {
            return Err("order: probability within [0, 1], non-negative weights with a positive sum, jump_pause_ms within [0, 10000]".into());
        }
        Ok(())
    }
}

/// Strokes of a line as point ranges, split as `math::strokes` does.
fn stroke_ranges(points: &[PenPoint]) -> Vec<std::ops::Range<usize>> {
    let mut out: Vec<std::ops::Range<usize>> = Vec::new();
    for (k, p) in points.iter().enumerate() {
        if k == 0 || p.pen_down == 0 {
            out.push(k..k + 1);
        } else {
            out.last_mut().expect("a stroke").end = k + 1;
        }
    }
    out
}

/// Symbol `s` and every symbol below it through any relation except the
/// `Right` edge of `s` itself (what follows `s` on its baseline).
fn closure(graph: &LabelGraph, s: usize, keep_right: bool) -> Vec<bool> {
    let mut inside = vec![false; graph.symbols.len()];
    let mut stack = vec![s];
    inside[s] = true;
    while let Some(p) = stack.pop() {
        for e in graph.edges.iter().filter(|e| e.parent == p) {
            if p == s && e.relation == Relation::Right && !keep_right {
                continue;
            }
            if !inside[e.child] {
                inside[e.child] = true;
                stack.push(e.child);
            }
        }
    }
    inside
}

/// The content of fraction bar `bar`: its numerator and denominator.
fn fraction_content(graph: &LabelGraph, bar: usize) -> Vec<bool> {
    let mut inside = closure(graph, bar, false);
    inside[bar] = false;
    inside
}

/// Move the strokes of `moved` (a stroke mask) to just before or after the
/// strokes of `anchor`, keeping the order within each group.
fn place(order: &[usize], moved: &[bool], anchor: &[bool], after: bool) -> Vec<usize> {
    let rest: Vec<usize> = order.iter().copied().filter(|&s| !moved[s]).collect();
    let group: Vec<usize> = order.iter().copied().filter(|&s| moved[s]).collect();
    let at = if after {
        rest.iter()
            .rposition(|&s| anchor[s])
            .map_or(rest.len(), |i| i + 1)
    } else {
        rest.iter().position(|&s| anchor[s]).unwrap_or(0)
    };
    let mut out = rest[..at].to_vec();
    out.extend(group);
    out.extend(&rest[at..]);
    out
}

/// Reorder the strokes of one formula line; returns the variation applied,
/// or `None` when the line stays in order.
pub fn apply(
    points: &mut Vec<PenPoint>,
    graph: &LabelGraph,
    o: &Order,
    rng: &mut Rng,
) -> Option<&'static str> {
    if points.is_empty() || graph.symbols.is_empty() || rng.f64() >= o.probability {
        return None;
    }
    let strokes = stroke_ranges(points);
    let owner: Vec<usize> = strokes
        .iter()
        .map(|r| points[r.start].letter as usize)
        .collect();
    let n = graph.symbols.len();
    let label = |s: usize| graph.symbols[s].symbol.latex();
    let mask = |symbols: &[bool]| -> Vec<bool> {
        owner
            .iter()
            .map(|&s| symbols.get(s).copied().unwrap_or(false))
            .collect()
    };
    let of = |s: usize| -> Vec<bool> { owner.iter().map(|&o| o == s).collect() };
    let bars: Vec<usize> = (0..n)
        .filter(|&i| {
            label(i) == "-"
                && graph
                    .edges
                    .iter()
                    .any(|e| e.parent == i && e.relation == Relation::Above)
        })
        .filter(|&i| of(i).contains(&true))
        .collect();
    // The main baseline: from the symbol no edge points to, along Right.
    let root = (0..n).find(|&i| graph.edges.iter().all(|e| e.child != i));
    let mut baseline = Vec::new();
    let mut at = root;
    while let Some(s) = at {
        baseline.push(s);
        at = graph
            .edges
            .iter()
            .find(|e| e.parent == s && e.relation == Relation::Right)
            .map(|e| e.child);
    }
    let relations: Vec<usize> = baseline
        .iter()
        .copied()
        .filter(|&s| RELATIONS.contains(&label(s)) && s > 0 && s + 1 < n)
        .collect();
    let scripts: Vec<(usize, usize)> = graph
        .edges
        .iter()
        .filter(|e| matches!(e.relation, Relation::Sup | Relation::Sub))
        .map(|e| (e.parent, e.child))
        .collect();
    let mut counts = vec![0usize; n];
    for &s in &owner {
        if s < n {
            counts[s] += 1;
        }
    }
    let multi: Vec<usize> = (0..n).filter(|&s| counts[s] >= 2).collect();
    let applies = [
        !bars.is_empty(),
        !bars.is_empty(),
        !relations.is_empty(),
        !scripts.is_empty(),
        !multi.is_empty(),
    ];
    let weights: Vec<f64> = o
        .weights()
        .iter()
        .zip(applies)
        .map(|(w, a)| if a { *w } else { 0.0 })
        .collect();
    let total: f64 = weights.iter().sum();
    if total <= 0.0 {
        return None;
    }
    let mut draw = rng.f64() * total;
    let kind = (0..KINDS.len())
        .find(|&k| {
            draw -= weights[k];
            draw < 0.0 && weights[k] > 0.0
        })
        .unwrap_or_else(|| weights.iter().rposition(|&w| w > 0.0).expect("a weight"));
    let identity: Vec<usize> = (0..strokes.len()).collect();
    let order = match KINDS[kind] {
        "bar_late" | "bar_first" => {
            let bar = bars[rng.usize(..bars.len())];
            let content = mask(&fraction_content(graph, bar));
            place(&identity, &of(bar), &content, KINDS[kind] == "bar_late")
        }
        "member_first" => {
            let r = relations[rng.usize(..relations.len())];
            let right: Vec<usize> = identity.iter().copied().filter(|&s| owner[s] > r).collect();
            let left: Vec<usize> = identity.iter().copied().filter(|&s| owner[s] < r).collect();
            let rel: Vec<usize> = identity
                .iter()
                .copied()
                .filter(|&s| owner[s] == r)
                .collect();
            [right, left, rel].concat()
        }
        "script_first" => {
            let (base, script) = scripts[rng.usize(..scripts.len())];
            let moved = mask(&closure(graph, script, true));
            // The base is the anchor; strokes of the script never are.
            let anchor: Vec<bool> = of(base).iter().zip(&moved).map(|(a, m)| *a && !m).collect();
            place(&identity, &moved, &anchor, false)
        }
        _ => {
            let mut order = identity.clone();
            let mut pool = multi.clone();
            for _ in 0..1 + rng.usize(..2).min(pool.len() - 1) {
                let s = pool.swap_remove(rng.usize(..pool.len()));
                let last = (0..strokes.len())
                    .rev()
                    .find(|&k| owner[k] == s)
                    .expect("a stroke");
                order.retain(|&k| k != last);
                order.push(last);
            }
            order
        }
    };
    if order == identity {
        return None;
    }
    retime(points, &strokes, &order, o, rng);
    Some(KINDS[kind])
}

/// Write the strokes in `order`: each keeps its duration, and the pause
/// before it is its original one when it still follows its original
/// predecessor, a jump pause otherwise. The line starts when it started.
fn retime(
    points: &mut Vec<PenPoint>,
    strokes: &[std::ops::Range<usize>],
    order: &[usize],
    o: &Order,
    rng: &mut Rng,
) {
    let start = |s: usize| points[strokes[s].start].time_ms;
    let end = |s: usize| points[strokes[s].end - 1].time_ms;
    let pause: Vec<f64> = (0..strokes.len())
        .map(|s| {
            if s == 0 {
                0.0
            } else {
                (start(s) - end(s - 1)).max(0.0)
            }
        })
        .collect();
    let [lo, hi] = o.jump_pause_ms;
    let mut clock = start(0);
    let mut out = Vec::with_capacity(points.len());
    for (j, &s) in order.iter().enumerate() {
        if j > 0 {
            clock += if s > 0 && order[j - 1] == s - 1 {
                pause[s]
            } else {
                lo + rng.f64() * (hi - lo)
            };
        }
        let shift = clock - start(s);
        for (k, p) in points[strokes[s].clone()].iter().enumerate() {
            let mut p = *p;
            p.time_ms += shift;
            // Every stroke starts a new stroke wherever it lands.
            if k == 0 {
                p.pen_down = 0;
            }
            out.push(p);
        }
        clock = out.last().expect("a point").time_ms;
    }
    *points = out;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn point(x: f64, t: f64, letter: u32, pen_down: u8) -> PenPoint {
        PenPoint {
            x,
            y: 0.0,
            pressure: 0.5,
            time_ms: t,
            letter,
            pen_down,
        }
    }

    fn only(kind: &str) -> Order {
        let w = |k: &str| if k == kind { 1.0 } else { 0.0 };
        Order {
            probability: 1.0,
            bar_late: w("bar_late"),
            bar_first: w("bar_first"),
            member_first: w("member_first"),
            script_first: w("script_first"),
            delayed: w("delayed"),
            jump_pause_ms: [300.0, 300.0],
        }
    }

    /// One two-point stroke per symbol (two for `=`), written left to right.
    fn line(latex: &str, double: &[usize]) -> (Vec<PenPoint>, LabelGraph) {
        let graph = LabelGraph::from_latex(latex).unwrap();
        let mut points = Vec::new();
        let mut t = 0.0;
        for s in 0..graph.symbols.len() {
            for _ in 0..if double.contains(&s) { 2 } else { 1 } {
                points.push(point(s as f64, t, s as u32, 0));
                points.push(point(s as f64 + 0.5, t + 100.0, s as u32, 1));
                t += 150.0;
            }
        }
        (points, graph)
    }

    fn symbols_in_order(points: &[PenPoint]) -> Vec<u32> {
        let mut out: Vec<u32> = Vec::new();
        for r in stroke_ranges(points) {
            out.push(points[r.start].letter);
        }
        out
    }

    fn increasing(points: &[PenPoint]) -> bool {
        points.windows(2).all(|w| w[0].time_ms <= w[1].time_ms)
    }

    #[test]
    fn the_right_member_comes_first() {
        // f ( x ) = \frac { x ^ 2 - 1 } { 2 }: = is symbol 4.
        let (mut points, graph) = line("f ( x ) = \\frac { x ^ { 2 } - 1 } { 2 }", &[4]);
        let kind = apply(
            &mut points,
            &graph,
            &only("member_first"),
            &mut Rng::with_seed(1),
        );
        assert_eq!(kind, Some("member_first"));
        let order = symbols_in_order(&points);
        let eq = order.iter().position(|&s| s == 4).unwrap();
        assert!(order[..eq].iter().any(|&s| s > 4) && order[eq..].iter().all(|&s| s == 4));
        assert!(order[..eq].iter().position(|&s| s < 4) > order[..eq].iter().position(|&s| s > 4));
        assert!(increasing(&points));
        assert_eq!(points.len(), 2 * (graph.symbols.len() + 1));
    }

    #[test]
    fn a_late_bar_follows_its_denominator() {
        let (mut points, graph) = line("\\frac { a } { b } + c", &[]);
        let bar = (0..graph.symbols.len())
            .find(|&s| graph.symbols[s].symbol.latex() == "-")
            .unwrap() as u32;
        apply(
            &mut points,
            &graph,
            &only("bar_late"),
            &mut Rng::with_seed(2),
        )
        .unwrap();
        let order = symbols_in_order(&points);
        let at = order.iter().position(|&s| s == bar).unwrap();
        let a = order
            .iter()
            .position(|&s| graph.symbols[s as usize].symbol.latex() == "a")
            .unwrap();
        let b = order
            .iter()
            .position(|&s| graph.symbols[s as usize].symbol.latex() == "b")
            .unwrap();
        let c = order
            .iter()
            .position(|&s| graph.symbols[s as usize].symbol.latex() == "c")
            .unwrap();
        assert!(a < at && b < at && at < c, "{order:?}");
        assert!(increasing(&points));
    }

    #[test]
    fn a_script_precedes_its_base_and_delayed_strokes_end_the_line() {
        let (mut points, graph) = line("x ^ { 2 } + 1", &[]);
        apply(
            &mut points,
            &graph,
            &only("script_first"),
            &mut Rng::with_seed(3),
        )
        .unwrap();
        assert_eq!(symbols_in_order(&points)[..2], [1, 0]);
        let (mut points, graph) = line("a = b", &[1]);
        apply(
            &mut points,
            &graph,
            &only("delayed"),
            &mut Rng::with_seed(4),
        )
        .unwrap();
        assert_eq!(symbols_in_order(&points), [0, 1, 2, 1]);
        assert!(increasing(&points));
    }

    #[test]
    fn nothing_moves_when_nothing_applies_or_probability_is_zero() {
        let (mut points, graph) = line("a + b", &[]);
        let before = points.clone();
        assert_eq!(
            apply(
                &mut points,
                &graph,
                &only("bar_late"),
                &mut Rng::with_seed(5)
            ),
            None
        );
        let mut never = only("delayed");
        never.probability = 0.0;
        assert_eq!(
            apply(&mut points, &graph, &never, &mut Rng::with_seed(5)),
            None
        );
        assert_eq!(points, before);
    }
}
