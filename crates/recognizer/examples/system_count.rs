//! Before/after count of braced systems on synthetic ink, with a maths model.
//!
//! ```text
//! cargo run --release -p inkcommons-recognizer --example system_count -- MODEL_DIR [PRIOR_WEIGHT]
//! ```
//!
//! `MODEL_DIR` holds `pairs.safetensors`, `pairs.alphabet.txt`,
//! `context.safetensors`, `context.alphabet.txt` and, for a prior weight,
//! `latex-prior.tsv`, such as the public M8.16 preview model. Rows are
//! written by the Cursive formula layout in each of the ten hands, with a
//! hand-authored mark drawn first, between the rows or last. Before: the
//! whole ink read as one formula, as `inkrec math-read` does without
//! `--systems`. After: the system reader. Synthetic ink only.
#[path = "../tests/support/systems.rs"]
mod support;

use inkcommons_cursive::FrenchHand;
use inkcommons_recognizer::math_parse::Rescoring;
use inkcommons_recognizer::math_prior::LatexPrior;
use inkcommons_recognizer::page::{recognize_math_region_rescored, recognize_math_system};
use inkcommons_recognizer::symbol_mlp::{StrokeModel, SymbolMlp};
use inkcommons_recognizer::Model;
use std::path::Path;
use support::{page, row, Case, Mark, Order, SYSTEMS, TALL};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let dir = args.next().ok_or("expected MODEL_DIR")?;
    let weight: Option<f32> = args.next().map(|w| w.parse()).transpose()?;
    let dir = Path::new(&dir);
    let mlp = |name: &str| -> Result<SymbolMlp, Box<dyn std::error::Error>> {
        Ok(SymbolMlp::from_bytes(
            &std::fs::read(dir.join(format!("{name}.safetensors")))?,
            &std::fs::read(dir.join(format!("{name}.alphabet.txt")))?,
        )?)
    };
    let model = StrokeModel::new(mlp("pairs")?, mlp("context")?)?;
    let prior = match weight {
        Some(_) => Some(LatexPrior::from_text(&std::fs::read_to_string(
            dir.join("latex-prior.tsv"),
        )?)?),
        None => None,
    };
    let rescoring = prior.as_ref().map(|prior| Rescoring {
        prior,
        weight: weight.unwrap(),
    });
    let id = Model {
        id: "system-count".into(),
        version: "0".into(),
    };
    let rescoring = rescoring.as_ref();
    let expected = |case: &Case| {
        format!(
            "\\begin{{cases}} {} \\end{{cases}}",
            case.latex.join(" \\\\ ")
        )
    };
    let read = |case: &Case| {
        let system = recognize_math_system(&model, &case.ink, &id, rescoring);
        let strokes: Vec<u32> = (0..case.ink.strokes.len() as u32).collect();
        let before = recognize_math_region_rescored(&model, &case.ink, &strokes, &id, 5, rescoring)
            .ok()
            .and_then(|r| r.candidates.first().map(|c| c.latex.clone()))
            .unwrap_or_default();
        (before, system)
    };
    println!("hand\tsystem\tmark\torder\tbefore\tafter");
    let (mut positives, mut before_ok, mut after_ok, mut found, mut rows_ok, mut rows) =
        (0, 0, 0, 0, 0, 0);
    let (mut negatives, mut false_systems) = (0, 0);
    for hand in FrenchHand::ALL {
        for (s, system) in SYSTEMS.iter().enumerate() {
            let written: Vec<_> = system
                .iter()
                .enumerate()
                .map(|(i, latex)| row(latex, hand, 7 + s as u64 + i as u64, i))
                .collect();
            for mark in Mark::ALL {
                for order in Order::ALL {
                    let case = page(&written, Some((mark, order)));
                    let (before, after) = read(&case);
                    let after_latex = after.as_ref().map(|s| s.latex()).unwrap_or_default();
                    println!(
                        "{}\t{s}\t{}\t{order:?}\t{before}\t{after_latex}",
                        hand.name(),
                        mark.name()
                    );
                    if mark.is_brace() {
                        positives += 1;
                        before_ok += usize::from(before == expected(&case));
                        after_ok += usize::from(after_latex == expected(&case));
                        found += usize::from(after.is_some());
                        rows += case.latex.len();
                        if let Some(sys) = &after {
                            rows_ok += sys
                                .rows
                                .iter()
                                .zip(&case.latex)
                                .filter(|(r, l)| &r.candidate().latex == *l)
                                .count();
                        }
                    } else {
                        negatives += 1;
                        false_systems += usize::from(after.is_some());
                    }
                }
            }
            negatives += 1;
            false_systems += usize::from(read(&page(&written, None)).1.is_some());
        }
        for (s, latex) in TALL.iter().enumerate() {
            negatives += 1;
            false_systems += usize::from(
                read(&page(&[row(latex, hand, 3 + s as u64, 0)], None))
                    .1
                    .is_some(),
            );
        }
    }
    eprintln!(
        "positives {positives}: before {before_ok} exact, after {after_ok} exact \
         ({found} systems found, rows exact {rows_ok}/{rows}); \
         negatives {negatives}: {false_systems} read as a system"
    );
    Ok(())
}
