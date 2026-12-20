//! `inksynth math-capture`: a synthetic maths capture export, as the capture
//! page writes it (`docs/data/math-capture.md`), with formulas from the
//! prompt list written by the engine. It only makes test fixtures: no
//! person writes, consents or licenses anything.

use crate::math::engine_row;
use crate::Result;
use inkcommons_cursive::{layout_formula, FormulaOptions, FrenchHand};
use inkcommons_eval::math_prompts::{self, EVAL_LIST_ID, LIST_ID};
use inkcommons_math::latex;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::fs;
use std::path::PathBuf;

const USAGE: &str = "inksynth math-capture --out NEW_DIR --prompts m01,m02 [--seed N] [--hand NAME] [--no-licence] [--no-evaluation] [--list 1|2|3|eval] [--input METHOD] [--guides X_HEIGHT] [--times]";

/// CSS pixels per engine unit, close to a formula written on a phone.
const SCALE: f64 = 40.0;

/// A number as JavaScript's `String(Number(...))` writes it, for values
/// rounded to at most three decimals.
pub(crate) fn js(value: f64) -> String {
    let rounded = (value * 1000.0).round() / 1000.0;
    if rounded == 0.0 {
        return "0".into();
    }
    let text = format!("{rounded:.3}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    text.to_string()
}

/// One InkML document in the capture profile with the maths annotations.
/// With `started_at`, the context ends with the `<timestamp>` the T channel
/// counts from (docs/spec/inkml-profile.md).
fn document(traces: &[String], latex: &str, prompt: &str, started_at: Option<&str>) -> String {
    capture_document(
        traces,
        started_at,
        &[
            ("truth", latex),
            ("source", "inkcommons-math-capture"),
            ("language", "und"),
            ("prompt", prompt),
        ],
    )
}

/// One InkML document in the capture profile (X, Y, T, F channels and the
/// `inkcommons-profile` annotation) with these annotations first.
pub(crate) fn capture_document(
    traces: &[String],
    started_at: Option<&str>,
    annotations: &[(&str, &str)],
) -> String {
    let timestamp = started_at
        .map(|at| format!("\n    <timestamp xml:id=\"start\" timeString=\"{at}\"/>"))
        .unwrap_or_default();
    let ids: Vec<String> = (0..traces.len()).map(|i| format!("t{i}")).collect();
    let profile = json!({"version": 1, "traceIds": ids, "truthSpans": [], "recognition": null});
    let escape = |s: &str| {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    };
    let body: Vec<String> = traces
        .iter()
        .enumerate()
        .map(|(i, data)| format!("  <trace xml:id=\"t{i}\">{data}</trace>"))
        .collect();
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>
<ink xmlns=\"http://www.w3.org/2003/InkML\">
  <context>
    <traceFormat>
      <channel name=\"X\" type=\"decimal\"/>
      <channel name=\"Y\" type=\"decimal\"/>
      <channel name=\"T\" type=\"decimal\" units=\"ms\"/>
      <channel name=\"F\" type=\"decimal\"/>
    </traceFormat>{timestamp}
  </context>
{}  <annotation type=\"inkcommons-profile\" encoding=\"application/json\">{profile}</annotation>
{}
</ink>
",
        annotations
            .iter()
            .map(|(kind, value)| format!(
                "  <annotation type=\"{kind}\">{}</annotation>\n",
                escape(value)
            ))
            .collect::<String>(),
        body.join("\n")
    )
}

/// A synthetic UTC time on 2026-12-19, `ms` after midnight, as
/// `toISOString` writes it.
fn utc(ms: u64) -> String {
    let (s, ms) = (ms / 1000, ms % 1000);
    assert!(s < 86_400, "one day only");
    format!(
        "2026-12-19T{:02}:{:02}:{:02}.{ms:03}Z",
        s / 3600,
        s / 60 % 60,
        s % 60
    )
}

/// The `guides` of a sample written on a pad with this x-height, rounded to
/// hundredths as the page does: midline at 44 % and baseline at 70 % of the
/// pad, so the line height is x / 0.26.
pub(crate) fn pad_guides(x_height: f64) -> serde_json::Value {
    let round = |v: f64| (v * 100.0).round() / 100.0;
    // Whole numbers without ".0", as JSON.stringify writes them.
    let number = |v: f64| {
        if v.fract() == 0.0 {
            json!(v as i64)
        } else {
            json!(v)
        }
    };
    let line = round(x_height / 0.26);
    json!({"xHeight": number(round(line * 0.26)), "lineHeight": number(line),
           "baselineY": number(round(line * 0.7)), "unit": "CSS px"})
}

