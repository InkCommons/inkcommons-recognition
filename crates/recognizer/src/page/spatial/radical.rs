//! A single late radical enclosing the whole region. Test its shape before
//! asking the model for another reading. A bounding box alone could just
//! as easily be a cancellation stroke or an enclosing circle.
use super::{candidate_graph, math_structure, Bounds, MathCandidate, MathRecognition, Relation};
use crate::Point;

pub(super) fn encloses(points: &[Point], boxes: &[Bounds]) -> bool {
    let Some((&(l, t, r, b), body)) = boxes.split_last() else {
        return false;
    };
    let (w, h) = (r - l, b - t);
    if points.len() < 4 || !(w > 0. && h > 0.) || body.is_empty() {
        return false;
    }
    // A left tick dipping below the body, a climb to the roof, then a
    // left-to-right overbar. Allow small overhangs from pen motion.
    if body.iter().any(|&(x, y, u, v)| {
        x < l
            || u > r + 0.04 * w
            || y < t - 0.04 * h
            || v > b + 0.10 * h
            || (x + u) * 0.5 < l + 0.15 * w
    }) {
        return false;
    }
    let first = points[0];
    let last = points[points.len() - 1];
    if first.x > l + 0.3 * w || first.y > b - 0.10 * h || last.x < r - 0.12 * w {
        return false;
    }
    let Some(dip) = points
        .iter()
        .position(|p| p.y >= b - 0.03 * h && p.x <= l + 0.35 * w)
    else {
        return false;
    };
    let Some(roof) = points[dip..]
        .iter()
        .position(|p| p.y <= t + 0.15 * h && p.x <= l + 0.50 * w && p.x > points[dip].x)
    else {
        return false;
    };
    points[dip + roof..].iter().all(|p| p.y <= t + 0.22 * h)
}

// The parser emits validated trees. One outgoing Inside and no other
// root edge therefore require the entire body, including both fraction
// branches, to lie inside the sign.
fn whole(c: &MathCandidate, last: u32) -> bool {
    let Some(root) = c.symbols.first() else {
        return false;
    };
    let mut edges = c.relations.iter().filter(|e| e.parent == 0);
    root.label == r"\sqrt"
        && root.ink.len() == 1
        && root.ink[0].stroke == last
        && c.unassigned.is_empty()
        && edges.next().is_some_and(|e| e.relation == Relation::Inside)
        && edges.next().is_none()
        && math_structure::syntax_violations(&candidate_graph(c)) == 0
}

// Inserting the sign at the front changes neighbouring-stroke features.
// Break a close tie only for an existing single-label variant with the
// identical structure and segmentation, supported in capture order too.
fn corroborated(first: &MathCandidate, other: &MathCandidate, original: &MathCandidate) -> bool {
    if other.score < first.score * 0.95
        || other.relations != first.relations
        || first.symbols.len() != other.symbols.len()
    {
        return false;
    }
    let mut changed = false;
    for (a, b) in first.symbols.iter().zip(&other.symbols) {
        if a.ink != b.ink {
            return false;
        }
        if a.label != b.label {
            if changed
                || a.score >= 0.9
                || !original
                    .symbols
                    .iter()
                    .any(|s| s.ink == b.ink && s.label == b.label && s.score >= 0.95)
            {
                return false;
            }
            changed = true;
        }
    }
    changed
}

pub(super) fn already_read(out: &MathRecognition, last: u32) -> bool {
    out.best().is_some_and(|c| whole(c, last))
}

pub(super) fn rank(out: &mut MathRecognition, original: &MathRecognition, last: u32) -> bool {
    if out.partial {
        return false;
    }
    let Some(best) = out.candidates.iter().position(|c| whole(c, last)) else {
        return false;
    };
    let index = original
        .best()
        .and_then(|old| {
            out.candidates
                .iter()
                .enumerate()
                .skip(best + 1)
                .find(|(_, c)| corroborated(&out.candidates[best], c, old) && whole(c, last))
                .map(|(i, _)| i)
        })
        .unwrap_or(best);
    let floor = out.candidates[index].score;
    for c in &mut out.candidates[..index] {
        c.score = floor;
    }
    out.candidates[..=index].rotate_right(1);
    true
}
