//! Optional page boundary and radical extent checks for mixed handwriting.
use super::{Node, PageLayout, TextLine};
use crate::{
    math::{MathRecognition, MathRelation},
    Ink,
};
use inkcommons_math::Relation;

// A long connected pen run can consist of several strokes, none of which
// is wide enough for the page analyser's single-stroke word detector.
// Require dense, adjacent cursive strokes followed by a clear gap and
// evidence of stacked ink. Keep function names beside their argument
// when the gap is small. Never split through an overlapping stroke.
fn prefix(nodes: &[Node]) -> Option<usize> {
    if !(5..=128).contains(&nodes.len()) {
        return None;
    }
    let mut run = nodes[0];
    for (i, &node) in nodes.iter().enumerate() {
        if node.flat()
            || node.length <= 2.2 * node.w().max(node.h())
            || (i > 0
                && (node.gap(run) > 0.4 * run.h()
                    || node.left < run.left
                    || node.bottom < run.top
                    || node.top > run.bottom))
        {
            break;
        }
        run.right = run.right.max(node.right);
        run.top = run.top.min(node.top);
        run.bottom = run.bottom.max(node.bottom);
        if run.w() < 1.5 * run.h() {
            continue;
        }
        let rest = &nodes[i + 1..];
        if rest.iter().any(|b| b.left <= run.right + 0.5 * run.h()) {
            continue;
        }
        if rest.iter().any(|bar| {
            let within = |b: &Node| b.x() >= bar.left && b.x() <= bar.right;
            bar.flat()
                && bar.w() >= 0.5 * run.h()
                && (run.top..=run.bottom).contains(&bar.y())
                && rest.iter().any(|b| within(b) && b.bottom < bar.top)
                && rest.iter().any(|b| within(b) && b.top > bar.bottom)
        }) {
            return Some(i + 1);
        }
    }
    None
}

pub(super) fn separate(page: &mut PageLayout, nodes: &[Node]) {
    if page.overflow || page.math.len() != 1 || page.math[0].len() != nodes.len() {
        return;
    }
    if let Some(count) = prefix(nodes) {
        let strokes: Vec<_> = page.math[0].drain(..count).collect();
        page.lines.push(TextLine {
            words: vec![strokes.clone()],
            strokes,
        });
    }
}

// Permit just one reattachment. The new baseline edge must leave the
// radical itself and lead to ink wholly beyond the right edge of its roof.
fn scope_edit(
    before: &[MathRelation],
    after: &[MathRelation],
    root: u32,
    spans: &[(f32, f32)],
) -> bool {
    if before.len() != after.len() {
        return false;
    }
    let mut changes = after.iter().filter(|e| !before.contains(e));
    let Some(new) = changes.next() else {
        return false;
    };
    if changes.next().is_some()
        || new.parent != root
        || new.relation != Relation::Right
        || spans[new.child as usize].0 <= spans[root as usize].1
    {
        return false;
    }
    let Some(old) = before.iter().find(|e| e.child == new.child) else {
        return false;
    };
    if old.relation != Relation::Right {
        return false;
    }
    let mut id = old.parent;
    for _ in before {
        let (left, right) = spans[id as usize];
        let roof = spans[root as usize];
        if left < roof.0 || right > roof.1 {
            return false;
        }
        let Some(edge) = before.iter().find(|e| e.child == id) else {
            return false;
        };
        if edge.parent == root {
            return edge.relation == Relation::Inside;
        }
        if edge.relation != Relation::Right {
            return false;
        }
        id = edge.parent;
    }
    false
}

