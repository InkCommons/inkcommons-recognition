//! Optional whole-line suggestion from a separate vocabulary-v2 reader.
//! No token prior, forced substitutions or edits to the primary reading.
use super::quantified::{assess, pick, Evidence};
use crate::{
    math::MathCandidate,
    math_parse::{candidate_graph, recognize_n},
    symbol_mlp::StrokeModel,
    Ink, Model,
};
use inkcommons_math::{LabelGraph, Version};

/// A conditional reading of the whole line, with original stroke ordinals.
pub struct Suggestion {
    pub candidate: MathCandidate,
    /// Zero-based index in this pass's n-best list.
    pub rank: usize,
    /// Zero for capture order, otherwise the number of trailing strokes tried first.
    pub moved: usize,
}

fn quant(s: &str) -> bool {
    matches!(s, r"\forall" | r"\exists" | r"\nexists")
}

fn supported(g: &LabelGraph) -> bool {
    g.symbols.first().is_some_and(|s| quant(s.symbol.latex()))
        && g.symbols.iter().filter(|s| s.symbol.latex() == "|").count() % 2 == 0
        && assess(g) == Evidence::Bound
}

// Consider only a compact terminal group isolated at the left of the
// remaining line. The final ownership check rules out a partial glyph.
fn prefix(ink: &Ink) -> Option<usize> {
    let n = ink.strokes.len();
    let bounds: Vec<_> = ink
        .strokes
        .iter()
        .map(|s| {
            s.points.iter().fold(
                (
                    f32::INFINITY,
                    f32::INFINITY,
                    f32::NEG_INFINITY,
                    f32::NEG_INFINITY,
                ),
                |(l, t, r, b), p| (l.min(p.x), t.min(p.y), r.max(p.x), b.max(p.y)),
            )
        })
        .collect();
    (1..=4.min(n.saturating_sub(1))).find(|&k| {
        let (body, tail) = bounds.split_at(n - k);
        let (l, t, r, b) = tail
            .iter()
            .copied()
            .reduce(|a, c| (a.0.min(c.0), a.1.min(c.1), a.2.max(c.2), a.3.max(c.3)))
            .unwrap();
        let h = b - t;
        let w = r - l;
        let left = body.iter().map(|p| p.0).fold(f32::INFINITY, f32::min);
        h > 0.
            && w >= 0.15 * h
            && w <= 1.6 * h
            && r < left
            && left - r < 2. * h
            && body.iter().any(|p| p.0 < left + h && p.1 < b && p.3 > t)
    })
}

/// Request a suggestion from v2 with a fixed, bounded search. Unsupported
/// inputs and weak evidence produce no suggestion. Errors stay distinct.
pub fn suggest(model: &StrokeModel, ink: &Ink, id: &Model) -> Result<Option<Suggestion>, String> {
    let n = ink.strokes.len();
    if model.vocabulary() != Version::V2
        || !(4..=128).contains(&n)
        || ink.strokes.iter().map(|s| s.points.len()).sum::<usize>() > 16384
    {
        return Ok(None);
    }
    if ink.strokes.iter().any(|s| {
        s.points.is_empty()
            || s.points
                .iter()
                .any(|p| !p.x.is_finite() || !p.y.is_finite())
    }) {
        return Err("invalid stroke geometry".into());
    }
    let mut order: Vec<u32> = (0..n as u32).collect();
    for moved in std::iter::once(0).chain(prefix(ink)) {
        order.rotate_right(moved);
        let mut r = recognize_n(model, ink, &order, id, 16).map_err(|e| e.to_string())?;
        if r.partial
            || r.candidates.is_empty()
            || r.candidates
                .iter()
                .any(|c| !c.unassigned.is_empty() || c.symbols.len() > 128)
        {
            return Ok(None);
        }
        let graphs: Vec<_> = r.candidates.iter().map(candidate_graph).collect();
        let ranked: Vec<_> = graphs
            .iter()
            .zip(&r.candidates)
            .map(|(g, c)| (g, c.score))
            .collect();
        let rank = pick(&ranked, true);
        if !supported(&graphs[rank]) {
            if graphs[0]
                .symbols
                .first()
                .is_some_and(|s| quant(s.symbol.latex()))
            {
                return Ok(None);
            }
            continue;
        }
        let mut chosen = r.candidates.swap_remove(rank);
        if chosen.score <= 0. {
            return Ok(None);
        }
        if moved > 0 {
            let leading = &chosen.symbols[0].ink;
            if leading.len() != moved
                || !leading
                    .iter()
                    .enumerate()
                    .all(|(i, r)| r.stroke as usize == i)
            {
                return Ok(None);
            }
            for range in chosen.symbols.iter_mut().flat_map(|s| &mut s.ink) {
                range.stroke = order[range.stroke as usize];
            }
        }
        r.candidates = vec![chosen];
        r.validate_for(ink).map_err(str::to_owned)?;
        return Ok(Some(Suggestion {
            candidate: r.candidates.remove(0),
            rank,
            moved,
        }));
    }
    Ok(None)
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Point, Stroke};
    fn line(lo: f32, hi: f32, top: f32) -> Stroke {
        Stroke {
            points: vec![Point::new(lo, top), Point::new(hi, top + 10.)],
        }
    }
    #[test]
    fn only_a_detached_trailing_prefix_can_move() {
        let mut ink = Ink {
            strokes: vec![
                line(15., 18., 0.),
                line(20., 27., 0.),
                line(30., 40., 1.),
                line(2., 11., 0.),
                line(5., 9., 0.),
            ],
        };
        assert_eq!(prefix(&ink), Some(2));
        ink.strokes[4] = line(5., 19., 0.);
        assert_eq!(prefix(&ink), None);
        ink.strokes.truncate(3);
        ink.strokes.push(line(0., 8., 30.));
        assert_eq!(prefix(&ink), None);
        ink.strokes.rotate_right(1);
        assert_eq!(prefix(&ink), None);
    }
    #[test]
    fn evidence_requires_a_complete_quantified_row() {
        for text in [
            r"\forall t\in D,t<t",
            r"\exists! c>1,c=2",
            r"\nexists p\in E,p<0",
            r"\forall j\in I,\exists b>j,j<b",
        ] {
            assert!(supported(&LabelGraph::from_latex(text).unwrap()), "{text}");
        }
        for text in [
            r"\forall x\in D,y<1",
            r"\exists n>0,n+1",
            r"A x\in E,x>2",
            r"\exists a>0,a<",
            r"\forall r\in E,|r<1",
            r"\forall x\in E,\exists x>1,x=2",
            r"\forall u\in D,u=2\Rightarrow z",
            r"\forall u\in D,u<1_{\forall}",
        ] {
            assert!(!supported(&LabelGraph::from_latex(text).unwrap()), "{text}");
        }
    }
}
