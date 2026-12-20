//! Diagnostic for one-stroke, isolated French g/y samples. No training or ink writes.
//! Usage and measurement limits in eval/reports/upper-bowl.md.
use inkcommons_recognizer::bowl::{detect, Bowl, Evidence, MAX_POINTS};
use inkcommons_recognizer::decode::{BeamOptions, LanguageModel, OutputType};
use inkcommons_recognizer::preprocess::preprocess;
use inkcommons_recognizer::{CtcRecognizer, Ink, Options, Point, Stroke};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::error::Error;
use std::fs;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn read(model: &CtcRecognizer, lm: &LanguageModel, ink: &Ink) -> Result<Value> {
    let mut readings = json!({});
    for (key, output_type, language) in [
        ("optical", OutputType::Auto, None),
        ("auto", OutputType::Auto, Some(lm)),
        ("text", OutputType::Text, Some(lm)),
    ] {
        let options = Options {
            languages: vec!["fr".into()],
            output_type,
            max_candidates: 4,
            ..Default::default()
        };
        let beam = BeamOptions {
            width: 4,
            lm: language,
            lm_order: 4,
            lm_weight: 0.35,
            word_bonus: if language.is_some() { 1.5 } else { 0.0 },
            char_bonus: if language.is_some() { 1.0 } else { 0.0 },
            ..Default::default()
        };
        let result = model.recognize_with_beam(ink, &options, beam)?;
        readings[key] = json!(result.candidates.first().map(|c| &c.text));
        if key == "auto" {
            let adjusted = model.recognize_with_bowls(ink, &options, beam)?;
            adjusted.validate_for(ink)?;
            readings["autoWithBowls"] = json!(adjusted.best().map(|c| &c.text));
        }
    }
    Ok(readings)
}

// A second intervention keeps all sampled times, pressures and y positions.
// Squeeze only the incoming arc horizontally against its left edge.
fn squeeze(p: &[Point], b: &Bowl, fraction: f32) -> Vec<Point> {
    let mut moved = p.to_vec();
    let x = p[b.left].x;
    for q in &mut moved[..b.left] {
        q.x += (x - q.x) * fraction;
    }
    moved
}

fn scores(model: &CtcRecognizer, lm: &LanguageModel, points: Vec<Point>) -> Result<Value> {
    let ink = Ink {
        strokes: vec![Stroke { points }],
    };
    let features = preprocess(&ink, model.feature_config())?;
    let log_probs = model.log_probs(&features.rows)?;
    let score = |text| model.alphabet().ctc_score(&log_probs, text);
    Ok(json!({
        "logGOverY": score("g")? - score("y")?,
        "logGOverNine": score("g")? - score("9")?,
        "reading": read(model, lm, &ink)?,
    }))
}

fn annotate(row: &mut Value, m: Evidence) {
    row["tipGap"] = json!(m.gap);
    row["contact"] = json!(m.contact);
    row["upperArea"] = json!(m.upper_area);
    row["lowerArea"] = json!(m.lower_area);
    row["recovery"] = json!(m.recovery);
}

fn probe(model: &CtcRecognizer, lm: &LanguageModel, stroke: &Stroke) -> Result<Value> {
    let p = &stroke.points;
    // Bound the segment-pair scan on this isolated-letter diagnostic.
    if p.len() > MAX_POINTS {
        return Ok(json!({"status":"too-many-points"}));
    }
    let Some(b) = detect(p) else {
        return Ok(json!({"status":"no-upper-turn"}));
    };
    let mut rows = vec![];
    // At most 33 cuts, including the unmodified stroke and the left edge.
    let steps = b.left.min(32);
    for step in 0..=steps {
        let cut = step * b.left / steps.max(1);
        let mut row = scores(model, lm, p[cut..].to_vec())?;
        row["cut"] = json!(cut);
        let m = b.measure(p, cut).ok_or("invalid measurement")?;
        annotate(&mut row, m);
        rows.push(row);
    }
    let mut squeezed = vec![];
    if b.left > 0 {
        for step in 1..=10 {
            let moved = squeeze(p, &b, step as f32 / 10.0);
            let m = b.measure(&moved, 0).ok_or("invalid measurement")?;
            let mut row = scores(model, lm, moved)?;
            row["squeezePercent"] = json!(10 * step);
            annotate(&mut row, m);
            squeezed.push(row);
        }
    }
    Ok(
        json!({"status":"measured", "left":b.left, "bottom":b.bottom, "tip":b.tip,
        "rows":rows, "squeezed":squeezed}),
    )
}

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args_os().collect();
    if args.len() != 5 {
        return Err("usage: upper_bowl WEIGHTS ALPHABET FR-4.LM INPUT.INKML".into());
    }
    let weights = fs::read(&args[1])?;
    let alphabet = fs::read(&args[2])?;
    let language = fs::read(&args[3])?;
    let model = CtcRecognizer::from_bytes(&weights, &alphabet)?;
    let lm = LanguageModel::from_bytes(&language)?;
    let ink = inkcommons_inkml::read(&fs::read_to_string(&args[4])?)?.ink;
    let hash = |bytes: &[u8]| format!("{:x}", Sha256::digest(bytes));
    let strokes = ink
        .strokes
        .iter()
        .map(|s| probe(&model, &lm, s))
        .collect::<Result<Vec<_>>>()?;
    let report = json!({
        "version":1, "weightsSha256":hash(&weights), "alphabetSha256":hash(&alphabet),
        "lmSha256":hash(&language), "line":read(&model, &lm, &ink)?, "strokes":strokes
    });
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn squeezing_preserves_channels_and_all_points_after_the_arc() {
        let mut p = [(2., 0.), (0., 0.), (0., 1.), (1., 2.), (2., 0.), (2., 6.)]
            .map(|(x, y)| Point::new(x, y));
        p[0].t = Some(5.);
        p[0].pressure = Some(0.7);
        let b = detect(&p).unwrap();
        let compressed = squeeze(&p, &b, 0.5);
        assert_eq!(b.measure(&compressed, 0).unwrap().gap, 0.5);
        assert_eq!(&compressed[b.left..], &p[b.left..]);
        assert_eq!(compressed[0], Point { x: 1., ..p[0] });
        assert_eq!(p[0].x, 2.);
    }
}
