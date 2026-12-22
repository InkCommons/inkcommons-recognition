//! Rank complete readings of a detached minus written after its digit.
//! The replay and the original list have different capture orders. Compare
//! only after every range has been mapped back to the original region.
use super::{late_minus, row, upper_bowl, Node};
use crate::math::MathCandidate;
use crate::{Ink, InkRange, Point};
use inkcommons_math::Relation;

fn base_label(points: &[Point]) -> Option<&'static str> {
    let bowl = crate::bowl::detect(points)?;
    let evidence = bowl.measure(points, 0)?;
    let tail = &points[bowl.tip..];
    if row::descending_nine(points) && tail.windows(2).all(|p| p[0].y <= p[1].y) {
        return Some("9");
    }
    // A hook must turn back visibly. A tiny rise on a nine is ambiguous.
    if evidence.contact
        && evidence.upper_area <= -0.15
        && (0.15..0.35).contains(&evidence.recovery)
        && tail.last()?.x < points[bowl.bottom].x
    {
        return Some("g");
    }
    let e = upper_bowl::loop_evidence(points)?;
    if e.contact && crate::bowl::supports(e, 'g') {
        Some("g")
    } else if crate::bowl::supports(e, 'y') {
        Some("y")
    } else {
        None
    }
}

// Do not displace a competing segmentation on the strength of the base
// alone. The leading graph must merge the separated strokes or put the
// minus after the digit. Both readings must cover the same whole paths.
fn misplaced(ink: &Ink, first: &MathCandidate) -> bool {
    if !first.unassigned.is_empty()
        || !first
            .symbols
            .first()
            .is_some_and(|s| matches!(s.label.as_str(), "g" | "y" | "9"))
        || first
            .relations
            .iter()
            .any(|e| !matches!(e.relation, Relation::Right | Relation::Sub | Relation::Sup))
    {
        return false;
    }
    let full = |i: usize| InkRange {
        stroke: i as u32,
        start: 0,
        end: ink.strokes[i].points.len() as u32,
    };
    match first.symbols.as_slice() {
        [a, merged] => a.ink == [full(0)] && merged.ink == [full(1), full(2)],
        [a, digit, sign] => {
            a.ink == [full(0)]
                && digit.ink == [full(1)]
                && sign.ink == [full(2)]
                && sign.label == "-"
                && matches!(digit.label.as_bytes(), [b'0'..=b'9'])
        }
        _ => false,
    }
}

pub(super) fn prefer(
    ink: &Ink,
    weight: Option<f32>,
    original_len: usize,
    list: &mut [MathCandidate],
) {
    if !weight.is_some_and(|w| w > 0.) || list.len() < 2 || ink.strokes.len() != 3 {
        return;
    }
    let Some(edge) = late_minus::attachment(ink) else {
        return;
    };
    let (Ok(digit), Ok(sign)) = (Node::new(&ink.strokes[1]), Node::new(&ink.strokes[2])) else {
        return;
    };
    if sign.gap(digit) < digit.h() / 8. || !misplaced(ink, &list[0]) {
        return;
    }
    let Some(label) = base_label(&ink.strokes[0].points) else {
        return;
    };
    let Some(rank) = list.iter().take(16).position(|c| {
        c.score > 0.
            && late_minus::matches(ink, c, edge)
            && c.symbols[0].label == label
            && c.symbols[1].score >= 0.5
            && c.symbols[2].score >= 0.5
            && (list[0].symbols.len() == 2 || list[0].symbols[1].label == c.symbols[2].label)
            && c.symbols
                .iter()
                .zip([0, 2, 1])
                .all(|(s, i)| s.ink[0].stroke == i)
    }) else {
        return;
    };
    let target = &list[rank];
    let floor = f64::from(crate::math_parse::COMBINED_FLOOR);
    let slot = usize::from(target.symbols[0].score < floor);
    // Only the replay can introduce these two positions. Preserve all
    // old alternatives, even a competing sign or a different digit.
    let added = if slot == 0 {
        list.len() - original_len
    } else {
        0
    };
    let rival = (1..=added).find(|&i| {
        let c = &list[i];
        c.symbols.len() == 3
            && matches!(c.symbols[0].label.as_str(), "g" | "y" | "9")
            && c.symbols[0].label != label
            && c.symbols[0].ink == target.symbols[0].ink
            && c.symbols[1..] == target.symbols[1..]
            && c.relations == target.relations
    });
    let mut rank = rank;
    if let Some(i) = rival {
        list[i].score = list.last().unwrap().score;
        list[i..].rotate_left(1);
        rank -= usize::from(i < rank);
    }
    // Tie only the moved reading. No confidence is transferred to a symbol.
    list[rank].score = list[slot].score;
    list[slot..=rank].rotate_right(1);
}
