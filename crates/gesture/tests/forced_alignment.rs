//! Reproduce the fixture study with in-memory CI weights or a local checkpoint.
mod support;

use inkcommons_gesture::{
    compare, compare_candidate, compare_text, FrenchHand, Report, Settings, Status,
};
use inkcommons_inkml::profile;
use inkcommons_recognizer::marks::MarkOrder;
use inkcommons_recognizer::{CtcRecognizer, InkRange, Options, Recognizer};
use std::collections::BTreeSet;

const FIXTURES: [&str; 3] = [
    include_str!("../../../eval/fixtures/connected-ete.inkml"),
    include_str!("../../../eval/fixtures/ecole-bonjour.inkml"),
    include_str!("../../../eval/fixtures/everyday-hello-world.inkml"),
];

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
    for (xml, expected_compared) in FIXTURES.into_iter().zip([3, 2, 3]) {
        let (doc, profile) = profile::read(xml).unwrap();
        let ink = &doc.ink;
        let hand = FrenchHand::from_name(profile.hand.as_deref().unwrap()).unwrap();
        let seed = profile.seed.unwrap();
        let text = profile.truth.as_deref().unwrap();
        // Gesture evidence reads the ink in writing order.
        let aligned = model.force_align_with(ink, text, MarkOrder::Off).unwrap();
        let report = compare_text(ink, text, model, hand, seed, &Settings::default()).unwrap();
        let raw = compare(ink, text, &aligned.spans, hand, seed, &Settings::default()).unwrap();
        let count = measure("guarded", &report);
        assert_eq!(count, if trained { expected_compared } else { 0 });
        let rejected = report
            .characters
            .iter()
            .any(|c| c.status == Status::RejectedAlignment);
        for (c, original) in report.characters.iter().zip(&raw.characters) {
            println!("{} {:?} {:?}", c.index, c.character, c.status);
            // A rejected line alignment keeps no links.
            if rejected {
                assert!(c.source.is_empty());
            } else {
                assert_eq!(c.source, original.source);
            }
            assert!(c.findings.is_empty());
            if c.status != Status::Compared {
                assert!(c.matches.is_empty());
                assert_eq!(
                    (c.height_ratio, c.slant_delta, c.shape_distance),
                    (None, None, None)
                );
            }
        }
        assert_eq!(aligned.frames.len(), text.chars().count());
        assert_eq!(aligned.spans.len(), text.chars().count());
        let covered: BTreeSet<_> = aligned.spans.iter().flat_map(|s| points(&s.ink)).collect();
        assert_eq!(covered.len(), ink.point_count());
        let truth = compare(
            ink,
            text,
            &profile.truth_spans,
            hand,
            seed,
            &Settings::default(),
        )
        .unwrap();
        assert_eq!(measure("engine", &truth), profile.truth_spans.len());
        assert!(truth.characters.iter().all(|c| c.findings.is_empty()));
        assert_eq!(measure("raw", &raw), profile.truth_spans.len());

        let options = Options::default();
        let sparse = model.recognize(ink, &options).unwrap();
        let dense = model.recognize_dense(ink, &options).unwrap();
        dense.validate_for(ink).unwrap();
        let best = dense.best().unwrap();
        let mut expected = sparse.clone();
        let first = &mut expected.candidates[0];
        first.spans = model.force_align(ink, &first.text).unwrap().spans;
        assert_eq!(dense, expected);
        let before = compare_candidate(
            ink,
            sparse.best().unwrap(),
            hand,
            seed,
            &Settings::default(),
        )
        .unwrap();
        let after = compare_candidate(ink, best, hand, seed, &Settings::default()).unwrap();
        let n_before = measure("sparse", &before);
        let n_after = measure("dense links", &after);
        assert!(n_after > n_before);
        let guarded =
            compare_text(ink, &best.text, model, hand, seed, &Settings::default()).unwrap();
        assert_eq!(measure("guarded best", &guarded), count);
        assert!(guarded.characters.iter().all(|c| c.findings.is_empty()));
        if trained {
            assert_eq!(raw, after);
            assert_eq!(report, guarded);
            assert_eq!(n_before, 0);
        } else {
            assert!(report.characters.iter().all(|c| matches!(
                c.status,
                Status::WeakEmission
                    | Status::NoModelInk
                    | Status::InsufficientInk
                    | Status::RejectedAlignment
            )));
            assert_eq!(report.scale, None);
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
    let alphabet = "é\nt\nb\no\nn\nj\nu\nr\nH\ne\nl\n \nw\nd\n<blank>\n";
    evaluate(&support::random_model(alphabet), false);
}

#[test]
#[ignore = "requires local M2.2 expanded checkpoint"]
fn trained_alignment() {
    evaluate(&support::trained_model(), true);
}