pub fn main(mut args: impl Iterator<Item = String>) -> Result<()> {
    let (mut out, mut ids, mut seed, mut hand) = (None, None, 7u64, FrenchHand::Connected);
    let (mut licence, mut evaluation, mut version) = (true, true, 1u32);
    let mut list_id = LIST_ID;
    let mut input = None;
    let mut guides = None;
    let mut times = false;
    while let Some(flag) = args.next() {
        let mut value = || args.next().ok_or(USAGE);
        match flag.as_str() {
            "--out" => out = Some(PathBuf::from(value()?)),
            "--prompts" => ids = Some(value()?),
            "--seed" => seed = value()?.parse()?,
            "--hand" => {
                let name = value()?;
                hand = FrenchHand::ALL
                    .iter()
                    .copied()
                    .find(|h| h.name() == name)
                    .ok_or("unknown hand")?;
            }
            "--no-licence" => licence = false,
            "--no-evaluation" => evaluation = false,
            // `eval`: the Evaluate page's list (math-eval-v1, split eval-extra).
            "--list" => match value()?.as_str() {
                "eval" => (list_id, version) = (EVAL_LIST_ID, 1),
                n => version = n.parse()?,
            },
            // A confirmed input method, as the page writes it, guessed right.
            "--input" => input = Some(value()?),
            // The pad's guides as the page records them for a chosen x-height
            // (CSS px): line height x / 0.26, baseline at 70 % of it.
            "--guides" => guides = Some(pad_guides(value()?.parse()?)),
            // Synthetic writing times: formula i starts at 09:00 + i minutes
            // on 2026-12-19 UTC and ends at its last point.
            "--times" => times = true,
            _ => return Err(USAGE.into()),
        }
    }
    let out = out.ok_or(USAGE)?;
    let ids = ids.ok_or(USAGE)?;
    let list = math_prompts::list_in(list_id, version).ok_or("unknown list version")?;
    fs::create_dir(&out)?;
    let options = FormulaOptions {
        hand,
        ..FormulaOptions::default()
    };
    let (mut samples, mut refs) = (Vec::new(), String::new());
    for (i, id) in ids.split(',').enumerate() {
        let prompt = list
            .get(id)
            .ok_or_else(|| format!("{id}: unknown prompt"))?;
        let row = latex::parse(&prompt.canonical)?;
        crate::math::drawable(&row).map_err(|e| format!("{id}: {e}"))?;
        let gesture = layout_formula(&engine_row(&row), seed + i as u64, &options)
            .map_err(|e| format!("{id}: {e:?}"))?;
        let mut traces: Vec<Vec<String>> = Vec::new();
        let start = gesture.points.first().map_or(0.0, |p| p.time_ms);
        for (k, p) in gesture.points.iter().enumerate() {
            if p.pen_down == 0 || k == 0 {
                traces.push(Vec::new());
            }
            traces.last_mut().expect("a trace").push(format!(
                "{} {} {} {}",
                js(20.0 + p.x * SCALE),
                js(60.0 + p.y * SCALE),
                js((p.time_ms - start).round()),
                js(p.pressure)
            ));
        }
        let traces: Vec<String> = traces.iter().map(|t| t.join(", ")).collect();
        let sample = format!("formula-{:04}", i + 1);
        let file = format!("{sample}.inkml");
        let last = gesture
            .points
            .last()
            .map_or(0.0, |p| (p.time_ms - start).round());
        let written = times.then(|| {
            let begin = 9 * 3_600_000 + i as u64 * 60_000;
            (utc(begin), utc(begin + last as u64))
        });
        let started_at = written.as_ref().map(|(a, _)| a.as_str());
        fs::write(
            out.join(&file),
            document(&traces, &prompt.canonical, id, started_at),
        )?;
        refs.push_str(&format!("{sample}\t{id}\t{}\n", prompt.canonical));
        let mut entry = json!({
            "id": sample, "file": file, "prompt": id, "latex": prompt.canonical,
            "confirmed": true, "pointerTypes": vec!["pen"; traces.len()],
        });
        if let Some(guides) = &guides {
            entry["guides"] = guides.clone();
        }
        if let Some((started_at, ended_at)) = written {
            entry["startedAt"] = json!(started_at);
            entry["endedAt"] = json!(ended_at);
        }
        samples.push(entry);
    }
    let mut manifest = json!({
        "version": 1,
        "kind": "math",
        "prompts": {"list": list_id, "version": list.version,
                    "sha256": format!("{:x}", Sha256::digest(math_prompts::source_in(list_id, version).expect("known list")))},
        "language": "und",
        "device": "tablet",
        "units": {"X": "CSS px", "Y": "CSS px", "T": "ms from first point of sample",
                  "F": "PointerEvent.pressure"},
        "contributor": {"version": 1, "credit": "anonymous",
                        "uses": {"evaluation": evaluation, "training": false}},
        "licence": {"id": "CC-BY-4.0",
                    "url": "https://creativecommons.org/licenses/by/4.0/legalcode.en",
                    "accepted": licence},
        "publishable": licence && evaluation,
        "confirmation": "formula",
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
    use super::js;

    #[test]
    fn numbers_are_written_as_javascript_does() {
        assert_eq!(js(12.0), "12");
        assert_eq!(js(12.5), "12.5");
        assert_eq!(js(0.12345), "0.123");
        assert_eq!(js(-0.0001), "0");
        assert_eq!(js(-3.25), "-3.25");
    }

    #[test]
    fn synthetic_times_are_written_as_to_iso_string_does() {
        assert_eq!(super::utc(0), "2026-12-19T00:00:00.000Z");
        assert_eq!(
            super::utc(9 * 3_600_000 + 61_007),
            "2026-12-19T09:01:01.007Z"
        );
    }
}
