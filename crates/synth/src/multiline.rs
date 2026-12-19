//! `inksynth multiline-capture`: a synthetic multi-line capture export, as
//! the capture page's mode "Several lines" writes it
//! (`docs/data/multiline-capture.md`). Each prompt line is written by the
//! engine and laid out below the previous one, on writing lines. It only
//! makes test fixtures: no person writes, consents or licenses anything.

use crate::capture::{capture_document, js, pad_guides};
use crate::Result;
use inkcommons_cursive::{layout_french_hand, FrenchHand, FrenchStyle};
use inkcommons_eval::multiline_prompts::{self, escape, LIST, LIST_ID};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::fs;
use std::path::PathBuf;

const USAGE: &str = "inksynth multiline-capture --out NEW_DIR --prompts p01,p09 [--seed N] [--hand NAME] [--no-licence] [--no-evaluation] [--input METHOD] [--guides X_HEIGHT] [--stroke-lines]";

/// Engine x-height (units), measured on the engine's letters: the scale maps
/// it to the pad's x-height.
const ENGINE_X_HEIGHT: f64 = 0.44;
/// Left margin and indent of an indented line, in line heights.
const MARGIN: f64 = 20.0;
const INDENT: f64 = 0.6;
/// Pause between two lines, in ms.
const LINE_PAUSE: f64 = 600.0;
/// A free paragraph is broken before a line would pass this many characters.
const FREE_WIDTH: usize = 40;

/// The lines the writer writes: the prompt's lines, or the free paragraph
/// broken at spaces.
fn written_lines(prompt: &multiline_prompts::Prompt) -> Vec<String> {
    if !prompt.free {
        return prompt.lines.clone();
    }
    let mut lines: Vec<String> = Vec::new();
    for word in prompt.truth().split(' ') {
        match lines.last_mut() {
            Some(line) if line.chars().count() + 1 + word.chars().count() <= FREE_WIDTH => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_string()),
        }
    }
    lines
}

