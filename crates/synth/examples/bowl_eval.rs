//! Paired evaluation on deterministic InkCommons Cursive samples. Writes no ink.
#[path = "bowl_eval/joined.rs"]
mod joined;
use inkcommons_cursive::{export_inkml, layout_french_hand, FrenchHand, FrenchStyle};
use inkcommons_eval::bowl_comparison::{french_modes, BowlComparison};
use inkcommons_recognizer::{
    bowl::detect, decode::LanguageModel, metrics::edit_distance, CtcRecognizer, Ink, Point,
    Recognition, Stroke,
};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::fs;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn sample(hand: FrenchHand, text: &str, seed: u64) -> Result<Ink> {
    let points = layout_french_hand(text, seed, &hand.pen(), &FrenchStyle::default(), hand)
        .map_err(|e| format!("layout {text}: {e:?}"))?;
    let xml = export_inkml(text, &points, hand.name(), seed, "fr")
        .map_err(|e| format!("export {text}: {e:?}"))?;
    Ok(inkcommons_inkml::read(&xml)?.ink)
}

// Keep the original label only for a small opening. Do not select by recognition score.
fn open_g(ink: &Ink) -> Option<Ink> {
    let [stroke] = ink.strokes.as_slice() else {
        return None;
    };
    let p = &stroke.points;
    let b = detect(p)?;
    let cut = (1..=b.left).find(|&cut| {
        b.measure(p, cut)
            .is_some_and(|e| !e.contact && (0.15..=0.30).contains(&e.gap))
    })?;
    let mut opened = ink.clone();
    opened.strokes[0].points.drain(..cut);
    Some(opened)
}

fn best(result: &Recognition) -> &str {
    result.best().map_or("", |c| c.text.as_str())
}

// Independent of the cursive generator. Vary the upper arc separately from
// the width, slant and length of the descender. A digit stops before the return.
fn curve(label: &str, start: f32, width: f32, slant: f32, depth: f32) -> Ink {
    let point = |x: f32, y: f32| Point::new(40. * (x * width + slant * y), 40. * y);
    let arc = |t: f32| {
        let a = std::f32::consts::PI * t;
        (0.5 * (1. + a.cos()), 0.5 * (1. - a.sin()))
    };
    let mut points = Vec::new();
    let end = 2.18;
    for i in 0..=32 {
        let (x, y) = arc(start + (end - start) * i as f32 / 32.);
        points.push(point(x, y));
    }
    let (x, y) = arc(end);
    for i in 1..=16 {
        let t = i as f32 / 16.;
        points.push(point(x - 0.12 * t.powi(4), y + (1. + depth - y) * t));
    }
    if label != "9" {
        for i in 1..=24 {
            let t = i as f32 / 24.;
            let u = 1. - t;
            points.push(point(
                x - 0.12 - 1.6 * t * u + 0.52 * t * t,
                1. + depth * (1. - t * t) - 0.25 * t,
            ));
        }
    }
    Ink {
        strokes: vec![Stroke { points }],
    }
}

