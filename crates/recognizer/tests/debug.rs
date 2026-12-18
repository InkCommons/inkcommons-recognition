//! Debug runs (ADR 0029): the same result as plain recognition, plus
//! diagnostics that refer to the original ink.
use inkcommons_recognizer::debug::{RecognitionDebug, Stage};
use inkcommons_recognizer::decode::{BeamOptions, LanguageModel, LanguageTerms, OutputType};
use inkcommons_recognizer::marks::MarkOrder;
use inkcommons_recognizer::preprocess::samples;
use inkcommons_recognizer::{CtcRecognizer, Error, Ink, Options, Point, Recognition, Stroke};
use serde_json::json;
use sha2::{Digest, Sha256};

const ALPHABET: &str = "é\n<blank>\na\n";
const LM: &str = "inkcommons-char-lm-v1\t-10\n-1\ta\n-1.5\té\n-0.5\taé\n";

// Seeded random BiLSTM, as in tests/marks_ctc.rs.
fn model() -> CtcRecognizer {
    let mut header = json!({"__metadata__": {
        "architecture":"bilstm-ctc-v1", "layers":"1", "hidden":"2", "classes":"3", "inputs":"3",
        "features_version":"1", "step":"0.2", "baseline":"0", "slant":"0",
        "alphabet_sha256":format!("{:x}", Sha256::digest(ALPHABET)),
        "id":"test/random", "version":"1", "languages":"fr,en", "training_commit":"untrained"
    }});
    let mut seed = 11u32;
    let mut data = Vec::new();
    let mut tensor = |name: &str, shape: &[usize]| {
        let start = data.len();
        for _ in 0..shape.iter().product::<usize>() {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            data.extend(((seed >> 24) as f32 / 64.0 - 2.0).to_le_bytes());
        }
        header[name] = json!({"dtype":"F32","shape":shape,"data_offsets":[start, data.len()]});
    };
    for dir in ["forward", "backward"] {
        tensor(&format!("0.{dir}.Wi"), &[8, 3]);
        tensor(&format!("0.{dir}.Wh"), &[8, 2]);
        tensor(&format!("0.{dir}.bias"), &[8]);
    }
    tensor("head.weight", &[3, 4]);
    tensor("head.bias", &[3]);
    let mut bytes = serde_json::to_vec(&header).unwrap();
    bytes.resize(bytes.len().next_multiple_of(8), b' ');
    let weights = [(bytes.len() as u64).to_le_bytes().to_vec(), bytes, data].concat();
    CtcRecognizer::from_bytes(&weights, ALPHABET.as_bytes()).unwrap()
}

fn stroke(points: &[(f32, f32)]) -> Stroke {
    Stroke {
        points: points.iter().map(|&(x, y)| Point::new(x, y)).collect(),
    }
}

/// A zigzag body whose tops lean right by `shear` per unit of height.
fn body(x0: f32, x1: f32, shear: f32) -> Stroke {
    let mut points = Vec::new();
    let (mut x, mut up) = (x0, false);
    while x <= x1 {
        let y = if up { 0.0 } else { 1.0 };
        points.push((x + shear * (1.0 - y), y));
        up = !up;
        x += 0.25;
    }
    stroke(&points)
}

fn accent(x: f32) -> Stroke {
    stroke(&[(x + 0.1, -0.5), (x, -0.3), (x - 0.1, -0.2)])
}

/// « été » in school order: two bodies, then both accents.
fn school() -> Ink {
    Ink {
        strokes: vec![
            body(0.0, 1.0, 0.0),
            body(1.3, 2.5, 0.0),
            accent(0.2),
            accent(2.3),
        ],
    }
}

fn options(mode: MarkOrder, output_type: OutputType) -> Options {
    Options {
        languages: vec!["fr".into()],
        max_candidates: 4,
        mark_order: mode,
        output_type,
    }
}

fn run(
    model: &CtcRecognizer,
    ink: &Ink,
    options: &Options,
    beam: BeamOptions<'_>,
) -> (Recognition, RecognitionDebug) {
    let (result, debug) = model.recognize_debug(ink, options, beam).unwrap();
    let plain = model.recognize_with_beam(ink, options, beam).unwrap();
    assert_eq!(result, plain, "debug must not change the result");
    (result, debug)
}

