use inkcommons_recognizer::decode::BeamOptions;
use inkcommons_recognizer::{
    CtcRecognizer, Error, IncrementalRecognizer, Ink, Options, Point, Recognizer, Stroke,
    WriterAdapter,
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

const ALPHABET: &[u8] = "é\n<blank>\na\n".as_bytes();

// One unit per direction. A strong head bias gives one predictable span.
fn weights(change: impl FnOnce(&mut Value)) -> Vec<u8> {
    let mut header = json!({"__metadata__": {
        "architecture":"bilstm-ctc-v1", "layers":"1", "hidden":"1", "classes":"3", "inputs":"3",
        "features_version":"1", "step":"0.5", "baseline":"0", "slant":"0",
        "alphabet_sha256":format!("{:x}", Sha256::digest(ALPHABET)),
        "id":"unit", "version":"2", "languages":"fr,en", "training_commit":"untrained"
    }});
    let mut data = Vec::new();
    let mut tensor = |name: &str, shape: &[usize], values: &[f32]| {
        let start = data.len();
        data.extend(values.iter().flat_map(|x| x.to_le_bytes()));
        header[name] = json!({"dtype":"F32","shape":shape,"data_offsets":[start, data.len()]});
    };
    for dir in ["forward", "backward"] {
        tensor(&format!("0.{dir}.Wi"), &[4, 3], &[0.2; 12]);
        tensor(&format!("0.{dir}.Wh"), &[4, 1], &[0.1; 4]);
        tensor(&format!("0.{dir}.bias"), &[4], &[0.; 4]);
    }
    tensor("head.weight", &[3, 2], &[1., 0., 0., 0., 0., 1.]);
    tensor("head.bias", &[3], &[1000., 0., 0.]);
    change(&mut header);
    let mut bytes = serde_json::to_vec(&header).unwrap();
    bytes.resize(bytes.len().next_multiple_of(8), b' ');
    [(bytes.len() as u64).to_le_bytes().to_vec(), bytes, data].concat()
}

#[test]
fn recognizes_with_model_settings_and_preserves_ink() {
    let model = CtcRecognizer::from_bytes(&weights(|_| {}), ALPHABET).unwrap();
    let mut options = Options::default();
    assert_eq!(model.languages(), ["fr", "en"]);
    assert_eq!(
        model.recognize(&Ink::default(), &options),
        Err(Error::EmptyInk)
    );
    let ink = Ink {
        strokes: vec![
            Stroke::default(),
            Stroke {
                points: vec![Point::new(1., 1.), Point::new(1., 2.)],
            },
        ],
    };
    let saved = ink.clone();
    options.languages = vec!["es".into()];
    assert_eq!(
        model.recognize(&ink, &options),
        Err(Error::UnsupportedLanguage)
    );
    options.languages.extend(["en".into(), "fr".into()]);
    options.max_candidates = 1;
    let result = model.recognize(&ink, &options).unwrap();
    assert_eq!(model.recognize_greedy(&ink, &options).unwrap(), result);
    assert_eq!(ink, saved);
    result.validate_for(&ink).unwrap();
    assert_eq!(result.language, "en");
    assert_eq!(result.model.id, "unit");
    assert_eq!(result.model.version, "2");
    assert_eq!(result.candidates.len(), 1);
    let best = result.best().unwrap();
    assert_eq!(best.text, "é");
    assert_eq!(best.spans[0].ink[0].stroke, 1);
    assert_eq!(best.spans[0].ink[0].end, 2);
    options.max_candidates = 0;
    assert!(model
        .recognize(&ink, &options)
        .unwrap()
        .candidates
        .is_empty());
}

#[test]
fn direction_alignment_and_state_reset() {
    let model = CtcRecognizer::from_bytes(&weights(|_| {}), ALPHABET).unwrap();
    let frames = [[0., 0., 1.]; 3];
    let logits = model.logits(&frames).unwrap();
    assert!(logits[0] < logits[6] && logits[2] > logits[8]);
    assert!((logits[0] - 1000. - logits[8]).abs() < 0.0001);
    assert!(model
        .log_probs(&frames[..1])
        .unwrap()
        .iter()
        .all(|v| v.is_finite() && *v <= 0.));
    assert_eq!(model.logits(&frames).unwrap(), logits);
    assert!(model.logits(&[[f32::NAN; 3]]).is_err());
    assert!(model.logits(&[]).unwrap().is_empty());
}

#[test]
fn rejects_bad_model_or_mismatched_alphabet() {
    let bad = |bytes: &[u8]| assert!(CtcRecognizer::from_bytes(bytes, ALPHABET).is_err());
    let mut bytes = weights(|_| {});
    assert!(CtcRecognizer::from_bytes(&bytes, "a\n<blank>\né\n".as_bytes()).is_err());
    bad(&bytes[..5]);
    bad(&bytes[..bytes.len() - 1]);
    let end = bytes.len();
    bytes[end - 4..].copy_from_slice(&f32::NAN.to_le_bytes());
    bad(&bytes);
    for (key, value) in [
        ("hidden", "0"),
        ("layers", "18446744073709551615"),
        ("classes", "4"),
        ("inputs", "2"),
        ("features_version", "2"),
        ("architecture", "unknown"),
        ("step", "0"),
        ("slant", "NaN"),
        ("languages", "bad_tag"),
        ("training_commit", " "),
    ] {
        bad(&weights(|h| h["__metadata__"][key] = json!(value)));
    }
    bad(&weights(|h| h["head.bias"]["dtype"] = json!("I32")));
    bad(&weights(|h| h["head.weight"]["shape"] = json!([2, 3])));
    bad(&weights(|h| {
        let wi = h.as_object_mut().unwrap().remove("0.forward.Wi").unwrap();
        h["unknown"] = wi;
    }));
    bad(&weights(|h| {
        h["head.bias"]["data_offsets"] = json!([0, 12])
    }));
}

#[test]
fn incremental_fixtures_replace_previews_and_finish_like_batch() {
    let model = CtcRecognizer::from_bytes(&weights(|_| {}), ALPHABET).unwrap();
    for source in [
        include_str!("../../../eval/fixtures/connected-ete.inkml"),
        include_str!("../../../eval/fixtures/ecole-bonjour.inkml"),
        include_str!("../../../eval/fixtures/everyday-hello-world.inkml"),
    ] {
        let doc = inkcommons_inkml::read(source).unwrap();
        let options = Options {
            languages: vec![doc.annotation("language").unwrap().into()],
            max_candidates: 3,
            ..Default::default()
        };
        let mut session = IncrementalRecognizer::new(&model, &options);
        let mut prefix = Ink::default();
        for stroke in &doc.ink.strokes {
            prefix.strokes.push(stroke.clone());
            session.add_stroke(stroke.clone());
            assert_eq!(session.ink(), &prefix);
            let preview = session.partial().unwrap();
            preview.validate_for(&prefix).unwrap();
            let mut expected = model.recognize_greedy(&prefix, &options).unwrap();
            expected.partial = true;
            assert_eq!(preview, expected);
            assert_eq!(session.partial().unwrap(), preview);
        }
        let result = session.finish().unwrap();
        assert!(!result.partial);
        assert_eq!(result.candidates.len(), 3);
        assert_eq!(result, model.recognize(&doc.ink, &options).unwrap());
        // The Wasm entry point must honour the same request limit as finish().
        let beam = BeamOptions {
            max_candidates: 1,
            ..Default::default()
        };
        assert_eq!(
            result,
            model.recognize_with_beam(&doc.ink, &options, beam).unwrap()
        );
    }
}

#[test]
fn edits_invalidate_frame_scores_and_source_ordinals() {
    let model = CtcRecognizer::from_bytes(&weights(|_| {}), ALPHABET).unwrap();
    let options = Options::default();
    let mut session = IncrementalRecognizer::new(&model, &options);
    assert_eq!(session.undo(), None);
    session.add_stroke(Stroke::default());
    assert_eq!(session.partial(), Err(Error::EmptyInk));
    let dot = Stroke {
        points: vec![Point::new(0., 0.)],
    };
    let stem = Stroke {
        points: vec![Point::new(1., 1.), Point::new(1., 2.)],
    };
    session.add_stroke(dot.clone());
    session.add_stroke(stem.clone());
    let original = session.partial().unwrap();
    assert_eq!(session.remove_stroke(usize::MAX), None);
    assert_eq!(session.partial().unwrap(), original);
    assert_eq!(session.remove_stroke(1), Some(dot.clone()));
    let edited = session.partial().unwrap();
    assert_ne!(edited, original);
    edited.validate_for(session.ink()).unwrap();
    let ranges = &edited.best().unwrap().spans[0].ink;
    assert_eq!(ranges.len(), 1);
    assert_eq!(ranges[0].stroke, 1);
    assert_eq!(ranges[0].end, 2);

    assert_eq!(session.undo(), Some(stem.clone()));
    assert_eq!(session.partial(), Err(Error::EmptyInk));
    session.add_stroke(dot);
    session.add_stroke(stem);
    assert_eq!(session.partial().unwrap(), original);
    // Finish immediately after an edit, before the next debounced preview.
    session.remove_stroke(0);
    let expected = model.recognize(session.ink(), &options).unwrap();
    assert_eq!(session.finish().unwrap(), expected);
}

#[test]
fn incremental_errors_and_candidate_limit_follow_batch() {
    let model = CtcRecognizer::from_bytes(&weights(|_| {}), ALPHABET).unwrap();
    let mut options = Options {
        max_candidates: 0,
        ..Default::default()
    };
    assert_eq!(
        IncrementalRecognizer::new(&model, &options).finish(),
        Err(Error::EmptyInk)
    );
    let mut session = IncrementalRecognizer::new(&model, &options);
    let dot = Stroke {
        points: vec![Point::new(1., 1.)],
    };
    session.add_stroke(dot.clone());
    assert!(session.partial().unwrap().candidates.is_empty());
    session.add_stroke(Stroke {
        points: vec![Point::new(f32::NAN, 1.)],
    });
    assert!(matches!(session.partial(), Err(Error::Backend(_))));
    session.undo();
    assert!(session.finish().unwrap().candidates.is_empty());

    options.languages = vec!["es".into()];
    let mut session = IncrementalRecognizer::new(&model, &options);
    session.add_stroke(dot);
    assert_eq!(session.partial(), Err(Error::UnsupportedLanguage));
    assert_eq!(session.finish(), Err(Error::UnsupportedLanguage));
}

#[test]
fn incremental_custom_search_keeps_the_original_request_settings() {
    let model = CtcRecognizer::from_bytes(&weights(|_| {}), ALPHABET).unwrap();
    let mut options = Options {
        languages: vec!["EN".into()],
        max_candidates: 2,
        ..Default::default()
    };
    let beam = BeamOptions {
        max_candidates: 0,
        width: 4,
        ..Default::default()
    };
    let mut session = IncrementalRecognizer::new(&model, &options);
    session.add_stroke(Stroke {
        points: vec![Point::new(0., 0.), Point::new(1., 1.)],
    });
    let expected = model
        .recognize_with_beam(session.ink(), &options, beam)
        .unwrap();
    options.languages.clear();
    assert_eq!(session.partial().unwrap().language, "EN");
    assert_eq!(session.finish_with_beam(beam).unwrap(), expected);
}

#[test]
fn page_finals_equal_full_line_batch_after_a_late_french_accent() {
    use inkcommons_recognizer::page::{PageOptions, PageRecognizer};
    let model = CtcRecognizer::from_bytes(&weights(|_| {}), ALPHABET).unwrap();
    let options = Options::default();
    let mut reader = PageRecognizer::new(&model, &options);
    let mut ink =
        inkcommons_inkml::read(include_str!("../../../eval/fixtures/connected-ete.inkml"))
            .unwrap()
            .ink;
    let accent = ink.strokes.pop().unwrap();
    ink.strokes.push(Stroke {
        points: vec![Point::new(0., 2.), Point::new(0.5, 3.), Point::new(1., 2.)],
    });
    let before = reader
        .update(1, &ink, &[0, 1, 2, 3], PageOptions::default())
        .unwrap();
    assert_eq!(before.layout.lines[0].strokes, [0, 1, 2]);
    ink.strokes.push(accent);
    let after = reader
        .update(2, &ink, &[0, 1, 2, 3, 4], PageOptions::default())
        .unwrap();
    assert_eq!(after.layout.lines[0].strokes, [0, 1, 2, 4]);
    assert_eq!(after.results.len(), 2);
    assert_eq!(before.results[1], after.results[1]);
    for (line, result) in after.layout.lines.iter().zip(after.results) {
        let local = Ink {
            strokes: line
                .strokes
                .iter()
                .map(|&i| ink.strokes[i as usize].clone())
                .collect(),
        };
        let mut batch = model.recognize(&local, &options).unwrap();
        for c in &mut batch.candidates {
            for span in &mut c.spans {
                for range in &mut span.ink {
                    range.stroke = line.strokes[range.stroke as usize];
                }
            }
        }
        assert_eq!(result, batch);
        result.validate_for(&ink).unwrap();
    }
}

#[test]
fn dense_recognition_respects_request_errors_and_candidate_limit() {
    let model = CtcRecognizer::from_bytes(&weights(|_| {}), ALPHABET).unwrap();
    let ink = Ink {
        strokes: vec![Stroke {
            points: vec![Point::new(0., 0.)],
        }],
    };
    assert_eq!(
        model.force_align(&Ink::default(), "a"),
        Err(Error::EmptyInk)
    );
    assert!(matches!(
        model.force_align(&ink, "x"),
        Err(Error::Backend(_))
    ));
    assert!(matches!(
        model.force_align(&ink, "aa"),
        Err(Error::Backend(_))
    ));
    let mut options = Options {
        max_candidates: 0,
        ..Default::default()
    };
    assert_eq!(
        model.recognize_dense(&ink, &options).unwrap(),
        model.recognize(&ink, &options).unwrap()
    );
    options.languages.clear();
    assert_eq!(
        model.recognize_dense(&ink, &options),
        Err(Error::UnsupportedLanguage)
    );
}

fn writer_fixture() -> (CtcRecognizer, Ink) {
    // Remove the span fixture's extreme bias so scores respond to training.
    let mut bytes = weights(|_| {});
    let bias = bytes.len() - 12;
    bytes[bias..].fill(0);
    let model = CtcRecognizer::from_bytes(&bytes, ALPHABET).unwrap();
    let ink = Ink {
        strokes: vec![Stroke {
            points: vec![Point::new(0., 0.), Point::new(0., 1.)],
        }],
    };
    (model, ink)
}

#[test]
fn writer_updates_are_isolated_reversible_and_reproducible() {
    let (base, ink) = writer_fixture();
    let original = ink.clone();
    let read = |r: &CtcRecognizer| r.recognize(&ink, &Options::default()).unwrap();
    let before = read(&base);
    let mut writer = WriterAdapter::new(&base, 7).unwrap();
    let empty = writer.export_bytes();
    let train = |w: &mut WriterAdapter, text| {
        w.add_confirmed(&ink, text).unwrap();
        w.update().unwrap()
    };
    let first = train(&mut writer, "aa");
    assert_eq!(first.frames, 3);
    let after_one = read(writer.reader());
    assert_ne!(after_one.candidates, before.candidates);
    assert_ne!(after_one.model, before.model);
    let second = train(&mut writer, "é");
    let saved = writer.export_bytes();
    assert!(writer.undo());
    assert_eq!(read(writer.reader()), after_one);
    assert!(!writer.undo());
    assert_eq!(train(&mut writer, "é"), second);
    assert_eq!(writer.export_bytes(), saved);
    assert_eq!(read(&base), before);
    assert_eq!(ink, original);

    let mut other = WriterAdapter::new(&base, 7).unwrap();
    other.add_confirmed(&ink, "é").unwrap();
    other.import_bytes(&saved).unwrap();
    assert!(other.update().is_err());
    assert!(!other.undo());
    assert_eq!(read(other.reader()), read(writer.reader()));
    assert_eq!(train(&mut other, "a").step, 1);
    writer.add_confirmed(&ink, "é").unwrap();
    writer.reset();
    assert!(writer.update().is_err());
    assert!(!writer.undo());
    assert_eq!(read(writer.reader()), before);
    assert_eq!(writer.export_bytes(), empty);
    assert_eq!(train(&mut writer, "aa"), first);
    assert_eq!(read(writer.reader()), after_one);
}

#[test]
fn writer_v1_layout_matches_the_model_pair() {
    let weights = weights(|_| {});
    let base = CtcRecognizer::from_bytes(&weights, ALPHABET).unwrap();
    let writer = WriterAdapter::new(&base, 7).unwrap();
    let mut expected = b"ICWA\x01\0\0\0".to_vec();
    expected.extend(Sha256::digest(weights));
    expected.extend(Sha256::digest(ALPHABET));
    for n in [1u32, 2, 3] {
        expected.extend(n.to_le_bytes());
    }
    for v in [1f32, 0., 0., 0., 0., 1., 1000., 0., 0.] {
        expected.extend(v.to_le_bytes());
    }
    expected.extend(Sha256::digest(&expected));
    assert_eq!(writer.export_bytes(), expected);
}

#[test]
fn writer_import_checks_model_integrity_and_parameters_atomically() {
    let (model, ink) = writer_fixture();
    let mut w = WriterAdapter::new(&model, 7).unwrap();
    w.add_confirmed(&ink, "é").unwrap();
    w.update().unwrap();
    assert!(WriterAdapter::new(w.reader(), 7).is_err());
    w.add_confirmed(&ink, "a").unwrap();
    let good = w.export_bytes();
    let different = CtcRecognizer::from_bytes(&weights(|_| {}), ALPHABET).unwrap();
    let wrong = WriterAdapter::new(&different, 7).unwrap().export_bytes();
    assert_eq!(w.import_bytes(&wrong), Err("incompatible writer adapter"));
    for n in 0..good.len() {
        assert!(w.import_bytes(&good[..n]).is_err());
    }
    let mut bad = good.clone();
    bad.push(0);
    assert!(w.import_bytes(&bad).is_err());
    for i in [84, good.len() - 1] {
        let mut bad = good.clone();
        bad[i] ^= 1;
        assert_eq!(w.import_bytes(&bad), Err("invalid writer checksum"));
    }
    // Recompute checksums to exercise identity and parameter validation.
    let resign = |bad: &mut [u8]| {
        let (payload, checksum) = bad.split_at_mut(good.len() - 32);
        checksum.copy_from_slice(&Sha256::digest(payload));
    };
    for i in [0, 4, 8, 40, 72, 76, 80] {
        let mut bad = good.clone();
        bad[i] ^= 1;
        resign(&mut bad);
        assert!(w.import_bytes(&bad).is_err());
    }
    for x in [f32::NAN, f32::INFINITY, f32::MAX, -4.5] {
        let mut bad = good.clone();
        bad[84..88].copy_from_slice(&x.to_le_bytes());
        resign(&mut bad);
        assert_eq!(w.import_bytes(&bad), Err("invalid writer parameter"));
    }
    assert_eq!(w.export_bytes(), good);
    assert!(w.undo());
    assert_eq!(w.update().unwrap().step, 1);
}

#[test]
fn writer_rejects_bad_samples_and_limits_work() {
    let (base, ink) = writer_fixture();
    let mut w = WriterAdapter::new(&base, 7).unwrap();
    for text in ["", "?", "aaa", &"é".repeat(65)] {
        assert!(w.add_confirmed(&ink, text).is_err());
    }
    let mut bad = ink.clone();
    for x in [f32::NAN, 100000.] {
        bad.strokes[0].points[0].x = x;
        assert!(w.add_confirmed(&bad, "é").is_err());
    }
    bad.strokes[0].points = vec![Point::new(0., 0.); 8193];
    assert!(w.add_confirmed(&bad, "é").is_err());
    assert!(w.add_confirmed(&Ink::default(), "é").is_err());
    assert!(w.update().is_err());

    let run = |seed| {
        let mut writer = WriterAdapter::new(&base, seed).unwrap();
        for i in 0..28 {
            writer
                .add_confirmed(&ink, if i % 2 == 0 { "é" } else { "a" })
                .unwrap();
        }
        assert!(writer.add_confirmed(&ink, "a").is_err());
        let steps: Vec<_> = (0..28).map(|_| writer.update().unwrap()).collect();
        (steps, writer.export_bytes())
    };
    assert_eq!(run(7), run(7));
    assert_ne!(run(7).0, run(8).0);
    for i in 1..=100 {
        w.add_confirmed(&ink, "é").unwrap();
        assert_eq!(w.update().unwrap().step, i);
    }
    assert!(w.add_confirmed(&ink, "é").is_err());
    assert!(w.update().is_err());
    w.reset();
    w.add_confirmed(&ink, "é").unwrap();
}

#[test]
fn rebuild_keeps_holdout_separate_and_matches_ordered_updates() {
    use inkcommons_recognizer::{RebuildOptions, WriterRebuild, WriterScore};
    let base = CtcRecognizer::from_bytes(&weights(|_| {}), ALPHABET).unwrap();
    let ink = |i: usize| Ink {
        strokes: vec![Stroke {
            points: vec![Point::new(0., 0.), Point::new(i as f32, 1.)],
        }],
    };
    let labels = ["a", "é", "éa", "a", "aa", "a"];
    let opts = RebuildOptions {
        epochs: 2,
        ..Default::default()
    };
    let mut job = WriterRebuild::new(&base, labels.len(), opts).unwrap();
    assert!(job.step().is_err());
    for (i, label) in labels.iter().enumerate() {
        job.add_confirmed(&ink(i), label).unwrap();
    }
    assert!(job.add_confirmed(&ink(9), "a").is_err());
    let mut online = WriterAdapter::new(&base, opts.seed).unwrap();
    for (i, index) in [0, 3, 2, 5, 2, 5, 0, 3, 1, 4].into_iter().enumerate() {
        assert!(job.export_bytes().is_err());
        let step = job.step().unwrap();
        assert_eq!(
            (step.completed, step.total, step.index, step.evaluating),
            (i + 1, 10, index, i >= 8)
        );
        if !step.evaluating {
            online.add_confirmed(&ink(index), labels[index]).unwrap();
            online.update().unwrap();
        }
    }
    assert!(job.step().is_err());
    assert_eq!(job.export_bytes().unwrap(), online.export_bytes());
    let report = job.report().unwrap();
    assert_eq!(report.training, 4);
    assert_eq!(report.updates, 8);
    assert_eq!(report.holdout, [1, 4]);
    // The biased model reads é on both, scoring 0 + 2 edits over 1 + 2 scalars.
    assert_eq!(
        report.base,
        Some(WriterScore {
            exact_matches: 1,
            exact_match_rate: 0.5,
            edits: 2,
            characters: 3,
            cer: 2. / 3.
        })
    );
    assert_eq!(report.base, report.rebuilt);
}

#[test]
fn rebuild_bounds_and_duplicate_protection() {
    use inkcommons_recognizer::{RebuildOptions, WriterRebuild};
    let (base, ink) = writer_fixture();
    let opts = RebuildOptions::default();
    for n in [0, 1, 257, usize::MAX] {
        assert!(WriterRebuild::new(&base, n, opts).is_err());
    }
    for bad in [
        RebuildOptions { epochs: 6, ..opts },
        RebuildOptions { epochs: 0, ..opts },
        RebuildOptions {
            learning_rate: 0.,
            ..opts
        },
        RebuildOptions {
            learning_rate: f32::NAN,
            ..opts
        },
        RebuildOptions {
            learning_rate: 0.1,
            ..opts
        },
        RebuildOptions {
            holdout: Some(65),
            ..opts
        },
    ] {
        assert!(WriterRebuild::new(&base, 200, bad).is_err());
    }
    let mut job = WriterRebuild::new(&base, 2, opts).unwrap();
    job.add_confirmed(&ink, "a").unwrap();
    let mut shifted = ink.clone();
    for p in &mut shifted.strokes[0].points {
        p.x += 2.;
        p.y *= 5.;
        p.pressure = Some(0.7);
    }
    assert_eq!(job.add_confirmed(&shifted, "a"), Err("duplicate sample"));
    assert_eq!(
        job.add_confirmed(&ink, "é"),
        Err("conflicting reference for same ink")
    );
    assert!(job.report().is_err());
    assert!(job.step().is_err());
}

#[test]
fn output_type_masks_batch_dense_and_incremental_readings() {
    use inkcommons_recognizer::decode::OutputType;
    // The unit model reads é, which only Auto and Text may emit. Without
    // it, types with ASCII letters fall back to a and Number reads nothing.
    let model = CtcRecognizer::from_bytes(&weights(|_| {}), ALPHABET).unwrap();
    let ink = Ink {
        strokes: vec![Stroke {
            points: vec![Point::new(1., 1.), Point::new(1., 2.)],
        }],
    };
    for output_type in OutputType::ALL {
        let options = Options {
            output_type,
            ..Default::default()
        };
        let expected = match output_type {
            OutputType::Auto | OutputType::Text => Some("é"),
            OutputType::Number => None,
            OutputType::Alphanumeric | OutputType::InlineMath => Some("a"),
        };
        let readable = expected.is_some();
        let batch = model.recognize(&ink, &options).unwrap();
        assert_eq!(batch.best().map(|c| c.text.as_str()), expected);
        let dense = model.recognize_dense(&ink, &options).unwrap();
        assert_eq!(dense.best().map(|c| c.text.as_str()), expected);
        let greedy = model.recognize_greedy(&ink, &options).unwrap();
        assert_eq!(greedy.candidates.is_empty(), !readable);
        let mut session = IncrementalRecognizer::new(&model, &options);
        session.add_stroke(ink.strokes[0].clone());
        let preview = session.partial().unwrap();
        assert_eq!(preview.best().map(|c| c.text.as_str()), expected);
        // The request's type wins over the custom search setting.
        let beam = BeamOptions {
            output_type: OutputType::Auto,
            ..Default::default()
        };
        assert_eq!(session.finish_with_beam(beam).unwrap(), batch);
    }
}

// A one-unit model with `classes` outputs: distinct scalars, then the blank.
fn wide_model(classes: usize) -> CtcRecognizer {
    let alphabet: String = (0..classes - 1)
        .map(|i| format!("{}\n", char::from_u32(0x100 + i as u32).unwrap()))
        .chain(["<blank>\n".to_string()])
        .collect();
    let weights = weights(|header| {
        let meta = &mut header["__metadata__"];
        meta["classes"] = json!(classes.to_string());
        meta["alphabet_sha256"] = json!(format!("{:x}", Sha256::digest(alphabet.as_bytes())));
        // The fixture's head is three classes; widen it in place.
        let start = header["head.weight"]["data_offsets"][0].as_u64().unwrap() as usize;
        header["head.weight"] = json!({"dtype":"F32","shape":[classes, 2],
            "data_offsets":[start, start + 8 * classes]});
        header["head.bias"] = json!({"dtype":"F32","shape":[classes],
            "data_offsets":[start + 8 * classes, start + 12 * classes]});
    });
    // Rebuild the data section to match the widened head.
    let n = u64::from_le_bytes(weights[..8].try_into().unwrap()) as usize;
    let header: Value = serde_json::from_slice(&weights[8..8 + n]).unwrap();
    let start = header["head.weight"]["data_offsets"][0].as_u64().unwrap() as usize;
    let mut bytes = weights[..8 + n + start].to_vec();
    bytes.extend((0..3 * classes).flat_map(|_| 0f32.to_le_bytes()));
    CtcRecognizer::from_bytes(&bytes, alphabet.as_bytes()).unwrap()
}

#[test]
fn writer_accepts_up_to_256_classes() {
    for classes in [133, 256] {
        let base = wide_model(classes);
        let writer = WriterAdapter::new(&base, 7).unwrap();
        assert_eq!(writer.export_bytes().len(), 116 + 4 * 3 * classes);
    }
    assert!(WriterAdapter::new(&wide_model(257), 7).is_err());
}

#[test]
fn augmented_reading_pools_variants_and_keeps_spans_valid() {
    use inkcommons_recognizer::Augment;
    let model = CtcRecognizer::from_bytes(&weights(|_| {}), ALPHABET).unwrap();
    let ink = Ink {
        strokes: vec![
            Stroke {
                points: vec![Point::new(0., 0.), Point::new(1., 1.), Point::new(2., 0.)],
            },
            Stroke {
                points: vec![Point::new(3., 0.), Point::new(4., 1.)],
            },
        ],
    };
    let options = Options {
        max_candidates: 2,
        ..Options::default()
    };
    let beam = BeamOptions {
        width: 4,
        ..Default::default()
    };
    let plain = model.recognize_with_beam(&ink, &options, beam).unwrap();
    // No variant: the plain reading, unchanged.
    let same = model
        .recognize_augmented(&ink, &options, beam, &[], 4)
        .unwrap();
    assert_eq!(same, plain);
    let tta = model
        .recognize_augmented(&ink, &options, beam, &Augment::DEFAULT, 4)
        .unwrap();
    tta.validate_for(&ink).unwrap();
    assert!(!tta.candidates.is_empty() && tta.candidates.len() <= 2);
    // This model reads every variant alike, so the best text is unchanged.
    assert_eq!(tta.best().unwrap().text, plain.best().unwrap().text);
    let none = Options {
        max_candidates: 0,
        ..options.clone()
    };
    assert!(model
        .recognize_augmented(&ink, &none, beam, &Augment::DEFAULT, 4)
        .unwrap()
        .candidates
        .is_empty());
}
