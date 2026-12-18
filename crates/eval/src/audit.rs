//! Compare delayed-mark detection with the marks in labelled synthetic ink.
//!
//! ```text
//! inkrec mark-audit corpus split [--school-order]
//! ```
//!
//! Prints one row per language. A truth mark is delayed when a body stroke
//! is written between it and its host. Detection runs in
//! `MarkOrder::Strokes` and `MarkOrder::Split`.
use crate::CliResult as Result;
use inkcommons_eval::marks::{school_order, truth_marks};
use inkcommons_inkml::profile;
use inkcommons_recognizer::marks::{detect, MarkOrder};
use serde_json::Value;
use std::fs;
use std::path::Path;

#[derive(Default)]
struct Counts {
    samples: usize,
    strokes: usize,
    marks: usize,
    delayed: usize,
    moved: usize,
    right_host: usize,
    wrong_host: usize,
    not_mark: usize,
    delayed_found: usize,
}

pub fn run(corpus: &Path, split: &str, flags: &[&str]) -> Result<()> {
    let verbose = flags.contains(&"--verbose");
    let flags: Vec<&str> = flags
        .iter()
        .copied()
        .filter(|f| *f != "--verbose")
        .collect();
    let school = match flags.as_slice() {
        [] => false,
        ["--school-order"] => true,
        _ => return Err("expected --school-order or nothing".into()),
    };
    let manifest: Value = serde_json::from_slice(&fs::read(corpus.join("manifest.json"))?)?;
    println!(
        "language\tmode\tsamples\tstrokes\tmarks\tdelayed\tmoved\tright_host\twrong_host\tnot_mark\tdelayed_found"
    );
    for lang in ["fr", "en"] {
        let group = format!("{split}/{lang}");
        if manifest["counts"].get(&group).is_none() {
            continue;
        }
        for (name, mode) in [("strokes", MarkOrder::Strokes), ("split", MarkOrder::Split)] {
            let mut c = Counts::default();
            let index = fs::read_to_string(corpus.join(&group).join("index.jsonl"))?;
            for line in index.lines() {
                let row: Value = serde_json::from_str(line)?;
                let path = row["path"].as_str().ok_or("missing path")?;
                let (mut doc, annotations) =
                    profile::read(&fs::read_to_string(corpus.join(path))?)?;
                let truth = annotations.truth.ok_or("missing truth")?;
                let marks = truth_marks(&truth, &annotations.truth_spans, &doc.ink)
                    .ok_or("missing truth spans")?;
                // Positions of original strokes in the evaluated order.
                let mut position: Vec<usize> = (0..doc.ink.strokes.len()).collect();
                if school {
                    let order = school_order(&truth, &annotations.truth_spans, &doc.ink)
                        .ok_or("missing truth spans")?;
                    for (k, s) in order.strokes().into_iter().enumerate() {
                        position[s as usize] = k;
                    }
                    doc.ink = order.apply(&doc.ink);
                }
                let mut original = vec![0; position.len()];
                for (s, &k) in position.iter().enumerate() {
                    original[k] = s;
                }
                let found = detect(&doc.ink, mode);
                c.samples += 1;
                c.strokes += position.len();
                for (s, host) in marks.host.iter().enumerate() {
                    let Some(h) = host else { continue };
                    c.marks += 1;
                    let (ph, pm) = (position[*h as usize], position[s]);
                    let delayed = (ph + 1..pm).any(|k| {
                        marks.host[original[k]].is_none() && !doc.ink.strokes[k].points.is_empty()
                    });
                    c.delayed += usize::from(delayed);
                    let detected = found[pm].map(|k| original[k as usize] as u32);
                    c.delayed_found += usize::from(delayed && detected == Some(*h));
                }
                for (k, host) in found.iter().enumerate() {
                    let Some(host) = host else { continue };
                    c.moved += 1;
                    let s = original[k];
                    if verbose {
                        eprintln!(
                            "{path}\t{truth}\tstroke {s} host {} truth {:?} spans {:?}",
                            original[*host as usize],
                            marks.host[s],
                            annotations
                                .truth_spans
                                .iter()
                                .map(|sp| sp
                                    .ink
                                    .iter()
                                    .map(|r| format!("{}:{}-{}", r.stroke, r.start, r.end))
                                    .collect::<Vec<_>>())
                                .collect::<Vec<_>>()
                        );
                    }
                    match marks.host[s] {
                        Some(h) if h as usize == original[*host as usize] => c.right_host += 1,
                        Some(_) => c.wrong_host += 1,
                        None => c.not_mark += 1,
                    }
                }
            }
            println!(
                "{lang}\t{name}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                c.samples,
                c.strokes,
                c.marks,
                c.delayed,
                c.moved,
                c.right_host,
                c.wrong_host,
                c.not_mark,
                c.delayed_found
            );
        }
    }
    Ok(())
}
