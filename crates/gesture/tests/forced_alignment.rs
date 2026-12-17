//! Reproduce the fixture study with in-memory CI weights or a local checkpoint.
use inkcommons_gesture::{compare, compare_candidate, compare_text, FrenchHand, Report, Status};
use inkcommons_inkml::profile;
use inkcommons_recognizer::{CtcRecognizer, InkRange, Options, Recognizer};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, env, fs, path::PathBuf};

const FIXTURES: [&str; 3] = [
    include_str!("../../../eval/fixtures/connected-ete.inkml"),
    include_str!("../../../eval/fixtures/ecole-bonjour.inkml"),
    include_str!("../../../eval/fixtures/everyday-hello-world.inkml"),
];

// One small BiLSTM, xorshift32 seed 7. The alphabet covers all three lines.
fn random_model() -> CtcRecognizer {
    let alphabet = "é\nt\nb\no\nn\nj\nu\nr\nH\ne\nl\n \nw\nd\n<blank>\n";
    let classes = alphabet.lines().count();
    let mut header = json!({"__metadata__": {
        "architecture":"bilstm-ctc-v1", "layers":"1", "hidden":"4", "classes":classes.to_string(), "inputs":"3",
        "features_version":"1", "step":"0.15", "baseline":"0", "slant":"0",
        "alphabet_sha256":format!("{:x}", Sha256::digest(alphabet)),
        "id":"test/random", "version":"1", "languages":"fr,en", "training_commit":"untrained"
    }});
    let mut seed = 7u32;
    let mut data = Vec::new();
    let mut tensor = |name: &str, shape: &[usize]| {
        let start = data.len();
        for _ in 0..shape.iter().product::<usize>() {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            data.extend(((seed >> 24) as f32 / 128. - 1.).to_le_bytes());
        }
        header[name] = json!({"dtype":"F32","shape":shape,"data_offsets":[start, data.len()]});
    };
    for dir in ["forward", "backward"] {
        tensor(&format!("0.{dir}.Wi"), &[16, 3]);
        tensor(&format!("0.{dir}.Wh"), &[16, 4]);
        tensor(&format!("0.{dir}.bias"), &[16]);
    }
    tensor("head.weight", &[classes, 8]);
    tensor("head.bias", &[classes]);
    let mut bytes = serde_json::to_vec(&header).unwrap();
    bytes.resize(bytes.len().next_multiple_of(8), b' ');
    let weights = [(bytes.len() as u64).to_le_bytes().to_vec(), bytes, data].concat();
    CtcRecognizer::from_bytes(&weights, alphabet.as_bytes()).unwrap()
}

fn points(ranges: &[InkRange]) -> BTreeSet<(u32, u32)> {
    ranges
        .iter()
        .flat_map(|r| (r.start..r.end).map(|p| (r.stroke, p)))
        .collect()
}

fn measure(label: &str, report: &Report) -> usize {
    let count = report
        .characters
        .iter()
        .filter(|c| c.status == Status::Compared)
        .count();
    let findings: Vec<_> = report
        .characters
        .iter()
        .flat_map(|c| c.findings.iter().map(|f| (c.index, f.kind, f.severity)))
        .collect();
    let eligible = report
        .characters
        .iter()
        .filter(|c| c.status != Status::NoModelInk)
        .count();
    println!(
        "{label} {:?} {count}/{eligible} compared, {} findings {findings:?}",
        report.text,
        findings.len()
    );
    count
}

fn evaluate(model: &CtcRecognizer, trained: bool) {
    let mut ious = vec![];
    let mut sparse_ious = vec![];
    for xml in FIXTURES {
        let (doc, profile) = profile::read(xml).unwrap();
        let ink = &doc.ink;
        let hand = FrenchHand::from_name(profile.hand.as_deref().unwrap()).unwrap();
        let seed = profile.seed.unwrap();
        let text = profile.truth.as_deref().unwrap();
        let aligned = model.force_align(ink, text).unwrap();
        let report = compare_text(ink, text, model, hand, seed).unwrap();
        assert_eq!(
            report,
            compare(ink, text, &aligned.spans, hand, seed).unwrap()
        );
        assert_eq!(aligned.frames.len(), text.chars().count());
        assert_eq!(aligned.spans.len(), text.chars().count());
        let covered: BTreeSet<_> = aligned.spans.iter().flat_map(|s| points(&s.ink)).collect();
        assert_eq!(covered.len(), ink.point_count());
        let truth = compare(ink, text, &profile.truth_spans, hand, seed).unwrap();
        assert_eq!(measure("engine", &truth), profile.truth_spans.len());
        assert!(truth.characters.iter().all(|c| c.findings.is_empty()));
        assert_eq!(measure("forced", &report), profile.truth_spans.len());

        let options = Options::default();
        let sparse = model.recognize(ink, &options).unwrap();
        let dense = model.recognize_dense(ink, &options).unwrap();
        dense.validate_for(ink).unwrap();
        let best = dense.best().unwrap();
        let mut expected = sparse.clone();
        let first = &mut expected.candidates[0];
        first.spans = model.force_align(ink, &first.text).unwrap().spans;
        assert_eq!(dense, expected);
        let before = compare_candidate(ink, sparse.best().unwrap(), hand, seed).unwrap();
        let after = compare_candidate(ink, best, hand, seed).unwrap();
        let n_before = measure("sparse", &before);
        let n_after = measure("dense", &after);
        assert!(n_after > n_before);
        if trained {
            assert_eq!(report, after);
            assert_eq!(n_before, 0);
        }

        for c in &report.characters {
            let Some(span) = profile
                .truth_spans
                .iter()
                .find(|s| s.chars.start == c.index)
            else {
                assert_eq!(c.status, Status::NoModelInk);
                continue;
            };
            let expected = points(&span.ink);
            let iou = |ranges: &[InkRange]| {
                let actual = points(ranges);
                actual.intersection(&expected).count() as f64
                    / actual.union(&expected).count() as f64
            };
            let overlap = iou(&c.source);
            println!("{} {:?} {overlap:.4}", c.index, c.character);
            if trained {
                assert!(overlap > 0.);
                sparse_ious.push(iou(&before.characters[c.index as usize].source));
            }
            ious.push(overlap);
        }
    }
    assert_eq!(ious.len(), 20);
    let mean = ious.iter().sum::<f64>() / ious.len() as f64;
    println!("mean IoU {mean:.4}");
    if trained {
        println!(
            "sparse mean IoU {:.4}",
            sparse_ious.iter().sum::<f64>() / sparse_ious.len() as f64
        );
        assert!(mean > 0.75);
    }
}

#[test]
fn seeded_random_alignment() {
    evaluate(&random_model(), false);
}

#[test]
#[ignore = "requires local M2.2 expanded checkpoint"]
fn trained_alignment() {
    let dir = PathBuf::from(env::var_os("INKCOMMONS_TRAINED_DIR").unwrap());
    let weights = fs::read(dir.join("model.safetensors")).unwrap();
    assert_eq!(
        format!("{:x}", Sha256::digest(&weights)),
        "de33929c32362ad3f152961169c1202289bb1a3348927861ff7e32a57234eef4"
    );
    let alphabet = fs::read(dir.join("model.alphabet.txt")).unwrap();
    evaluate(
        &CtcRecognizer::from_bytes(&weights, &alphabet).unwrap(),
        true,
    );
}
