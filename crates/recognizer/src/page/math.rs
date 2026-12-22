use super::{analyze_page, PageLayout, PageOptions};
use crate::math::{MathRecognition, MathRegion};
use crate::math_parse::{recognize_n_rescored, Rescoring};
use crate::symbol_mlp::StrokeModel;
use crate::{Error, Ink, Model};

/// The layout of a page and a reading of each of its maths regions.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct MathPage {
    pub layout: PageLayout,
    /// One per `layout.math` region, in that order, as maths annotation
    /// regions: page stroke ordinals, no truth and a result in region
    /// stroke indices.
    pub math: Vec<MathRegion>,
}

/// The strokes of `ink` listed in `strokes`, in that order.
pub fn region_ink(ink: &Ink, strokes: &[u32]) -> Ink {
    Ink {
        strokes: strokes
            .iter()
            .map(|&i| ink.strokes[i as usize].clone())
            .collect(),
    }
}

// Geometry can promote a reading from the first sixteen. Rescoring already
// builds the alternatives, so retain them even for a single suggestion.
// Without a prior the single-reading decoder is deliberately greedy.
fn comparison_limit(requested: usize, rescoring: bool) -> usize {
    if rescoring
        && requested > 0
        && cfg!(any(
            feature = "math-upper-bowl",
            feature = "math-minus-row",
            feature = "math-nine-tail",
            feature = "math-late-comma",
            feature = "math-scope-rank",
            feature = "math-signed-power"
        ))
    {
        requested.max(16)
    } else {
        requested
    }
}

/// Recognise one maths region of `ink` with up to `n` candidates, and check
/// the result against the region's own ink. The region needs at least one
/// stroke, and each stroke at least one point.
pub fn recognize_math_region(
    model: &StrokeModel,
    ink: &Ink,
    strokes: &[u32],
    id: &Model,
    n: usize,
) -> Result<MathRecognition, Error> {
    recognize_math_region_rescored(model, ink, strokes, id, n, None)
}

/// [`recognize_math_region`], with the readings rescored by a LaTeX prior
/// (M8.11c) when `rescoring` is given.
pub fn recognize_math_region_rescored(
    model: &StrokeModel,
    ink: &Ink,
    strokes: &[u32],
    id: &Model,
    n: usize,
    rescoring: Option<&Rescoring>,
) -> Result<MathRecognition, Error> {
    if strokes.is_empty() {
        return Err(Error::EmptyInk);
    }
    if strokes.iter().any(|&s| s as usize >= ink.strokes.len()) {
        return Err(Error::Backend("region stroke out of range".into()));
    }
    let requested = n;
    let n = comparison_limit(requested, rescoring.is_some());
    let (region, mut result) = ranked_region(model, ink, strokes, id, n, rescoring)?;
    #[cfg(feature = "math-late-minus")]
    if !result.partial {
        #[cfg(feature = "math-late-rank")]
        let original_len = result.candidates.len();
        super::late_minus::recover(
            &region,
            strokes,
            n,
            rescoring.map(|r| r.weight),
            &mut result.candidates,
            |order| {
                let (_, replay) =
                    ranked_region(model, ink, order, id, n.min(16), rescoring).ok()?;
                (!replay.partial).then_some(replay.candidates)
            },
        );
        #[cfg(feature = "math-late-rank")]
        super::late_rank::prefer(
            &region,
            rescoring.map(|r| r.weight),
            original_len,
            &mut result.candidates,
        );
    }
    #[cfg(feature = "math-late-comma")]
    if !result.partial && rescoring.is_some_and(|r| r.weight > 0.) {
        super::late_comma::recover(&region, strokes, n, &mut result.candidates, |order| {
            let (_, replay) = ranked_region(model, ink, order, id, n.min(16), rescoring).ok()?;
            if replay.partial {
                return None;
            }
            replay.candidates.into_iter().next()
        });
    }
    #[cfg(feature = "math-coordinate-order")]
    if requested > 0 && !result.partial && rescoring.is_some_and(|r| r.weight > 0.) {
        super::formula::coordinates::order::replay(
            &region,
            strokes,
            &mut result.candidates,
            |ids| {
                let (_, replay) = ranked_region(model, ink, ids, id, n.min(16), rescoring).ok()?;
                if replay.partial {
                    return None;
                }
                replay.candidates.into_iter().next()
            },
        );
    }
    #[cfg(feature = "math-signed-script")]
    if requested > 1 && !result.partial {
        #[cfg(feature = "math-script-seven")]
        let before = result.candidates.len();
        super::signed_script::offer(&region, rescoring.map(|r| r.weight), &mut result.candidates);
        #[cfg(feature = "math-script-seven")]
        if result.candidates.len() > before {
            super::script_seven::offer(&region, model, &mut result.candidates);
        }
    }
    #[cfg(feature = "math-script-return")]
    if (requested > 1 || (cfg!(feature = "math-scope-rank") && requested == 1))
        && !result.partial
        && rescoring.is_some_and(|r| r.weight > 0.)
    {
        super::script_return::offer(&region, &mut result.candidates);
        #[cfg(feature = "math-scope-rank")]
        super::script_return::prefer(&region, &mut result.candidates);
    }
    result.candidates.truncate(requested);
    result
        .validate_for(&region)
        .map_err(|e| Error::Backend(format!("invalid maths result: {e}")))?;
    Ok(result)
}