pub fn main(mut args: impl Iterator<Item = String>) -> Result<()> {
    let (mut out, mut ids, mut seed, mut hand) = (None, None, 7u64, FrenchHand::Connected);
    let (mut licence, mut evaluation, mut stroke_lines) = (true, true, false);
    let mut input = None;
    let mut x_height = 30.0;
    while let Some(flag) = args.next() {
        let mut value = || args.next().ok_or(USAGE);
        match flag.as_str() {
            "--out" => out = Some(PathBuf::from(value()?)),
            "--prompts" => ids = Some(value()?),
            "--seed" => seed = value()?.parse()?,
            "--hand" => hand = FrenchHand::from_name(&value()?).ok_or("unknown hand")?,
            "--no-licence" => licence = false,
            "--no-evaluation" => evaluation = false,
            "--input" => input = Some(value()?),
            // The pad's x-height (CSS px); writing lines of x / 0.26.
            "--guides" => x_height = value()?.parse()?,
            // Record which strokes belong to which truth line.
            "--stroke-lines" => stroke_lines = true,
            _ => return Err(USAGE.into()),
        }
    }
    let out = out.ok_or(USAGE)?;
    let ids = ids.ok_or(USAGE)?;
    let list = multiline_prompts::repository();
    let mut guides = pad_guides(x_height);
    let line_height = guides["lineHeight"].as_f64().expect("a number");
    let baseline = guides["baselineY"].as_f64().expect("a number");
    guides["paper"] = json!("lines");
    guides["paperSize"] = guides["lineHeight"].clone();
    let scale = guides["xHeight"].as_f64().expect("a number") / ENGINE_X_HEIGHT;
    let mut language = None;
    let (mut samples, mut refs) = (Vec::new(), String::new());
    fs::create_dir(&out)?;
    for (i, id) in ids.split(',').enumerate() {
        let prompt = list
            .get(id)
            .ok_or_else(|| format!("{id}: unknown prompt"))?;
        if *language.get_or_insert(prompt.language.clone()) != prompt.language {
            return Err("the prompts of a session share one language".into());
        }
        let mut traces: Vec<Vec<String>> = Vec::new();
        let mut lines_of_strokes: Vec<Vec<usize>> = Vec::new();
        let mut clock = 0.0;
        for (row, text) in written_lines(prompt).iter().enumerate() {
            let points = layout_french_hand(
                text,
                seed + 31 * i as u64 + row as u64,
                &hand.pen(),
                &FrenchStyle::default(),
                hand,
            )
            .map_err(|e| format!("{id}: {text:?}: {e:?}"))?;
            let indent = if prompt.indent.contains(&row) {
                INDENT * line_height
            } else {
                0.0
            };
            let y0 = baseline + row as f64 * line_height;
            let start = points.first().map_or(0.0, |p| p.time_ms);
            let mut strokes = Vec::new();
            for (k, p) in points.iter().enumerate() {
                let first = p.pen_down == 0 || k == 0;
                let last = points.get(k + 1).is_none_or(|q| q.pen_down == 0);
                if first {
                    strokes.push(traces.len());
                    traces.push(Vec::new());
                } else if !last && k % 4 != 0 {
                    // About 70 points a second, as a browser reports them.
                    continue;
                }
                traces.last_mut().expect("a trace").push(format!(
                    "{} {} {} {}",
                    js(MARGIN + indent + p.x * scale),
                    js(y0 + p.y * scale),
                    js((clock + p.time_ms - start).round()),
                    js(p.pressure)
                ));
            }
            clock += points.last().map_or(0.0, |p| p.time_ms - start) + LINE_PAUSE;
            lines_of_strokes.push(strokes);
        }
        let traces: Vec<String> = traces.iter().map(|t| t.join(", ")).collect();
        let truth = prompt.truth();
        let sample = format!("lines-{:04}", i + 1);
        let file = format!("{sample}.inkml");
        fs::write(
            out.join(&file),
            capture_document(
                &traces,
                None,
                &[
                    ("truth", &truth),
                    ("source", "inkcommons-multiline-capture"),
                    ("language", &prompt.language),
                    ("prompt", id),
                ],
            ),
        )?;
        refs.push_str(&format!("{sample}\t{id}\t{}\n", escape(&truth)));
        let mut entry = json!({
            "id": sample, "file": file, "prompt": id, "text": truth,
            "lines": prompt.expected_lines(), "lang": prompt.language,
            "confirmed": true, "pointerTypes": vec!["pen"; traces.len()],
            "guides": guides,
        });
        // One entry per truth line: a free prompt's truth is one line.
        if stroke_lines {
            entry["strokeLines"] = if prompt.free {
                json!([lines_of_strokes.concat()])
            } else {
                json!(lines_of_strokes)
            };
        }
        samples.push(entry);
    }
    let mut manifest = json!({
        "version": 1,
        "kind": "multiline",
        "prompts": {"list": LIST_ID, "version": list.version,
                    "sha256": format!("{:x}", Sha256::digest(LIST))},
        "language": language.ok_or(USAGE)?,
        "device": "tablet",
        "units": {"X": "CSS px", "Y": "CSS px", "T": "ms from first point of sample",
                  "F": "PointerEvent.pressure"},
        "contributor": {"version": 1, "credit": "anonymous",
                        "uses": {"evaluation": evaluation, "training": false}},
        "licence": {"id": "CC-BY-4.0",
                    "url": "https://creativecommons.org/licenses/by/4.0/legalcode.en",
                    "accepted": licence},
        "publishable": licence && evaluation,
        "confirmation": "sample",
        "samples": samples,
    });
    if let Some(method) = input {
        let mut value = json!({"method": method, "guessed": method});
        if method == "other" {
            value["detail"] = json!("synthetic");
        }
        manifest["input"] = value;
    }
    fs::write(out.join("refs.tsv"), refs)?;
    fs::write(
        out.join("manifest.json"),
        serde_json::to_string_pretty(&manifest)? + "\n",
    )?;
    println!("{}", out.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn free_paragraphs_break_at_spaces_and_keep_every_word() {
        let list = multiline_prompts::repository();
        let free = list.prompts.iter().find(|p| p.free).unwrap();
        let lines = written_lines(free);
        assert!(lines.len() >= 2);
        assert!(lines.iter().all(|l| l.chars().count() <= FREE_WIDTH));
        assert_eq!(lines.join(" "), free.truth());
        let written = list.prompts.iter().find(|p| !p.free).unwrap();
        assert_eq!(written_lines(written), written.lines);
    }
}
