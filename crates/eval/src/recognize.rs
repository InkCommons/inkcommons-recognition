//! Recognise one InkML file and print the ranked candidates.
//!
//! ```text
//! inkrec recognize model.safetensors line.inkml LANGUAGE
//!     [--lm FILE WEIGHT WORD_BONUS CHAR_BONUS] [--mark-order off|strokes|split] [--order 0,2,3,1,4]
//!     [--output-type TYPE] [--beam WIDTH]
//!     [--symbol-lm FILE ORDER WEIGHT WORD_BONUS CHAR_BONUS class|plain]
//!     [--multiline]
//! ```
//!
//! The LM file is used at order four with beam width four, the M2.4d
//! settings. `--order` recognises an explicit stroke permutation instead.
//! `--output-type` constrains the reading (ADR 0026), `--beam` sets the
//! width and `--symbol-lm` adds a character LM for types without words
//! (ADR 0031). `--multiline` splits the ink into text lines first
//! (`lines::segment_lines`), reads each line on its own and prints, per
//! line, its strokes, box and candidates, then the best readings joined
//! with newlines.
use crate::CliResult as Result;
use inkcommons_recognizer::decode::{BeamOptions, LanguageModel, OutputType, SymbolLm};
use inkcommons_recognizer::lines::recognize_lines;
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
    let mut width = 4;
    let mut symbol: Option<(LanguageModel, [&str; 5])> = None;
    let mut weights = (0.0, 0.0, 0.0);
    let mut multiline = false;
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
            ("--output-type", [name, tail @ ..]) => {
                options.output_type = OutputType::from_name(name).ok_or(
                    "expected --output-type auto, text, number, alphanumeric or inline-math",
                )?;
                tail
            }
            ("--multiline", tail) => {
                multiline = true;
                tail
            }
            ("--beam", [value, tail @ ..]) => {
                width = value.parse()?;
                tail
            }
            ("--symbol-lm", [file, order, weight, word, char, mode, tail @ ..]) => {
                let lm = LanguageModel::from_bytes(&fs::read(file)?)?;
                symbol = Some((lm, [order, weight, word, char, mode]));
                tail
            }
            _ => return Err(format!("unexpected argument {flag}").into()),
        };
    }
    let symbol_lm = match &symbol {
        None => None,
        Some((lm, [order, weight, word, char, mode])) => Some(SymbolLm {
            lm,
            order: order.parse()?,
            weight: weight.parse()?,
            word_bonus: word.parse()?,
            char_bonus: char.parse()?,
            numeric_class: match *mode {
                "class" => true,
                "plain" => false,
                _ => return Err("expected --symbol-lm ... class or plain".into()),
            },
        }),
    };
    let beam = BeamOptions {
        width,
        symbol_lm,
        output_type: options.output_type,
        lm: lm.as_ref(),
        lm_order: if lm.is_some() { 4 } else { usize::MAX },
        lm_weight: if lm.is_some() { weights.0 } else { 1.0 },
        word_bonus: weights.1,
        char_bonus: weights.2,
        ..Default::default()
    };
    if multiline {
        let read = recognize_lines(&ink, |line| model.recognize_with_beam(line, &options, beam))?;
        for (k, (line, result)) in read.lines.iter().zip(&read.results).enumerate() {
            let strokes: Vec<String> = line.strokes.iter().map(u32::to_string).collect();
            let [x0, y0, x1, y1] = line.bbox;
            println!(
                "line\t{}\tstrokes {}\tbox {x0:.1} {y0:.1} {x1:.1} {y1:.1}\tslope {:.3}",
                k + 1,
                strokes.join(","),
                line.slope
            );
            for candidate in &result.candidates {
                println!("{:.4}\t{}", candidate.score, candidate.text);
            }
        }
        println!("text\t{}", read.text().replace('\n', "\\n"));
        return Ok(());
    }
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
