//! An alternative layout for a signed script followed by a baseline addition.
//! Use only whole groups from the leader, including crossed digits.
use super::{MathCandidate, Node};
use crate::{math::MathSymbol, Ink};
use inkcommons_math::Relation::{self, Right, Sub, Sup};

pub(super) fn attachment(ink: &Ink, c: &MathCandidate) -> Option<(Relation, usize)> {
    let [base, one, two, three, four] = c.symbols.as_slice() else {
        return None;
    };
    if c.score <= 0.
        || !c.unassigned.is_empty()
        || c.relations.len() != 4
        || c.relations
            .iter()
            .any(|e| !matches!(e.relation, Right | Sub | Sup))
        || !matches!(base.label.as_bytes(),[b] if b.is_ascii_alphanumeric())
        || !(6..=9).contains(&ink.strokes.len())
    {
        return None;
    }
    // The parser can attach the digit to the base before emitting the minus.
    let (sign, number, plus, last, index) = if one.label == "-" {
        (one, two, three, four, 1)
    } else if two.label == "-" {
        (two, one, three, four, 2)
    } else if four.label == "-" {
        (four, one, two, three, 4)
    } else {
        return None;
    };
    if plus.label != "+"
        || ![number, last]
            .iter()
            .all(|s| matches!(s.label.as_bytes(), [b'0'..=b'9']))
    {
        return None;
    }
    let ([s], [p, q]) = (sign.ink.as_slice(), plus.ink.as_slice()) else {
        return None;
    };
    let mut used = [false; 9];
    let mut whole = |r: &crate::InkRange| {
        let path = ink.strokes.get(r.stroke as usize)?;
        if r.start != 0
            || r.end < 2
            || r.end as usize != path.points.len()
            || std::mem::replace(&mut used[r.stroke as usize], true)
        {
            return None;
        }
        Node::new(path).ok()
    };
    let bar = whole(s)?;
    let (p, q) = (whole(p)?, whole(q)?);
    let (across, down) = if p.flat() { (p, q) } else { (q, p) };
    let mut group = |sym: &MathSymbol| {
        let (r, rest) = sym.ink.split_first()?;
        let mut a = whole(r)?;
        if let [other] = rest {
            let b = whole(other)?;
            if a.gap(b) > 0. || a.top > b.bottom || a.bottom < b.top {
                return None;
            }
            a.left = a.left.min(b.left);
            a.right = a.right.max(b.right);
            a.top = a.top.min(b.top);
            a.bottom = a.bottom.max(b.bottom);
        } else if !rest.is_empty() {
            return None;
        }
        Some(a)
    };
    let (a, d, z) = (group(base)?, group(number)?, group(last)?);
    let h = z.h();
    if !used[..ink.strokes.len()].iter().all(|&b| b)
        || h <= 0.
        || !bar.flat()
        || !across.flat()
        || !(0.4 * h..=1.1 * h).contains(&across.w())
        || !(0.4 * h..=1.1 * h).contains(&down.h())
        || down.w() > 0.25 * down.h()
        || (across.x() - down.x()).abs() > 0.2 * across.w()
        || (across.y() - down.y()).abs() > 0.2 * down.h()
        || (across.y() - z.y()).abs() > 0.25 * h
        || !(a.top..=a.bottom).contains(&across.y())
        || !(0.5 * h..=2. * h).contains(&a.h())
        || !(0.35 * h..=0.8 * h).contains(&d.h())
        || !(0.3 * d.h()..=1.5 * d.h()).contains(&bar.w())
        || (bar.y() - d.y()).abs() > 0.3 * d.h()
        || a.right >= bar.left
        || bar.right >= d.left
        || d.right >= across.left
        || across.right >= z.left
        || a.gap(bar) > 1.5 * d.h()
        || bar.gap(d) > d.h()
        || d.gap(across) > 2. * h
        || across.gap(z) > h
    {
        return None;
    }
    // The last full-size digit establishes the scale even when the base
    // has a descender. Both script marks must leave the plus.
    let edge = if bar.bottom < down.top
        && d.bottom < across.top
        && (d.bottom - z.top).abs() <= 0.4 * h
    {
        Sup
    } else if bar.top > down.bottom && d.top > across.bottom && (d.top - z.bottom).abs() <= 0.4 * h
    {
        Sub
    } else {
        return None;
    };
    if index == 4
        && !c
            .relations
            .iter()
            .any(|r| r.parent == 0 && r.child == 1 && r.relation == edge)
    {
        return None;
    }
    Some((edge, index))
}