// Run the same ranking pipeline for either capture order. Only the public
// caller may request another order, truncate the list and validate it.
fn ranked_region(
    model: &StrokeModel,
    ink: &Ink,
    strokes: &[u32],
    id: &Model,
    n: usize,
    rescoring: Option<&Rescoring>,
) -> Result<(Ink, MathRecognition), Error> {
    let result = recognize_n_rescored(model, ink, strokes, id, n, rescoring)
        .map_err(|e| Error::Backend(e.to_string()))?;
    #[cfg(feature = "uncrossed-seven")]
    let original = result.best().map(|c| c.latex.clone());
    #[cfg(feature = "spatial-math")]
    let result = {
        let mut result = result;
        super::spatial::repair(ink, strokes, n, &mut result, |indices, count| {
            recognize_n_rescored(model, ink, indices, id, count, rescoring).ok()
        });
        result
    };
    #[cfg(feature = "mixed-math")]
    let result = {
        let mut result = result;
        super::mixed::prefer_scope(ink, strokes, &mut result);
        result
    };
    #[cfg(feature = "formula-alternatives")]
    let result = {
        let mut result = result;
        super::alternatives::extend(&mut result, n);
        result
    };
    #[cfg(feature = "math-upper-bowl")]
    let result = {
        let mut result = result;
        if !result.partial {
            super::upper_bowl::prefer(ink, strokes, &mut result.candidates);
        }
        result
    };
    let region = region_ink(ink, strokes);
    #[cfg(any(feature = "math-minus-row", feature = "math-nine-tail"))]
    let result = {
        let mut result = result;
        if !result.partial {
            super::row::prefer(&region, &mut result.candidates);
        }
        result
    };
    #[cfg(feature = "math-signed-power")]
    let result = {
        let mut result = result;
        if !result.partial && rescoring.is_some_and(|r| r.weight > 0.) {
            super::signed_power::prefer(&region, &mut result.candidates);
        }
        result
    };
    #[cfg(feature = "product-scope")]
    let result = {
        let mut result = result;
        super::product::extend(&region, n, &mut result, |copy| {
            let indices: Vec<_> = (0..copy.strokes.len() as u32).collect();
            recognize_n_rescored(model, copy, &indices, id, n, rescoring).ok()
        });
        result
    };
    #[cfg(feature = "uncrossed-seven")]
    let result = {
        let mut result = result;
        super::seven::suggest(&region, n, original.as_deref(), &mut result);
        result
    };
    #[cfg(feature = "math-power-tail")]
    let result = {
        let mut result = result;
        if !result.partial && rescoring.is_some_and(|r| r.weight > 0.) {
            super::signed_power::extend(&region, n, &mut result.candidates);
            #[cfg(feature = "math-shape-context")]
            super::shape_context::prefer(&region, &mut result.candidates);
            #[cfg(feature = "math-open-y")]
            super::shape_context::offer_open_y(&region, n, &mut result.candidates);
            #[cfg(feature = "math-numerator-row")]
            super::shape_context::numerator_row(&region, n, &mut result.candidates);
            #[cfg(feature = "math-cap-row")]
            super::shape_context::cap_row(&region, n, &mut result.candidates);
        }
        result
    };
    Ok((region, result))
}

