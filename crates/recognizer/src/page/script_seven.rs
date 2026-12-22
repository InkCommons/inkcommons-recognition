//! Inspect only the new signed-script alternative. Keep all earlier
//! assignments and preserve the original one as a fallback.
use crate::math::MathCandidate;
use crate::symbol_mlp::StrokeModel;
use crate::Ink;

pub(super) fn offer(ink: &Ink, model: &StrokeModel, list: &mut Vec<MathCandidate>) {
    insert(ink, list, |id| {
        // The serialized alternatives stop at three. Ask the same head
        // for the seven on the identical whole stroke in region order.
        let strokes: Vec<_> = (0..ink.strokes.len() as u32).collect();
        let scale = crate::stroke_graph::region_scale(ink, &strokes).ok()?;
        let scores = model.score_symbol(ink, &strokes, &[id], scale).ok()?;
        let seven = inkcommons_math::Symbol::from_latex("7")?.index();
        scores.get(seven).copied().map(f64::from)
    });
}

fn insert(ink: &Ink, list: &mut Vec<MathCandidate>, estimate: impl FnOnce(u32) -> Option<f64>) {
    // The caller has just inserted the signed script. Only consider
    // slot five, leaving the first four readings and full lists alone.
    if !(5..16).contains(&list.len()) {
        return;
    }
    let script = &list[4];
    let [_, _, digit] = script.symbols.as_slice() else {
        return;
    };
    let [r] = digit.ink.as_slice() else { return };
    if digit.label != "1" || r.start != 0 {
        return;
    }
    let id = r.stroke as usize;
    let Some(stroke) = ink.strokes.get(id) else {
        return;
    };
    if r.end as usize != stroke.points.len() || !super::seven::script_shape(ink, id) {
        return;
    }
    let Some(score) = digit
        .alternatives
        .iter()
        .find(|a| a.label == "7")
        .map(|a| a.score)
        .or_else(|| estimate(r.stroke))
    else {
        return;
    };
    if !(score > 0. && score <= digit.score) {
        return;
    }
    let mut extra = script.clone();
    let digit = &mut extra.symbols[2];
    digit.label = "7".into();
    digit.score = score;
    digit
        .alternatives
        .retain(|a| a.label != "7" && a.score <= score);
    let graph = crate::math_parse::candidate_graph(&extra);
    let (Ok(latex), Ok(mathml)) = (graph.canonical_latex(), graph.mathml()) else {
        return;
    };
    if list.iter().any(|old| old.latex == latex) {
        return;
    }
    extra.latex = latex;
    extra.mathml = mathml;
    // Inherit the signed offer's ordering tie. The seven's symbol score
    // remains the classifier's actual value, even for a weak alternative.
    list.insert(4, extra);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page::signed_script::{offer as script, tests::sample};
    use crate::{Point, Stroke};

    fn panel(path: &[(f32, f32)]) -> (Ink, Vec<MathCandidate>) {
        let (mut ink, mut row) = sample(-7.);
        ink.strokes[2] = Stroke {
            points: path
                .iter()
                .map(|&(x, y)| Point::new(34. + x, y - 17.))
                .collect(),
        };
        row.symbols[2].ink[0].end = path.len() as u32;
        let mut list = vec![row; 4];
        script(&ink, Some(0.25), &mut list);
        assert_eq!(list.len(), 5);
        (ink, list)
    }

    #[test]
    fn keeps_the_one_and_all_earlier_scores() {
        let (ink, mut list) = panel(&[(0., 1.), (14., 0.), (5., 20.)]);
        let old = list.clone();
        insert(&ink, &mut list, |id| {
            assert_eq!(id, 2);
            Some(0.004)
        });
        assert_eq!(list.len(), 6);
        let new = list.remove(4);
        assert_eq!(list, old);
        assert_eq!(new.latex, "x ^ { - 7 }");
        assert_eq!(new.symbols[2].score, 0.004);
        assert_eq!(new.symbols[2].ink, old[4].symbols[2].ink);
        assert_eq!(new.relations, old[4].relations);
        assert!(new.mathml.contains('7'));
    }

    #[test]
    fn excludes_crossing_and_slanted_ones_before_scoring() {
        for path in [
            [(0., 2.4), (9., 0.), (3., 20.)],
            [(0., 5.), (8., 0.), (8., 20.)],
            [(0., 0.), (12., 0.), (12., 20.)],
        ] {
            let (ink, mut list) = panel(&path);
            insert(&ink, &mut list, |_| panic!("no score needed"));
            assert_eq!(list.len(), 5);
        }
        let (mut ink, mut list) = panel(&[(0., 1.), (14., 0.), (5., 20.)]);
        ink.strokes.push(Stroke {
            points: vec![Point::new(36., -5.), Point::new(50., -5.)],
        });
        insert(&ink, &mut list, |_| panic!("no score needed"));
        assert_eq!(list.len(), 5);
    }

    #[test]
    fn unsupported_digits_and_full_lists_are_immutable() {
        let (ink, mut list) = panel(&[(0., 1.), (14., 0.), (5., 20.)]);
        for p in [None, Some(0.), Some(f64::NAN), Some(1.)] {
            insert(&ink, &mut list, |_| p);
            assert_eq!(list.len(), 5);
        }
        list.resize(16, list[0].clone());
        let old = list.clone();
        insert(&ink, &mut list, |_| panic!("full list"));
        assert_eq!(list, old);
    }
}