pub(super) fn prefer_scope(ink: &Ink, strokes: &[u32], out: &mut MathRecognition) {
    let Some(first) = out.best() else {
        return;
    };
    if !first.unassigned.is_empty()
        || first.symbols.len() > 128
        || !first.symbols.iter().any(|s| s.label == "\\sqrt")
    {
        return;
    }
    let spans: Vec<_> = first
        .symbols
        .iter()
        .map(|symbol| {
            symbol
                .ink
                .iter()
                .flat_map(|r| {
                    &ink.strokes[strokes[r.stroke as usize] as usize].points
                        [r.start as usize..r.end as usize]
                })
                .fold((f32::INFINITY, f32::NEG_INFINITY), |(l, r), p| {
                    (l.min(p.x), r.max(p.x))
                })
        })
        .collect();
    let choice = out.candidates.iter().position(|c| {
        c.unassigned.is_empty()
            && c.symbols.len() == first.symbols.len()
            && first
                .symbols
                .iter()
                .zip(&c.symbols)
                .all(|(a, b)| a.label == b.label && a.ink == b.ink)
            && first.symbols.iter().enumerate().any(|(i, s)| {
                s.label == "\\sqrt" && scope_edit(&first.relations, &c.relations, i as u32, &spans)
            })
    });
    if let Some(index) = choice {
        let score = out.candidates[index].score;
        for c in &mut out.candidates[..index] {
            c.score = score;
        }
        out.candidates[..=index].rotate_right(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Point, Stroke};

    fn path(xy: &[(f32, f32)]) -> Stroke {
        Stroke {
            points: xy.iter().map(|&(x, y)| Point::new(x, y)).collect(),
        }
    }

    fn ink() -> Ink {
        Ink {
            strokes: vec![
                path(&[(0., 30.), (4., 8.), (7., 30.), (10., 10.), (13., 30.)]),
                path(&[
                    (14., 30.),
                    (20., 6.),
                    (24., 30.),
                    (28., 10.),
                    (32., 30.),
                    (36., 5.),
                    (40., 30.),
                    (45., 15.),
                ]),
                path(&[(63., 10.), (75., 30.)]),
                path(&[(79., 19.), (84., 36.), (88., 0.), (125., 0.)]),
                path(&[(97., 5.), (97., 15.)]),
                path(&[(93., 18.), (119., 18.)]),
                path(&[(103., 22.), (114., 33.)]),
                path(&[(132., 18.), (145., 18.)]),
            ],
        }
    }

    #[test]
    fn isolate_only_a_separated_cursive_run() {
        let mut sample = ink();
        let boundary = |input: &Ink| prefix(&super::super::Graph::new(input).unwrap().nodes);
        assert_eq!(boundary(&sample), Some(2));
        let original = sample.clone();
        sample.strokes[0] = path(&[(0., 0.), (9., 25.)]);
        sample.strokes[1] = path(&[(10., 0.), (45., 25.)]);
        assert_eq!(boundary(&sample), None);
        sample = original.clone();
        sample.strokes[5] = path(&[(97., 0.), (97., 29.)]);
        assert_eq!(boundary(&sample), None);
        sample = original;
        sample.strokes.push(path(&[(39., 0.), (67., 20.)]));
        assert_eq!(boundary(&sample), None);
    }

    #[test]
    fn partition_preserves_ownership_and_abstains_on_incomplete_pages() {
        let graph = super::super::Graph::new(&ink()).unwrap();
        let mut page = PageLayout {
            math: vec![(0..8).collect()],
            overflow: true,
            ..Default::default()
        };
        separate(&mut page, &graph.nodes);
        assert!(page.lines.is_empty());
        page.overflow = false;
        separate(&mut page, &graph.nodes);
        assert_eq!(page.lines[0].words, [vec![0, 1]]);
        assert_eq!(page.lines[0].strokes, [0, 1]);
        assert_eq!(page.math[0], [2, 3, 4, 5, 6, 7]);
        let once = page.clone();
        separate(&mut page, &graph.nodes);
        assert_eq!(page, once);
    }

    #[test]
    fn only_move_a_right_edge_beyond_the_roof() {
        use Relation::*;
        let edge = |parent, child, relation| MathRelation {
            parent,
            child,
            relation,
        };
        let inside = edge(0, 1, Inside);
        let right = edge(1, 2, Right);
        let outside = edge(0, 2, Right);
        let original = [inside, right];
        let revised = [inside, outside];
        let spans = [(0., 32.), (12., 22.), (38., 50.)];
        assert!(scope_edit(&original, &revised, 0, &spans));
        assert!(!scope_edit(
            &original,
            &revised,
            0,
            &[(0., 55.), (12., 22.), (38., 50.)]
        ));
        assert!(!scope_edit(
            &original,
            &revised,
            0,
            &[(0., 40.), (12., 22.), (38., 50.)]
        ));
        assert!(!scope_edit(
            &original,
            &[edge(0, 1, Sup), outside],
            0,
            &spans
        ));
        assert!(!scope_edit(&[inside, edge(1, 2, Sup)], &revised, 0, &spans));
        assert!(!scope_edit(
            &[edge(0, 1, Right), right],
            &[edge(0, 1, Right), outside],
            0,
            &spans
        ));
    }
}
