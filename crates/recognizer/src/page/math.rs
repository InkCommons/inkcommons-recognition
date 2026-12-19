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
    let result = recognize_n_rescored(model, ink, strokes, id, n, rescoring)
        .map_err(|e| Error::Backend(e.to_string()))?;
    result
        .validate_for(&region_ink(ink, strokes))
        .map_err(|e| Error::Backend(format!("invalid maths result: {e}")))?;
    Ok(result)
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
    let math = layout
        .math
        .iter()
        .map(|strokes| {
            Ok(MathRegion {
                strokes: strokes.clone(),
                truth: None,
                result: Some(recognize_math_region_rescored(
                    model, ink, strokes, id, n, rescoring,
                )?),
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