// Same lower path for either letter. The prefix rounds over the top of
// the g or starts at the left of the y. Vary how far the stem sweeps right.
fn arch(label: &str, reach: f32, width: f32, slant: f32, depth: f32, sweep: f32, exit: f32) -> Ink {
    let point = |x: f32, y: f32| Point::new(40. * (x * width + slant * y), 40. * y);
    let mut points = Vec::new();
    for i in 0..=10 {
        let t = i as f32 / 10.;
        points.push(point(reach * (1. - t).powi(2), 0.38 * t * t));
    }
    for i in 1..=24 {
        let t = i as f32 / 24.;
        points.push(point(
            t * t * (3. - 2. * t),
            0.38 * (1. - t).powi(3) + 3.42 * t * (1. - t),
        ));
    }
    let bottom = 1. + depth;
    for i in 1..=18 {
        let t = i as f32 / 18.;
        points.push(point(1. + sweep * t * t - 0.18 * t.powi(6), bottom * t));
    }
    if label != "9" {
        for i in 1..=20 {
            let t = i as f32 / 20.;
            points.push(point(
                0.82 + sweep - 2.8 * t * (1. - t) + exit * t * t,
                bottom - (depth + 0.12) * t * t,
            ));
        }
    }
    Ink {
        strokes: vec![Stroke { points }],
    }
}

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args_os().collect();
    let mode =
        match args.as_slice() {
            [_, _, _, _] => "auto",
            [_, _, _, _, flag] if flag == "--joined" => "auto",
            [_, _, _, _, flag] if flag == "--optical" => "optical",
            [_, _, _, _, flag] if flag == "--bonuses" => "bonuses",
            [_, _, _, _, flag] if flag == "--text" => "text",
            _ => return Err(
                "usage: bowl_eval WEIGHTS ALPHABET FR-4.LM [--optical|--bonuses|--text|--joined]"
                    .into(),
            ),
        };
    let weights = fs::read(&args[1])?;
    let alphabet = fs::read(&args[2])?;
    let lm_bytes = fs::read(&args[3])?;
    let model = CtcRecognizer::from_bytes(&weights, &alphabet)?;
    let lm = LanguageModel::from_bytes(&lm_bytes)?;
    let (_, options, beam) = french_modes(&lm)
        .into_iter()
        .find(|(name, _, _)| *name == mode)
        .ok_or("unknown mode")?;
    let sha = |b: &[u8]| format!("{:x}", Sha256::digest(b));
    if args.get(4).is_some_and(|flag| flag == "--joined") {
        let sweep = joined::run(&model, &options, beam)?;
        println!(
            "{}",
            json!({"weights":sha(&weights),"alphabet":sha(&alphabet),"lm":sha(&lm_bytes),"mode":mode,"joined":sweep})
        );
        return Ok(());
    }
    let mut rows = vec![];
    let mut comparison = BowlComparison::default();
    let mut record = |hand: &str, seed: u64, variant: &str, text: &str, ink: &Ink| -> Result<()> {
        let plain = model.recognize_with_beam(ink, &options, beam)?;
        let adjusted = model.recognize_with_bowls(ink, &options, beam)?;
        adjusted.validate_for(ink)?;
        comparison.record(text, best(&plain), best(&adjusted));
        let errors = |s: &str| {
            edit_distance(
                &text.chars().collect::<Vec<_>>(),
                &s.chars().collect::<Vec<_>>(),
            )
        };
        rows.push(json!({"hand":hand,"seed":seed,"variant":variant,"text":text,
                        "base":best(&plain),"adjusted":best(&adjusted),"before":errors(best(&plain)),"after":errors(best(&adjusted))}));
        Ok(())
    };
    for hand in FrenchHand::ALL {
        for seed in 0..6 {
            for text in [
                "g",
                "y",
                "9",
                "g g g",
                "y y y",
                "9 9 9",
                "y y y g g g",
                "g y 9",
                "1999",
                "9 kg",
                "gym",
                "voyage",
                "gagner",
                "pays",
            ] {
                let base = sample(hand, text, seed)?;
                let mut cases = vec![("original", base.clone())];
                if text == "g" {
                    if let Some(opened) = open_g(&base) {
                        cases.push(("open", opened));
                    }
                }
                let mut skew = base;
                for p in skew.strokes.iter_mut().flat_map(|s| &mut s.points) {
                    p.x = 0.75 * p.x + 0.20 * p.y;
                }
                cases.push(("skew", skew));
                for (variant, ink) in cases {
                    record(hand.name(), seed, variant, text, &ink)?;
                }
            }
        }
    }
    let mut index = 0;
    for (label, start) in [
        ("g", 0.02),
        ("g", 0.18),
        ("g", 0.30),
        ("y", 0.83),
        ("y", 0.98),
        ("9", 0.08),
        ("9", 0.26),
    ] {
        for width in [0.7, 1., 1.3] {
            for slant in [-0.3, -0.15, 0., 0.15, 0.3] {
                for depth in [1.2, 1.6, 2., 2.4] {
                    record(
                        "parametric",
                        index,
                        "curve",
                        label,
                        &curve(label, start, width, slant, depth),
                    )?;
                    index += 1;
                }
            }
        }
    }
    index = 0;
    for (label, reach) in [
        ("g", 0.75),
        ("g", 0.9),
        ("g", 1.),
        ("y", 0.),
        ("y", 0.15),
        ("9", 1.),
    ] {
        for width in [0.65, 0.95, 1.25] {
            for slant in [-0.2, 0., 0.2] {
                for depth in [1.2, 1.8, 2.4] {
                    for sweep in [0., 0.5, 1.] {
                        for &exit in if label == "9" {
                            &[0.][..]
                        } else {
                            &[0.15, 0.7][..]
                        } {
                            let mut ink = arch(label, reach, width, slant, depth, sweep, exit);
                            record("parametric", index, "arch", label, &ink)?;
                            // Lift the pen earlier on the same return. Keep
                            // the digit control as is, since it has no return.
                            if label != "9" {
                                let points = ink.point_count();
                                for (cut, variant) in [(2, "exit90"), (4, "exit80"), (6, "exit70")]
                                {
                                    ink.strokes[0].points.truncate(points - cut);
                                    record("parametric", index, variant, label, &ink)?;
                                }
                            }
                            index += 1;
                        }
                    }
                }
            }
        }
    }
    println!(
        "{}",
        json!({"weights":sha(&weights),"alphabet":sha(&alphabet),"lm":sha(&lm_bytes),"mode":mode,"bowl_comparison":comparison,"rows":rows})
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paired_arch_changes_only_the_entry() {
        let g = arch("g", 1., 1., 0., 1.8, 0.5, 0.7);
        let y = arch("y", 0., 1., 0., 1.8, 0.5, 0.7);
        let digit = arch("9", 1., 1., 0., 1.8, 0.5, 0.);
        let g = &g.strokes[0].points;
        let y = &y.strokes[0].points;
        let digit = &digit.strokes[0].points;
        assert_eq!(&g[10..], &y[10..]);
        assert!(g.starts_with(digit));
        let evidence = |p: &[Point]| detect(p).unwrap().measure(p, 0).unwrap();
        assert!(evidence(g).contact);
        assert!(evidence(y).gap > 0.9);
        assert_eq!(evidence(g).lower_area, evidence(y).lower_area);
        assert_eq!(evidence(digit).recovery, 0.);
    }
}
