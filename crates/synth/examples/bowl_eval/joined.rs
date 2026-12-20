//! Stress the final g/y contrast. Report what accepting every hint would
//! do, while checking the actual decoder result against a separate call.
use super::{best, sample, BowlComparison, CtcRecognizer, FrenchHand, Result};
use inkcommons_recognizer::{decode::BeamOptions, Options};
use serde_json::{json, Value};

pub(super) fn run(
    model: &CtcRecognizer,
    options: &Options,
    beam: BeamOptions<'_>,
) -> Result<Value> {
    let mut cases = vec![];
    let mut words = BowlComparison::default();
    let mut controls = BowlComparison::default();
    let pairs = [
        "9 kg", "9 ky", "kg", "ky", "bag", "bay", "dog", "doy", "gy", "yg",
    ];
    let guards = ["g", "y", "9", "99", "1999", "9g", "9y", "k9", "gym", "pays"];
    for hand in FrenchHand::ALL {
        for seed in 0..6 {
            for truth in pairs.into_iter().chain(guards) {
                let mut ink = sample(hand, truth, seed)?;
                for variant in ["original", "skew"] {
                    if variant == "skew" {
                        for p in ink.strokes.iter_mut().flat_map(|s| &mut s.points) {
                            p.x = 0.75 * p.x + 0.20 * p.y;
                        }
                    }
                    let plain = model.recognize_with_beam(&ink, options, beam)?;
                    let (result, hint) = model.recognize_with_joined_hint(&ink, options, beam)?;
                    result.validate_for(&ink)?;
                    assert_eq!(plain, result);
                    let before = best(&result);
                    let after = hint.as_ref().map_or(before, |h| h.text.as_str());
                    let group = if guards.contains(&truth) {
                        &mut controls
                    } else {
                        &mut words
                    };
                    group.record(truth, before, after);
                    if let Some(h) = hint {
                        let in_beam = result.candidates.iter().any(|c| c.text == h.text);
                        cases.push(json!({"hand":hand.name(),"seed":seed,"variant":variant,
                            "truth":truth,"before":before,"suggestion":h.text,"in_beam":in_beam,
                            "gap":h.evidence.gap,"contact":h.evidence.contact}));
                    }
                }
            }
        }
    }
    Ok(
        json!({"pairs":pairs,"guards":guards,"seeds":[0,1,2,3,4,5],"words":words,"controls":controls,"suggestions":cases}),
    )
}
