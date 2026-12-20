//! Diagnostic for one-stroke, isolated French g/y samples. No training or ink writes.
//! Usage and measurement limits in eval/reports/upper-bowl.md.
use inkcommons_recognizer::decode::{BeamOptions, LanguageModel, OutputType};
use inkcommons_recognizer::preprocess::preprocess;
use inkcommons_recognizer::{CtcRecognizer, Ink, Options, Point, Stroke};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::error::Error;
use std::fs;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

#[derive(Debug, PartialEq)]
struct Bowl {
    left: usize,
    bottom: usize,
    tip: usize,
}

// Screen coordinates. Ignore small reversals and the first hook of a g.
// Look for a down-up-down movement wholly above the middle of the glyph.
fn bowl(p: &[Point]) -> Option<Bowl> {
    let top = p.iter().map(|q| q.y).reduce(f32::min)?;
    let height = p.iter().map(|q| q.y).reduce(f32::max)? - top;
    if height <= 0.0 {
        return None;
    }
    let threshold = height * 0.1;
    let mut first_y = p[0].y;
    let mut bottom = 0;
    let mut tip = None;
    for (i, q) in p.iter().enumerate() {
        if let Some(t) = tip {
            let peak: Point = p[t];
            if q.y - peak.y >= threshold {
                let left = (0..bottom).min_by(|&a, &b| p[a].x.total_cmp(&p[b].x))?;
                return (p[left].x < peak.x).then_some(Bowl {
                    left,
                    bottom,
                    tip: t,
                });
            }
            if q.y < peak.y {
                tip = Some(i);
            }
        } else if q.y > p[bottom].y {
            bottom = i;
        } else if p[bottom].y - q.y >= threshold {
            // A leading upward hook can also start with a local maximum.
            if p[bottom].y - first_y >= threshold {
                tip = Some(i);
            } else {
                bottom = i;
            }
        }
        first_y = first_y.min(q.y);
        if q.y > top + 0.5 * height {
            break;
        }
    }
    None
}

// Closed segments, including touching endpoints and retracing. Use the
// original polyline rather than the recogniser's resampled time steps.
fn contact(a: Point, b: Point, c: Point, d: Point) -> bool {
    fn side(a: Point, b: Point, q: Point) -> f64 {
        let (x, y) = (f64::from(a.x), f64::from(a.y));
        (f64::from(b.x) - x) * (f64::from(q.y) - y) - (f64::from(b.y) - y) * (f64::from(q.x) - x)
    }
    let overlap = |a: f32, b: f32, c: f32, d: f32| a.min(b) <= c.max(d) && c.min(d) <= a.max(b);
    overlap(a.x, b.x, c.x, d.x)
        && overlap(a.y, b.y, c.y, d.y)
        && side(a, b, c) * side(a, b, d) <= 0.
        && side(c, d, a) * side(c, d, b) <= 0.
}

fn touches(p: &[Point], b: &Bowl, cut: usize) -> bool {
    let incoming = &p[cut..=b.left];
    let returning = &p[b.bottom..=b.tip];
    if incoming.len() == 1 {
        return returning
            .windows(2)
            .any(|s| contact(p[cut], p[cut], s[0], s[1]));
    }
    incoming.windows(2).any(|a| {
        returning
            .windows(2)
            .any(|s| contact(a[0], a[1], s[0], s[1]))
    })
}

// Distance from the top of the returning upstroke to the incoming arc,
// divided by bowl depth. A small gap is evidence, not a closure verdict.
fn gap(p: &[Point], b: &Bowl, cut: usize) -> f64 {
    let tip = p[b.tip];
    let x = f64::from(tip.x);
    let y = f64::from(tip.y);
    let mut distance = (x - f64::from(p[cut].x)).hypot(y - f64::from(p[cut].y));
    for pair in p[cut..=b.left].windows(2) {
        let ax = f64::from(pair[0].x);
        let ay = f64::from(pair[0].y);
        let dx = f64::from(pair[1].x) - ax;
        let dy = f64::from(pair[1].y) - ay;
        let len2 = dx * dx + dy * dy;
        if len2 > 0.0 {
            let t = (((x - ax) * dx + (y - ay) * dy) / len2).clamp(0.0, 1.0);
            distance = distance.min((x - ax - t * dx).hypot(y - ay - t * dy));
        }
    }
    distance / (f64::from(p[b.bottom].y) - y)
}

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

