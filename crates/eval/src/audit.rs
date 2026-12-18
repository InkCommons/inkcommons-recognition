//! Compare delayed-mark detection with the marks in labelled synthetic ink.
//!
//! ```text
//! inkrec mark-audit corpus split [--school-order | --letter-order]
//! ```
//!
//! Prints one row per language. A truth mark is delayed when a body stroke
//! is written between it and its host. Detection runs in
//! `MarkOrder::Strokes` and `MarkOrder::Split`.
use crate::CliResult as Result;
use inkcommons_eval::marks::{letter_order, school_order, truth_marks};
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
        ["--letter-order"] => return letter_audit(corpus, split, verbose),
        _ => return Err("expected --school-order, --letter-order or nothing".into()),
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

/// After-the-letter order: every truth mark directly follows the end of its
/// letter's body, which then resumes in a new stroke. Counts marks already
/// in that position in the original ink (`in_place`), body cuts, and pieces
/// that delayed-mark detection would move, split into truth marks and
/// other pieces. Both should be zero.
fn letter_audit(corpus: &Path, split: &str, verbose: bool) -> Result<()> {
    let manifest: Value = serde_json::from_slice(&fs::read(corpus.join("manifest.json"))?)?;
    println!("language\tmode\tsamples\tchanged\tmarks\tin_place\tcuts\tmoved_marks\tmoved_other");
    for lang in ["fr", "en"] {
        let group = format!("{split}/{lang}");
        if manifest["counts"].get(&group).is_none() {
            continue;
        }
        for (name, mode) in [("strokes", MarkOrder::Strokes), ("split", MarkOrder::Split)] {
            let [mut samples, mut changed, mut marks, mut in_place, mut cuts] = [0usize; 5];
            let [mut moved_marks, mut moved_other] = [0usize; 2];
            let index = fs::read_to_string(corpus.join(&group).join("index.jsonl"))?;
            for line in index.lines() {
                let row: Value = serde_json::from_str(line)?;
                let path = row["path"].as_str().ok_or("missing path")?;
                let (doc, annotations) = profile::read(&fs::read_to_string(corpus.join(path))?)?;
                let truth = annotations.truth.ok_or("missing truth")?;
                let spans = &annotations.truth_spans;
                let truth_host = truth_marks(&truth, spans, &doc.ink)
                    .ok_or("missing truth spans")?
                    .host;
                let order = letter_order(&truth, spans, &doc.ink).ok_or("missing truth spans")?;
                let pieces = order.pieces();
                samples += 1;
                changed += usize::from(!order.is_identity());
                cuts += pieces.len() - doc.ink.strokes.len();
                for (k, p) in pieces.iter().enumerate() {
                    let m = p.stroke as usize;
                    if truth_host[m].is_none() {
                        continue;
                    }
                    marks += 1;
                    let before = k.checked_sub(1).map(|j| pieces[j]);
                    in_place += usize::from(before.is_some_and(|b| {
                        b.stroke as usize + 1 == m
                            && b.end as usize == doc.ink.strokes[b.stroke as usize].points.len()
                    }));
                }
                let found = detect(&order.apply(&doc.ink), mode);
                for (k, host) in found.iter().enumerate() {
                    if host.is_some() {
                        if verbose {
                            let p = |p: inkcommons_recognizer::marks::Piece| {
                                format!("{}:{}-{}", p.stroke, p.start, p.end)
                            };
                            eprintln!(
                                "{path}\t{truth}\t{name}\tpiece {k} {} host {} {}\t{}",
                                p(pieces[k]),
                                host.unwrap_or(0),
                                p(pieces[host.unwrap_or(0) as usize]),
                                pieces.iter().map(|q| p(*q)).collect::<Vec<_>>().join(",")
                            );
                        }
                        if truth_host[pieces[k].stroke as usize].is_some() {
                            moved_marks += 1;
                        } else {
                            moved_other += 1;
                        }
                    }
                }
            }
            println!("{lang}\t{name}\t{samples}\t{changed}\t{marks}\t{in_place}\t{cuts}\t{moved_marks}\t{moved_other}");
        }
    }
    Ok(())
}
