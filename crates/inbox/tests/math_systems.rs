//! Maths analysis of a braced system of equations (ADR 0052), without a
//! model: rows written by the InkCommons Cursive formula layout in every
//! hand, and a reader that knows what each row says. Synthetic ink only.
#[path = "../../recognizer/tests/support/systems.rs"]
mod support;

use inkcommons_cursive::FrenchHand;
use inkcommons_inbox::analysis::system_reading;
use inkcommons_recognizer::math::{MathCandidate, MathRecognition, MathRegion, MathSymbol};
use inkcommons_recognizer::page::{analyze_page, MathPage, SystemReader};
use inkcommons_recognizer::{Error, Ink, InkRange, Model, Stroke};
use serde_json::{json, Value};
use support::{page, row, Case, Mark, Order, SYSTEMS, TALL};

/// Reads a row that it was given as such, anything else as `z = 0`.
struct Truth<'a> {
    rows: Vec<(&'a [Stroke], &'a str)>,
}

fn reading(latex: &str, ink: &Ink) -> MathRecognition {
    let symbols = ink
        .strokes
        .iter()
        .enumerate()
        .map(|(i, s)| MathSymbol {
            label: "x".into(),
            score: 0.9,
            ink: vec![InkRange {
                stroke: i as u32,
                start: 0,
                end: s.points.len() as u32,
            }],
            alternatives: Vec::new(),
        })
        .collect();
    MathRecognition {
        version: 1,
        vocabulary: "inkcommons-math/2".into(),
        partial: false,
        model: Model {
            id: "truth".into(),
            version: "0".into(),
        },
        candidates: vec![MathCandidate {
            score: 0.9,
            symbols,
            relations: Vec::new(),
            latex: latex.into(),
            mathml: String::new(),
            unassigned: Vec::new(),
        }],
    }
}

impl SystemReader for Truth<'_> {
    fn recognize(&self, ink: &Ink, _: usize) -> Result<MathRecognition, Error> {
        let latex = self
            .rows
            .iter()
            .find(|(strokes, _)| *strokes == ink.strokes.as_slice())
            .map_or("z = 0", |r| r.1);
        Ok(reading(latex, ink))
    }

    fn recognize_page(&self, ink: &Ink, n: usize) -> Result<MathPage, Error> {
        let layout = analyze_page(ink, Default::default())?;
        let math = layout
            .math
            .iter()
            .map(|ids| {
                let region = Ink {
                    strokes: ids
                        .iter()
                        .map(|&i| ink.strokes[i as usize].clone())
                        .collect(),
                };
                Ok(MathRegion {
                    strokes: ids.clone(),
                    truth: None,
                    result: Some(self.recognize(&region, n)?),
                })
            })
            .collect::<Result<_, Error>>()?;
        Ok(MathPage { layout, math })
    }
}

fn analyse(case: &Case) -> Option<Value> {
    let rows = case
        .rows
        .iter()
        .zip(&case.latex)
        .map(|(ids, latex)| {
            let start = ids[0] as usize;
            (&case.ink.strokes[start..start + ids.len()], latex.as_str())
        })
        .collect();
    system_reading(&Truth { rows }, &case.ink)
}

#[test]
fn a_braced_system_is_one_cases_reading_in_every_hand_and_pen_order() {
    let mut read = 0;
    for hand in FrenchHand::ALL {
        for (s, system) in SYSTEMS.iter().enumerate() {
            let rows: Vec<_> = system
                .iter()
                .enumerate()
                .map(|(i, latex)| row(latex, hand, 7 + s as u64, i))
                .collect();
            let expected = format!(
                "\\begin{{cases}} {} \\end{{cases}}",
                rows.iter()
                    .map(|r| r.latex.as_str())
                    .collect::<Vec<_>>()
                    .join(" \\\\ ")
            );
            for mark in [Mark::SBrace, Mark::PlainBrace] {
                for order in Order::ALL {
                    let case = page(&rows, Some((mark, order)));
                    let found = analyse(&case);
                    assert_eq!(
                        found,
                        Some(json!({"text": expected, "score": 0.9})),
                        "{} {} {:?} in {}",
                        system.join(" ; "),
                        mark.name(),
                        order,
                        hand.name()
                    );
                    read += 1;
                }
            }
        }
    }
    assert_eq!(read, 10 * 4 * 2 * 3);
}

#[test]
fn other_ink_keeps_the_usual_reading() {
    for hand in FrenchHand::ALL {
        for (s, system) in SYSTEMS.iter().enumerate() {
            let rows: Vec<_> = system
                .iter()
                .enumerate()
                .map(|(i, latex)| row(latex, hand, 7 + s as u64, i))
                .collect();
            assert_eq!(analyse(&page(&rows, None)), None, "no mark");
            for mark in [Mark::Parenthesis, Mark::Angle] {
                for order in Order::ALL {
                    let case = page(&rows, Some((mark, order)));
                    assert_eq!(
                        analyse(&case),
                        None,
                        "{} {:?} in {}",
                        mark.name(),
                        order,
                        hand.name()
                    );
                }
            }
        }
        for (s, latex) in TALL.iter().enumerate() {
            let case = page(&[row(latex, hand, 3 + s as u64, 0)], None);
            assert_eq!(analyse(&case), None, "{latex} in {}", hand.name());
        }
    }
}