fn beams(lm: &LanguageModel) -> [BeamOptions<'_>; 3] {
    [
        BeamOptions::default(),
        BeamOptions {
            width: 1,
            ..Default::default()
        },
        BeamOptions {
            width: 4,
            lm: Some(lm),
            lm_order: 4,
            lm_weight: 0.35,
            word_bonus: 1.5,
            char_bonus: 1.0,
            ..Default::default()
        },
    ]
}

#[test]
fn results_match_plain_recognition_and_scores_add_up() {
    let model = model();
    let lm = LanguageModel::from_bytes(LM.as_bytes()).unwrap();
    let inks = [
        school(),
        Ink {
            strokes: vec![body(0.0, 3.0, 0.2), accent(1.0)],
        },
    ];
    for ink in &inks {
        for mode in [MarkOrder::Off, MarkOrder::Strokes, MarkOrder::Split] {
            for output_type in OutputType::ALL {
                for beam in beams(&lm) {
                    let options = options(mode, output_type);
                    let (result, debug) = run(&model, ink, &options, beam);
                    assert_eq!(debug.candidates.len(), result.candidates.len());
                    let greedy = debug.request.decoder == "greedy";
                    assert_eq!(greedy, beam.width == 1);
                    if result.candidates.is_empty() {
                        assert!(debug.alignment.is_none());
                        continue;
                    }
                    // Result v1 scores are the softmax of the beam totals.
                    let max = debug.candidates[0].total;
                    let norm: f64 = debug.candidates.iter().map(|c| (c.total - max).exp()).sum();
                    for (info, candidate) in debug.candidates.iter().zip(&result.candidates) {
                        assert_eq!(info.text, candidate.text);
                        assert_eq!(info.score, candidate.score);
                        let total = info.optical + info.language.total();
                        assert!((info.total - total).abs() < 1e-9);
                        if !greedy {
                            let expected = (info.total - max).exp() / norm;
                            assert!((expected - candidate.score).abs() < 1e-9, "{expected}");
                        }
                        let words = output_type.uses_words() && beam.lm.is_some();
                        let language = BeamOptions {
                            output_type,
                            ..beam
                        }
                        .language_score(&info.text)
                        .unwrap();
                        assert!((language - info.language.total()).abs() < 1e-9);
                        assert_eq!(info.language.lm != 0.0, words);
                    }
                }
            }
        }
    }
}

#[test]
fn score_parts_split_numeric_scalars() {
    let lm = LanguageModel::from_bytes(LM.as_bytes()).unwrap();
    let beam = BeamOptions {
        lm: Some(&lm),
        lm_order: 4,
        lm_weight: 0.5,
        word_bonus: 1.5,
        char_bonus: 0.25,
        ..Default::default()
    };
    // « a1 » keeps the in-word digit with the LM; « 12 » is class-scored.
    let parts = beam.score_parts("a1 12");
    assert_eq!((parts.words, parts.chars, parts.numeric_chars), (2, 5, 2));
    assert!((parts.numeric - 0.5 * 2.0 * beam.numeric_log_prob).abs() < 1e-12);
    assert!((parts.word_bonus - 3.0).abs() < 1e-12);
    assert!((parts.char_bonus - 1.25).abs() < 1e-12);
    assert_eq!(parts.lexicon, 0.0);
    let terms = LanguageTerms::of("a1 12", Some(&lm), 4);
    assert!((0.5 * terms.lm - parts.lm - parts.numeric).abs() < 1e-12);
    assert!((beam.language_score("a1 12").unwrap() - parts.total()).abs() < 1e-12);
    // Types without words drop the LM.
    let number = BeamOptions {
        output_type: OutputType::Number,
        ..beam
    };
    assert_eq!(
        number.score_parts("12").lm + number.score_parts("12").numeric,
        0.0
    );
}