/// Analyse a page and recognise each maths region it finds: whole formula
/// rows grown from maths signs (#145).
pub fn recognize_math_page(
    model: &StrokeModel,
    ink: &Ink,
    page: PageOptions,
    id: &Model,
    n: usize,
) -> Result<MathPage, Error> {
    recognize_math_page_rescored(model, ink, page, id, n, None)
}

/// [`recognize_math_page`], with each region's readings rescored by a LaTeX
/// prior (M8.11c) when `rescoring` is given.
pub fn recognize_math_page_rescored(
    model: &StrokeModel,
    ink: &Ink,
    page: PageOptions,
    id: &Model,
    n: usize,
    rescoring: Option<&Rescoring>,
) -> Result<MathPage, Error> {
    let layout = analyze_page(ink, page)?;
    // Auto input requests a single reading. Retain a small comparison
    // beam for a mixed line so the scope check can compare alternatives.
    #[cfg(feature = "mixed-math")]
    let limit = if n > 0 && !layout.lines.is_empty() && layout.math.len() == 1 {
        n.max(4)
    } else {
        n
    };
    #[cfg(not(feature = "mixed-math"))]
    let limit = n;
    let math = layout
        .math
        .iter()
        .map(|strokes| {
            let mut result =
                recognize_math_region_rescored(model, ink, strokes, id, limit, rescoring)?;
            result.candidates.truncate(n);
            Ok(MathRegion {
                strokes: strokes.clone(),
                truth: None,
                result: Some(result),
            })
        })
        .collect::<Result<_, Error>>()?;
    Ok(MathPage { layout, math })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stroke_graph::{pair_labels, CONTEXT_FEATURES, PAIR_FEATURES};
    use crate::symbol_mlp::tests::export_with;
    use crate::symbol_mlp::{SymbolMlp, SYMBOL_MLP_ARCHITECTURE};
    use crate::{Point, Stroke};
    use inkcommons_math::Symbol;

    fn zero_model() -> StrokeModel {
        let zero = |outputs: usize, inputs: usize, kind: &str| {
            export_with(
                &[(
                    outputs,
                    inputs,
                    vec![0.; outputs * inputs],
                    vec![0.; outputs],
                )],
                SYMBOL_MLP_ARCHITECTURE,
                "inkcommons-stroke-graph",
                &format!(r#","kind":"{kind}""#),
            )
        };
        let labels = pair_labels();
        let pair_text: String = labels.iter().map(|l| format!("{l}\n")).collect();
        let symbol_text: String = Symbol::all().map(|s| format!("{}\n", s.latex())).collect();
        StrokeModel::new(
            SymbolMlp::from_bytes(
                &zero(labels.len(), PAIR_FEATURES, "pairs"),
                pair_text.as_bytes(),
            )
            .unwrap(),
            SymbolMlp::from_bytes(
                &zero(Symbol::all().count(), CONTEXT_FEATURES, "context"),
                symbol_text.as_bytes(),
            )
            .unwrap(),
        )
        .unwrap()
    }

    fn stroke(xy: &[(f32, f32)]) -> Stroke {
        Stroke {
            points: xy.iter().map(|&(x, y)| Point::new(x, y)).collect(),
        }
    }

    fn body(x: f32, y: f32) -> Stroke {
        stroke(&[(x, y), (x + 3., y + 10.), (x + 10., y + 8.)])
    }

    fn id() -> Model {
        Model {
            id: "test".into(),
            version: "1".into(),
        }
    }

    #[test]
    fn geometry_reads_the_same_pool_before_truncating_rescored_output() {
        assert_eq!(comparison_limit(0, true), 0);
        assert_eq!(comparison_limit(17, true), 17);
        let geometry = cfg!(any(
            feature = "math-upper-bowl",
            feature = "math-minus-row",
            feature = "math-nine-tail",
            feature = "math-late-comma",
            feature = "math-scope-rank",
            feature = "math-signed-power"
        ));
        let ink = Ink {
            strokes: vec![body(0., 0.), stroke(&[(20., 5.), (30., 5.)]), body(40., 0.)],
        };
        let model = zero_model();
        let prior =
            crate::math_prior::LatexPrior::from_text("inkcommons-latex-prior 1\n1\t1\n").unwrap();
        let ranking = Rescoring {
            prior: &prior,
            weight: 0.25,
        };
        let read = |n| {
            recognize_math_region_rescored(&model, &ink, &[0, 1, 2], &id(), n, Some(&ranking))
                .unwrap()
        };
        let all = read(16);
        assert!(all.candidates.len() > 1);
        for n in [1, 5, 16] {
            assert_eq!(comparison_limit(n, false), n);
            assert_eq!(comparison_limit(n, true), if geometry { 16 } else { n });
            let short = read(n);
            assert!(short.candidates.len() <= n);
            if geometry {
                assert_eq!(
                    short.candidates,
                    all.candidates[..n.min(all.candidates.len())]
                );
            }
        }
    }

    #[test]
    fn a_stacked_fraction_is_read_with_page_ordinals() {
        // Two words, then a fraction: numerator, bar, denominator.
        let ink = Ink {
            strokes: vec![
                body(0., 0.),
                body(13., 0.),
                body(45., 2.),
                stroke(&[(40., 15.), (60., 15.)]),
                body(45., 18.),
                body(70., 0.),
            ],
        };
        let model = zero_model();
        let page = recognize_math_page(&model, &ink, PageOptions::default(), &id(), 3).unwrap();
        assert_eq!(page.layout.math, [vec![2, 3, 4]]);
        assert_eq!(page.math.len(), 1);
        let region = &page.math[0];
        assert_eq!(region.strokes, [2, 3, 4]);
        let result = region.result.as_ref().unwrap();
        result
            .validate_for(&region_ink(&ink, &region.strokes))
            .unwrap();
        assert!(!result.candidates.is_empty() && result.candidates.len() <= 3);
        crate::math::MathAnnotation {
            regions: page.math.clone(),
        }
        .validate_for(&ink)
        .unwrap();
    }

    #[test]
    fn host_regions_are_checked() {
        let ink = Ink {
            strokes: vec![
                body(0., 0.),
                stroke(&[]),
                stroke(&[(20., 5.)]),
                body(13., 0.),
            ],
        };
        let model = zero_model();
        assert!(recognize_math_region(&model, &ink, &[0, 4], &id(), 1).is_err());
        assert_eq!(
            recognize_math_region(&model, &ink, &[], &id(), 1),
            Err(Error::EmptyInk)
        );
        assert!(recognize_math_region(&model, &ink, &[0, 1, 3], &id(), 1).is_err());
        // A single point is a stroke.
        let result = recognize_math_region(&model, &ink, &[0, 2, 3], &id(), 2).unwrap();
        assert_eq!(result.best().unwrap().symbols.len(), 3);
    }
}
