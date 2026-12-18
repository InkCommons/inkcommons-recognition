//! Recognise one InkML file and print the ranked candidates.
//!
//! ```text
//! inkrec recognize model.safetensors line.inkml LANGUAGE
//!     [--lm FILE WEIGHT WORD_BONUS CHAR_BONUS] [--mark-order off|strokes|split] [--order 0,2,3,1,4]
//! ```
//!
//! The LM file is used at order four with beam width four, the M2.4d
//! settings. `--order` recognises an explicit stroke permutation instead.
use crate::CliResult as Result;
use inkcommons_recognizer::decode::{BeamOptions, LanguageModel};
use inkcommons_recognizer::marks::{delayed_marks, MarkOrder, StrokeOrder};
use inkcommons_recognizer::{CtcRecognizer, Options};
use std::fs;
use std::path::Path;

pub fn run(weights: &str, inkml: &str, language: &str, flags: &[&str]) -> Result<()> {
    let model = CtcRecognizer::from_bytes(
        &fs::read(weights)?,
        &fs::read(Path::new(weights).with_extension("alphabet.txt"))?,
    )?;
    let mut ink = inkcommons_inkml::read(&fs::read_to_string(inkml)?)?.ink;
    let mut options = Options {
        languages: vec![language.into()],
        max_candidates: 4,
        ..Default::default()
    };
    let mut lm = None;
    let mut weights = (0.0, 0.0, 0.0);
    let mut rest = flags;
    while let [flag, tail @ ..] = rest {
        rest = match (*flag, tail) {
            ("--mark-order", [mode, tail @ ..]) => {
                options.mark_order = match *mode {
                    "off" => MarkOrder::Off,
                    "strokes" => MarkOrder::Strokes,
                    "split" => MarkOrder::Split,
                    _ => return Err("expected --mark-order off, strokes or split".into()),
                };
                tail
            }
            ("--order", [list, tail @ ..]) => {
                let order = list
                    .split(',')
                    .map(str::parse)
                    .collect::<std::result::Result<Vec<u32>, _>>()?;
                let order = StrokeOrder::from_order(&ink, &order)
                    .ok_or("expected a permutation of every stroke")?;
                ink = order.apply(&ink);
                tail
            }
            ("--lm", [file, weight, word, char, tail @ ..]) => {
                lm = Some(LanguageModel::from_bytes(&fs::read(file)?)?);
                weights = (weight.parse()?, word.parse()?, char.parse()?);
                tail
            }
            _ => return Err(format!("unexpected argument {flag}").into()),
        };
    }
    let beam = BeamOptions {
        width: 4,
        lm: lm.as_ref(),
        lm_order: if lm.is_some() { 4 } else { usize::MAX },
        lm_weight: if lm.is_some() { weights.0 } else { 1.0 },
        word_bonus: weights.1,
        char_bonus: weights.2,
        ..Default::default()
    };
    let order = delayed_marks(&ink, options.mark_order);
    let pieces: Vec<String> = order
        .pieces()
        .iter()
        .map(|p| format!("{}:{}-{}", p.stroke, p.start, p.end))
        .collect();
    println!("order\t{}", pieces.join(" "));
    let result = model.recognize_with_beam(&ink, &options, beam)?;
    for candidate in &result.candidates {
        println!("{:.4}\t{}", candidate.score, candidate.text);
    }
    Ok(())
}