fn probe(model: &CtcRecognizer, lm: &LanguageModel, stroke: &Stroke) -> Result<Value> {
    let p = &stroke.points;
    // Bound the segment-pair scan on this isolated-letter diagnostic.
    if p.len() > 1024 {
        return Ok(json!({"status":"too-many-points"}));
    }
    let Some(b) = bowl(p) else {
        return Ok(json!({"status":"no-upper-turn"}));
    };
    let mut rows = vec![];
    // At most 33 cuts, including the unmodified stroke and the left edge.
    let steps = b.left.min(32);
    for step in 0..=steps {
        let cut = step * b.left / steps.max(1);
        let mut row = scores(model, lm, p[cut..].to_vec())?;
        row["cut"] = json!(cut);
        row["tipGap"] = json!(gap(p, &b, cut));
        row["contact"] = json!(touches(p, &b, cut));
        rows.push(row);
    }
    let mut squeezed = vec![];
    if b.left > 0 {
        for step in 1..=10 {
            let moved = squeeze(p, &b, step as f32 / 10.0);
            let d = gap(&moved, &b, 0);
            let touching = touches(&moved, &b, 0);
            let mut row = scores(model, lm, moved)?;
            row["squeezePercent"] = json!(10 * step);
            row["tipGap"] = json!(d);
            row["contact"] = json!(touching);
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
    fn opening_the_bowl_keeps_the_descender() {
        for scale in [1.0, 3.0] {
            let p = [
                (2., 0.),
                (0., 0.),
                (0., 0.),
                (0., 1.),
                (1., 2.),
                (2., 0.),
                (2., 5.),
                (1., 6.),
                (0., 5.),
                (3., 3.),
            ]
            .map(|(x, y)| Point::new(scale * x + 17., scale * y + 4.));
            let b = bowl(&p).unwrap();
            assert_eq!(
                b,
                Bowl {
                    left: 1,
                    bottom: 4,
                    tip: 5
                }
            );
            assert_eq!(gap(&p, &b, 0), 0.);
            assert!(touches(&p, &b, 0));
            assert_eq!(gap(&p, &b, 1), 1.);
            assert_eq!(gap(&p[1..], &bowl(&p[1..]).unwrap(), 0), 1.);
        }
    }

    #[test]
    fn contact_before_the_return_tip_differs_from_a_small_gap() {
        let p = [
            (3., 1.),
            (0., 1.),
            (0., 2.),
            (1., 3.),
            (2., 2.),
            (2., 0.),
            (2., 7.),
        ]
        .map(|(x, y)| Point::new(x, y));
        let b = bowl(&p).unwrap();
        assert!(gap(&p, &b, 0) > 0.);
        assert!(touches(&p, &b, 0));
        assert!(!touches(&p, &b, 1));
        assert!(!touches(&squeeze(&p, &b, 0.5), &b, 0));
        assert!(contact(p[0], p[1], p[1], p[0]));
        assert!(!contact(p[0], p[0], p[1], p[1]));
    }

    #[test]
    fn squeezing_preserves_channels_and_all_points_after_the_arc() {
        let mut p = [(2., 0.), (0., 0.), (0., 1.), (1., 2.), (2., 0.), (2., 6.)]
            .map(|(x, y)| Point::new(x, y));
        p[0].t = Some(5.);
        p[0].pressure = Some(0.7);
        let b = bowl(&p).unwrap();
        let compressed = squeeze(&p, &b, 0.5);
        assert_eq!(gap(&compressed, &b, 0), 0.5);
        assert_eq!(&compressed[b.left..], &p[b.left..]);
        assert_eq!(compressed[0], Point { x: 1., ..p[0] });
        assert_eq!(p[0].x, 2.);
    }

    #[test]
    fn a_lower_loop_alone_is_not_an_upper_turn() {
        assert_eq!(bowl(&[]), None);
        assert_eq!(bowl(&[Point::new(1., 1.); 5]), None);
        let p = [(1., 0.), (2., 4.), (1., 6.), (0., 5.), (3., 3.)].map(|(x, y)| Point::new(x, y));
        assert_eq!(bowl(&p), None);
    }
}
