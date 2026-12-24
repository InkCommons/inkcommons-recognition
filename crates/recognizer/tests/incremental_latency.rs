//! Native measurement for eval/reports/m3.4-incremental.md.
use inkcommons_recognizer::preprocess::preprocess;
use inkcommons_recognizer::{CtcRecognizer, IncrementalRecognizer, Ink, Options, Recognizer};
use sha2::{Digest, Sha256};
use std::time::{Duration, Instant};
use std::{env, fs, path::PathBuf};

fn report(label: &str, times: &mut [Duration]) {
    times.sort_unstable();
    let ms = |p: usize| times[(times.len() * p).div_ceil(100) - 1].as_secs_f64() * 1000.;
    println!(
        "{label} n={} p50={:.3} ms p95={:.3} ms",
        times.len(),
        ms(50),
        ms(95)
    );
}

fn measure(model: &CtcRecognizer, ink: &Ink, language: &str) {
    let options = Options {
        languages: vec![language.to_owned()],
        ..Default::default()
    };
    let frames = preprocess(ink, model.feature_config()).unwrap().rows.len();
    let batch = model.recognize(ink, &options).unwrap();
    println!(
        "{language} strokes={} points={} frames={frames}",
        ink.strokes.len(),
        ink.point_count()
    );
    let mut updates = Vec::new();
    let mut last = Vec::new();
    let mut finals = Vec::new();
    for trial in 0..23 {
        let mut session = IncrementalRecognizer::new(model, &options);
        for stroke in &ink.strokes {
            let start = Instant::now();
            session.add_stroke(stroke.clone());
            let preview = session.partial().unwrap();
            let elapsed = start.elapsed();
            assert!(preview.partial);
            preview.validate_for(session.ink()).unwrap();
            if trial >= 3 {
                updates.push(elapsed);
            }
        }
        let start = Instant::now();
        let result = session.finish().unwrap();
        let elapsed = start.elapsed();
        assert_eq!(result, batch);
        if trial >= 3 {
            last.push(*updates.last().unwrap());
            finals.push(elapsed);
        }
    }
    report("all additions", &mut updates);
    report("last addition", &mut last);
    report("finish", &mut finals);
}

#[test]
#[ignore = "requires a local checkpoint and a release build"]
fn incremental_latency() {
    let dir = PathBuf::from(env::var_os("INKCOMMONS_TRAINED_DIR").unwrap());
    let weights = fs::read(dir.join("model.safetensors")).unwrap();
    println!("weights sha256={}", hex::encode(Sha256::digest(&weights)));
    let alphabet = fs::read(dir.join("model.alphabet.txt")).unwrap();
    let model = CtcRecognizer::from_bytes(&weights, &alphabet).unwrap();
    for source in [
        include_str!("../../../eval/fixtures/connected-ete.inkml"),
        include_str!("../../../eval/fixtures/ecole-bonjour.inkml"),
        include_str!("../../../eval/fixtures/everyday-hello-world.inkml"),
    ] {
        let doc = inkcommons_inkml::read(source).unwrap();
        let language = doc.annotation("language").unwrap();
        println!("{}", doc.annotation("truth").unwrap());
        measure(&model, &doc.ink, language);
        if language == "en" {
            // Eight-word stress case. Feature v1 only uses X and Y.
            let mut long = Ink::default();
            let (left, top, right, bottom) = doc.ink.bounds().unwrap();
            for i in 0..4 {
                for mut stroke in doc.ink.strokes.clone() {
                    for p in &mut stroke.points {
                        p.x += i as f32 * (right - left + (bottom - top) / 2.);
                    }
                    long.strokes.push(stroke);
                }
            }
            measure(&model, &long, language);
        }
    }
}