#[test]
fn marks_report_moved_strokes_and_order() {
    let model = model();
    let ink = school();
    let beam = BeamOptions::default();
    let (_, off) = run(
        &model,
        &ink,
        &options(MarkOrder::Off, OutputType::Auto),
        beam,
    );
    assert!(!off.marks.reordered);
    assert!(off.marks.moved.is_empty());
    assert_eq!(
        off.marks.order.iter().map(|p| p.stroke).collect::<Vec<_>>(),
        [0, 1, 2, 3]
    );
    let (_, strokes) = run(
        &model,
        &ink,
        &options(MarkOrder::Strokes, OutputType::Auto),
        beam,
    );
    assert!(strokes.marks.reordered);
    // The last accent follows the pen's rightmost point: it stays in place.
    assert_eq!(strokes.marks.moved, [2]);
    assert_eq!(strokes.marks.hosts, [None, None, Some(0), None]);
    let order: Vec<_> = strokes.marks.order.iter().map(|p| p.stroke).collect();
    assert_eq!(order, [0, 2, 1, 3]);
}

#[test]
fn frames_and_points_refer_to_the_original_ink() {
    let model = model();
    let ink = school();
    for mode in [MarkOrder::Off, MarkOrder::Strokes, MarkOrder::Split] {
        let (_, debug) = run(
            &model,
            &ink,
            &options(mode, OutputType::Auto),
            Default::default(),
        );
        let frames = &debug.frames;
        let points = &debug.preprocess;
        assert_eq!(frames.count, points.x.len());
        assert_eq!(frames.count, points.y.len());
        assert_eq!(frames.count, points.source.len());
        assert_eq!(frames.blank.len(), frames.count);
        assert_eq!(frames.top_k, 2);
        assert_eq!(frames.classes.len(), frames.count * frames.top_k);
        for (t, top) in frames.probs.chunks_exact(frames.top_k).enumerate() {
            assert!(top.windows(2).all(|w| w[0] >= w[1]));
            let sum: f32 = top.iter().sum::<f32>() + frames.blank[t];
            assert!((sum - 1.0).abs() < 1e-3, "{sum}");
        }
        assert!(frames
            .classes
            .iter()
            .all(|&c| c as usize != debug.model.blank));
        // Every original point is behind at least one frame.
        let mut seen: Vec<Vec<bool>> = ink
            .strokes
            .iter()
            .map(|s| vec![false; s.points.len()])
            .collect();
        for (t, &[stroke, start, end]) in frames.samples.iter().enumerate() {
            assert!(start < end && end as usize <= ink.strokes[stroke as usize].points.len());
            assert_eq!(points.source[t], [stroke, start]);
            for p in start..end {
                seen[stroke as usize][p as usize] = true;
            }
        }
        assert!(seen.iter().flatten().all(|&s| s));
        // Stroke starts are exact input points: the transform maps them.
        let transform = points.transform.unwrap();
        // One start per piece: a split host starts twice.
        assert_eq!(points.starts.len(), debug.marks.order.len());
        for &i in &points.starts {
            let [stroke, point] = points.source[i as usize];
            let p = ink.strokes[stroke as usize].points[point as usize];
            let [x, y] = transform.apply(f64::from(p.x), f64::from(p.y));
            assert!((x as f32 - points.x[i as usize]).abs() < 2e-4);
            assert!((y as f32 - points.y[i as usize]).abs() < 2e-4);
            let [u, v] = transform.invert(x, y);
            assert!((u - f64::from(p.x)).abs() < 1e-9 && (v - f64::from(p.y)).abs() < 1e-9);
        }
    }
}

