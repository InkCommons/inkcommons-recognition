//! `inkrec math-read`: read one InkML file as one formula and print the
//! maths result v1 as one line of JSON.
//!
//! ```text
//! inkrec math-read pairs_dir context_dir formula.inkml [--candidates N]
//!     [--prior FILE WEIGHT] [--model ID VERSION] [--systems]
//! ```
//!
//! With `--systems`, a braced system of equations prints a maths system
//! result instead (ADR 0050, proposed): `\begin{cases} … \end{cases}` and
//! one maths result per row. Other ink prints the usual maths result.
//!
//! Every stroke of the file belongs to the formula, in capture order. The
//! reading is the one of `page::recognize_math_region_rescored`, which the
//! WebAssembly maths module and the C interface (`crates/capi`) also call,
//! so this command is their native reference.
use crate::math_recognize::load;
use crate::CliResult as Result;
use inkcommons_recognizer::math_parse::Rescoring;
use inkcommons_recognizer::math_prior::LatexPrior;
use inkcommons_recognizer::page::{recognize_math_region_rescored, recognize_math_system};
use inkcommons_recognizer::symbol_mlp::StrokeModel;
use inkcommons_recognizer::Model;
use std::fs;
use std::path::Path;

pub fn run(pairs: &str, context: &str, inkml: &str, flags: &[&str]) -> Result<()> {
    let mut candidates = 5;
    let mut prior = None;
    let mut id = Model {
        id: "inkrec/math-read".into(),
        version: "0".into(),
    };
    let mut systems = false;
    let mut rest = flags;
    while let [flag, tail @ ..] = rest {
        rest = match (*flag, tail) {
            ("--candidates", [n, tail @ ..]) => {
                candidates = n.parse()?;
                tail
            }
            ("--prior", [file, weight, tail @ ..]) => {
                let weight: f32 = weight.parse()?;
                if !(weight.is_finite() && weight > 0.) {
                    return Err("expected a positive prior weight".into());
                }
                prior = Some((LatexPrior::from_text(&fs::read_to_string(file)?)?, weight));
                tail
            }
            ("--systems", tail) => {
                systems = true;
                tail
            }
            ("--model", [name, version, tail @ ..]) => {
                id = Model {
                    id: (*name).into(),
                    version: (*version).into(),
                };
                tail
            }
            _ => return Err(format!("unexpected argument {flag}").into()),
        };
    }
    if !(1..=16).contains(&candidates) {
        return Err("expected between 1 and 16 candidates".into());
    }
    let model = StrokeModel::new(
        load(Path::new(pairs), "pairs")?,
        load(Path::new(context), "context")?,
    )?;
    let ink = inkcommons_inkml::read(&fs::read_to_string(inkml)?)?.ink;
    let strokes: Vec<u32> = (0..ink.strokes.len() as u32).collect();
    let rescoring = prior.as_ref().map(|(prior, weight)| Rescoring {
        prior,
        weight: *weight,
    });
    if systems {
        if let Some(system) = recognize_math_system(&model, &ink, &id, rescoring.as_ref()) {
            println!("{}", serde_json::to_string(&system)?);
            return Ok(());
        }
    }
    let result = recognize_math_region_rescored(
        &model,
        &ink,
        &strokes,
        &id,
        candidates,
        rescoring.as_ref(),
    )?;
    println!("{}", serde_json::to_string(&result)?);
    Ok(())
}
