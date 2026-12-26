//! Systems of equations on synthetic ink written by the Cursive formula
//! layout in several hands, without a model: a reader that knows each
//! row's ink answers its LaTeX, and misreads any other grouping as another
//! complete equation, or as two equalities when it holds two whole rows.
//! The page layout is the real one. A system is read
//! only if the brace is found and the rows are grouped exactly.
#[path = "support/systems.rs"]
mod support;

use inkcommons_cursive::FrenchHand;
use inkcommons_recognizer::math::{MathCandidate, MathRecognition, MathRegion, MathSymbol};
use inkcommons_recognizer::page::{analyze_page, read_system, MathPage, SystemReader};
use inkcommons_recognizer::{Error, Ink, InkRange, Model, Stroke};
use support::{page, page_in, row, stacked, Case, Mark, Order, PARAMETRIC, SYSTEMS, TALL};

struct Truth<'a> {
    rows: Vec<(&'a [Stroke], &'a str)>,
}

fn reading(latex: &str, ink: &Ink) -> MathRecognition {
    // One symbol per stroke is enough for the system reader, which looks
    // at the LaTeX, the equality and unassigned ink.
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
        // Two whole rows read as one hold both equalities, as a real
        // reader's would: no single equation.
        // A row read after the page's slope is taken out keeps its x and
        // times: match on those.
        let same = |a: &Stroke, b: &Stroke| {
            a.points.len() == b.points.len()
                && a.points
                    .iter()
                    .zip(&b.points)
                    .all(|(p, q)| p.x == q.x && p.t == q.t)
        };
        let whole = self
            .rows
            .iter()
            .filter(|(strokes, _)| {
                strokes
                    .iter()
                    .all(|s| ink.strokes.iter().any(|i| same(s, i)))
            })
            .count();
        let latex = self
            .rows
            .iter()
            .find(|(strokes, _)| {
                strokes.len() == ink.strokes.len()
                    && strokes.iter().zip(&ink.strokes).all(|(a, b)| same(a, b))
            })
            .map_or(if whole >= 2 { "z = 0 = 1" } else { "z = 0" }, |r| r.1);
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

fn read(case: &Case) -> Option<(u32, Vec<Vec<u32>>, Vec<String>)> {
    let rows: Vec<_> = case
        .rows
        .iter()
        .zip(&case.latex)
        .map(|(ids, latex)| {
            let start = ids[0] as usize;
            (&case.ink.strokes[start..start + ids.len()], latex.as_str())
        })
        .collect();
    let system = read_system(&Truth { rows }, &case.ink).unwrap()?;
    Some((
        system.brace,
        system.rows.iter().map(|r| r.strokes.clone()).collect(),
        system
            .rows
            .iter()
            .map(|r| r.candidate().latex.clone())
            .collect(),
    ))
}

const HANDS: [FrenchHand; 10] = FrenchHand::ALL;

#[test]
fn braces_group_two_and_three_rows_in_any_pen_order() {
    let mut read_ok = 0;
    for hand in HANDS {
        for (s, system) in SYSTEMS.iter().enumerate() {
            let rows: Vec<_> = system
                .iter()
                .enumerate()
                .map(|(i, latex)| row(latex, hand, 7 + s as u64 + i as u64, i))
                .collect();
            for mark in [Mark::SBrace, Mark::PlainBrace] {
                for order in Order::ALL {
                    let case = page(&rows, Some((mark, order)));
                    let what = format!("{} {system:?}, {} {order:?}", hand.name(), mark.name());
                    let (brace, ids, latex) = read(&case).unwrap_or_else(|| panic!("{what}"));
                    assert_eq!(Some(brace), case.mark, "{what}");
                    assert_eq!(ids, case.rows, "{what}");
                    assert_eq!(latex, case.latex, "{what}");
                    read_ok += 1;
                }
            }
        }
    }
    assert_eq!(read_ok, HANDS.len() * SYSTEMS.len() * 2 * 3);
}

/// Rows of a parametric system as a writer stacks them, in `hand`.
fn parametric(hand: FrenchHand, s: usize) -> Vec<support::Row> {
    let rows: Vec<_> = PARAMETRIC[s]
        .iter()
        .enumerate()
        .map(|(i, latex)| row(latex, hand, 11 + s as u64 + i as u64, i))
        .collect();
    stacked(&rows, 0.15)
}

#[test]
fn parametric_rows_overlap_and_differ_in_height() {
    // The case the next test covers: in every hand, a descender of the
    // y row reaches below the top of the next row, and the row with the
    // fraction is the tallest.
    let extent = |r: &support::Row| {
        r.strokes
            .iter()
            .flat_map(|s| &s.points)
            .fold((f32::INFINITY, f32::NEG_INFINITY), |(t, b), p| {
                (t.min(p.y), b.max(p.y))
            })
    };
    for hand in HANDS {
        let rows = parametric(hand, 0);
        let (y, x, z) = (extent(&rows[0]), extent(&rows[1]), extent(&rows[2]));
        assert!(y.1 > x.0, "{}: the descender stays in its row", hand.name());
        assert!(z.1 - z.0 > x.1 - x.0, "{}", hand.name());
    }
}

#[test]
fn three_row_parametric_systems_in_any_row_and_brace_order() {
    let mut read_ok = 0;
    for hand in HANDS {
        for (s, system) in PARAMETRIC.iter().enumerate() {
            let rows = parametric(hand, s);
            for mark in [Mark::SBrace, Mark::PlainBrace, Mark::CurledBrace] {
                for order in Order::ALL {
                    for bottom_up in [false, true] {
                        let case = page_in(&rows, Some((mark, order)), bottom_up);
                        let what = format!(
                            "{} {:?}, {} {order:?}, bottom up {bottom_up}",
                            hand.name(),
                            system,
                            mark.name()
                        );
                        let (brace, ids, latex) = read(&case).unwrap_or_else(|| panic!("{what}"));
                        assert_eq!(Some(brace), case.mark, "{what}");
                        assert_eq!(ids, case.rows, "{what}");
                        assert_eq!(latex, case.latex, "{what}");
                        read_ok += 1;
                    }
                }
            }
            for mark in [Mark::Parenthesis, Mark::Angle] {
                for bottom_up in [false, true] {
                    let case = page_in(&rows, Some((mark, Order::Last)), bottom_up);
                    assert_eq!(read(&case), None, "{} {}", hand.name(), mark.name());
                }
            }
        }
    }
    assert_eq!(read_ok, HANDS.len() * PARAMETRIC.len() * 3 * 3 * 2);
}

#[test]
fn a_curled_brace_reads_three_row_school_systems() {
    for hand in HANDS {
        // Three rows: the two-row reader of a curled brace is unchanged.
        for (s, system) in SYSTEMS.iter().enumerate().filter(|(_, s)| s.len() == 3) {
            let rows: Vec<_> = system
                .iter()
                .enumerate()
                .map(|(i, latex)| row(latex, hand, 7 + s as u64 + i as u64, i))
                .collect();
            for order in Order::ALL {
                let case = page(&rows, Some((Mark::CurledBrace, order)));
                let what = format!("{} {system:?}, {order:?}", hand.name());
                let (_, ids, latex) = read(&case).unwrap_or_else(|| panic!("{what}"));
                assert_eq!(ids, case.rows, "{what}");
                assert_eq!(latex, case.latex, "{what}");
            }
        }
    }
}

#[test]
fn parentheses_angle_brackets_and_tall_symbols_are_no_system() {
    for hand in HANDS {
        for (s, system) in SYSTEMS.iter().enumerate() {
            let rows: Vec<_> = system
                .iter()
                .enumerate()
                .map(|(i, latex)| row(latex, hand, 7 + s as u64 + i as u64, i))
                .collect();
            for mark in [Mark::Parenthesis, Mark::Angle] {
                for order in Order::ALL {
                    let case = page(&rows, Some((mark, order)));
                    assert_eq!(
                        read(&case),
                        None,
                        "{} {system:?}, {} {order:?}",
                        hand.name(),
                        mark.name()
                    );
                }
            }
            assert_eq!(read(&page(&rows, None)), None, "{} {system:?}", hand.name());
        }
        for (s, latex) in TALL.iter().enumerate() {
            let case = page(&[row(latex, hand, 3 + s as u64, 0)], None);
            assert_eq!(read(&case), None, "{} {latex}", hand.name());
        }
    }
}

#[cfg(feature = "serde")]
/// A valid maths result v1 candidate for `latex`, one stroke per symbol.
fn exact(latex: &str) -> MathCandidate {
    let graph =
        inkcommons_math::LabelGraph::from_tree(&inkcommons_math::latex::parse(latex).unwrap());
    let symbols = graph
        .symbols
        .iter()
        .enumerate()
        .map(|(i, s)| MathSymbol {
            label: s.symbol.latex().into(),
            score: 0.9,
            ink: vec![InkRange {
                stroke: i as u32,
                start: 0,
                end: 2,
            }],
            alternatives: Vec::new(),
        })
        .collect();
    let relations = graph
        .edges
        .iter()
        .map(|e| inkcommons_recognizer::math::MathRelation {
            parent: e.parent as u32,
            child: e.child as u32,
            relation: e.relation,
        })
        .collect();
    MathCandidate {
        score: 0.8,
        symbols,
        relations,
        latex: graph.canonical_latex().unwrap(),
        mathml: graph.mathml().unwrap(),
        unassigned: Vec::new(),
    }
}

#[cfg(feature = "serde")]
#[test]
fn the_schema_example_is_a_serialized_system() {
    use inkcommons_recognizer::page::{MathSystem, SystemRow};
    let row = |latex: &str, strokes: Vec<u32>| SystemRow {
        strokes,
        result: MathRecognition {
            version: 1,
            vocabulary: "inkcommons-math/1".into(),
            partial: false,
            model: Model {
                id: "inkcommons-math-stroke-model".into(),
                version: "m8.16".into(),
            },
            candidates: vec![exact(latex)],
        },
    };
    let system = MathSystem {
        brace: 0,
        rows: vec![
            row("x = 1", vec![1, 2, 3, 4]),
            row("y = 2", vec![5, 6, 7, 8]),
        ],
    };
    let json = serde_json::to_value(&system).unwrap();
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../schema/examples/math-system.v1.json"
    );
    if std::env::var_os("WRITE_EXAMPLE").is_some() {
        std::fs::write(path, serde_json::to_string_pretty(&json).unwrap() + "\n").unwrap();
    }
    let example: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    assert_eq!(json, example);
    assert_eq!(
        json["latex"],
        "\\begin{cases} x = 1 \\\\ y = 2 \\end{cases}"
    );
    // A row that is not one final candidate is refused.
    let mut bad = system.clone();
    bad.rows[1].result.candidates.push(exact("y = 3"));
    assert!(serde_json::to_value(&bad).is_err());
    let mut lonely = system;
    lonely.rows.pop();
    assert!(serde_json::to_value(&lonely).is_err());
}