#[test]
fn alignment_follows_the_best_path() {
    let model = model();
    let ink = school();
    let options = options(MarkOrder::Strokes, OutputType::Auto);
    let (result, debug) = run(&model, &ink, &options, Default::default());
    let best = result.best().unwrap();
    let alignment = debug.alignment.unwrap();
    assert_eq!(alignment.text, best.text);
    assert_eq!(alignment.chars.len(), best.text.chars().count());
    let mut previous = 0;
    for (c, (aligned, span)) in best
        .text
        .chars()
        .zip(alignment.chars.iter().zip(&best.spans))
    {
        assert_eq!(aligned.char, c);
        assert!(aligned.frames.start >= previous && aligned.frames.end > aligned.frames.start);
        previous = aligned.frames.end;
        // Emission ink is the v1 span of the beam's own path.
        assert_eq!(aligned.ink, span.ink);
    }
    // Dense extents match the dense result of the same reading.
    let dense = model.recognize_dense(&ink, &options).unwrap();
    if dense.best().unwrap().text == best.text {
        for (aligned, span) in alignment.chars.iter().zip(&dense.best().unwrap().spans) {
            assert_eq!(aligned.extent, span.ink);
        }
    }
}

#[test]
fn estimates_follow_the_line_geometry() {
    let model = model();
    let estimate = |shear: f32| {
        let ink = Ink {
            strokes: vec![body(0.0, 3.0, shear)],
        };
        let options = options(MarkOrder::Off, OutputType::Auto);
        let (_, debug) = run(&model, &ink, &options, Default::default());
        assert_eq!(
            debug.preprocess.x.len(),
            samples(&ink, model.feature_config()).unwrap().points.len()
        );
        debug.preprocess.estimate.unwrap()
    };
    let upright = estimate(0.0);
    assert!(upright.slant_degrees.abs() < 2.0, "{upright:?}");
    // Bottoms at y = 1 and tops at y = 0 after normalising to unit height.
    assert!((upright.baseline[0] - 1.0).abs() < 0.05 && upright.baseline[1].abs() < 0.01);
    assert!((upright.x_height - 1.0).abs() < 0.1, "{upright:?}");
    let leaning = estimate(0.3);
    assert!((10.0..25.0).contains(&leaning.slant_degrees), "{leaning:?}");
}

#[test]
fn stages_run_in_order_and_errors_come_first() {
    let model = model();
    let ink = school();
    let options = options(MarkOrder::Strokes, OutputType::Auto);
    let mut run = model
        .debug_run(ink.clone(), &options, Default::default())
        .unwrap();
    let mut stages = Vec::new();
    while let Some(stage) = run.step().unwrap() {
        stages.push(stage);
    }
    assert_eq!(stages, Stage::ALL);
    assert_eq!(run.step().unwrap(), None);
    let (result, _) = run.finish().unwrap();
    assert_eq!(
        result,
        model
            .recognize_with_beam(&ink, &options, Default::default())
            .unwrap()
    );

    let empty = model.debug_run(Ink::default(), &options, Default::default());
    assert_eq!(empty.err(), Some(Error::EmptyInk));
    let german = Options {
        languages: vec!["de".into()],
        ..options.clone()
    };
    assert_eq!(
        model
            .debug_run(ink.clone(), &german, Default::default())
            .err(),
        Some(Error::UnsupportedLanguage)
    );
    let bad = BeamOptions {
        width: 0,
        ..Default::default()
    };
    assert!(model.debug_run(ink, &options, bad).is_err());
}

#[cfg(feature = "serde")]
#[test]
fn debug_serialises_compactly_in_camel_case() {
    let model = model();
    let (_, debug) = run(
        &model,
        &school(),
        &options(MarkOrder::Strokes, OutputType::Number),
        Default::default(),
    );
    let value = serde_json::to_value(&debug).unwrap();
    assert_eq!(value["version"], 1);
    assert_eq!(value["model"]["alphabet"], json!(["é", null, "a"]));
    assert_eq!(value["request"]["outputType"], "number");
    assert_eq!(value["request"]["markOrder"], "strokes");
    assert_eq!(value["request"]["allowed"], json!([1]));
    assert_eq!(
        value["marks"]["order"][1],
        json!({"stroke": 2, "start": 0, "end": 3})
    );
    assert!(value["preprocess"]["transform"]["scale"].is_number());
    assert!(value["preprocess"]["estimate"]["xHeight"].is_number());
    assert!(value["frames"]["topK"].is_number());
    assert!(value["candidates"].as_array().unwrap().is_empty());
}
