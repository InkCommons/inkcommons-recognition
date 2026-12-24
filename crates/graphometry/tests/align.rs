// SPDX-FileCopyrightText: 2026 InkCommons contributors
// SPDX-License-Identifier: MIT

//! Text-to-ink alignment on synthetic ink, with a one-unit CTC model built
//! here (no trained weights).
use inkcommons_graphometry::align::{
    align, letters_from_spans, point_accuracy, stroke_gaps, Method, Rejection, Thresholds,
};
use inkcommons_recognizer::{CtcRecognizer, Ink, InkRange, Point, Span, SpanKind, Stroke};
use serde_json::json;
use sha2::{Digest, Sha256};

const ALPHABET: &[u8] = "é\n<blank>\na\n".as_bytes();

/// A model that reads `é` everywhere: the head bias favours class 0.
fn model() -> CtcRecognizer {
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
    let mut bytes = serde_json::to_vec(&header).unwrap();
    bytes.resize(bytes.len().next_multiple_of(8), b' ');
    let weights = [(bytes.len() as u64).to_le_bytes().to_vec(), bytes, data].concat();
    CtcRecognizer::from_bytes(&weights, ALPHABET).unwrap()
}

fn stroke(x0: f32, n: usize) -> Stroke {
    Stroke {
        points: (0..n)
            .map(|i| Point::new(x0 + i as f32, (i % 3) as f32))
            .collect(),
    }
}

#[test]
fn confident_ctc_alignments_are_kept_and_weak_ones_rejected() {
    let ink = Ink {
        strokes: vec![stroke(0.0, 12)],
    };
    let a = align(&model(), &ink, "é", Thresholds::default()).unwrap();
    assert_eq!(a.method, Method::Ctc);
    assert_eq!(a.letters, vec![vec![0; 12]]);
    assert!(a.weakest.unwrap() > 0.99 && a.frame_margin.unwrap() > -1e-3);
    // The model never reads `a`: rejected, and two letters on one stroke
    // cannot be split by stroke gaps.
    let weak = align(&model(), &ink, "aa", Thresholds::default());
    assert!(matches!(
        weak,
        Err(Rejection::LowConfidence) | Err(Rejection::Failed)
    ));
    // Characters outside the alphabet fail, and overlapping strokes cannot
    // be split.
    let crossed = Ink {
        strokes: vec![stroke(0.0, 6), stroke(3.0, 2)],
    };
    assert_eq!(
        align(&model(), &crossed, "zz", Thresholds::default()),
        Err(Rejection::Failed)
    );
}

#[test]
fn stroke_gaps_place_separate_strokes_only() {
    let separate = Ink {
        strokes: vec![stroke(0.0, 4), stroke(10.0, 5)],
    };
    // The model would read é é: rejected, then one stroke per letter.
    let a = align(&model(), &separate, "a a", Thresholds::default()).unwrap();
    assert_eq!(a.method, Method::StrokeGaps);
    assert_eq!(a.letters, vec![vec![0; 4], vec![2; 5]]);
    // Overlapping strokes (a crossbar, a dot over the body) are refused.
    let overlapping = Ink {
        strokes: vec![stroke(0.0, 6), stroke(3.0, 2)],
    };
    assert_eq!(stroke_gaps(&overlapping, "aa"), None);
    assert_eq!(stroke_gaps(&separate, "aaa"), None);
}

#[test]
fn spans_become_one_character_index_per_point() {
    let ink = Ink {
        strokes: vec![stroke(0.0, 6), stroke(10.0, 3)],
    };
    let span = |c: u32, ranges: &[(u32, u32, u32)]| Span {
        kind: SpanKind::Character,
        chars: c..c + 1,
        ink: ranges
            .iter()
            .map(|&(stroke, start, end)| InkRange { stroke, start, end })
            .collect(),
    };
    // "ab c": b and a share point 3; the space has an emission inside b.
    let spans = [
        span(0, &[(0, 0, 4)]),
        span(1, &[(0, 3, 6)]),
        span(2, &[(0, 4, 5)]),
        span(3, &[(1, 0, 3)]),
    ];
    let letters = letters_from_spans(&ink, &spans, "ab c").unwrap();
    assert_eq!(letters, vec![vec![0, 0, 0, 1, 1, 1], vec![3, 3, 3]]);
    // A stroke without any span cannot be placed.
    assert_eq!(letters_from_spans(&ink, &spans[..3], "ab c"), None);
    let truth = vec![vec![0, 0, 0, 0, 1, 1], vec![3, 3, 3]];
    assert_eq!(point_accuracy(&letters, &truth), Some(8.0 / 9.0));
}
