//! Delayed-mark reordering on school replays, where marks follow the word.
use inkcommons_gesture::{
    replay::{replay, Placement, Reading},
    FrenchHand, Settings,
};
use inkcommons_inkml::profile;
use inkcommons_recognizer::marks::{delayed_marks, MarkOrder};
use inkcommons_recognizer::{Ink, Span};

fn school(text: &str, hand: FrenchHand) -> (Ink, Vec<Span>) {
    let demo = replay(
        Reading::Text(text),
        hand,
        7,
        &Settings::default(),
        Placement::default(),
        None,
    )
    .unwrap();
    let (doc, annotations) = profile::read(&demo.inkml).unwrap();
    (doc.ink, annotations.truth_spans)
}

/// Strokes holding each character, in text order.
fn strokes(spans: &[Span]) -> Vec<Vec<u32>> {
    spans
        .iter()
        .map(|s| s.ink.iter().map(|r| r.stroke).collect())
        .collect()
}

#[test]
fn etabli_ecole_puts_the_accent_and_bar_after_their_body() {
    let (ink, spans) = school("établi", FrenchHand::Ecole);
    // é+t body, abli body, accent, t bar, i dot.
    assert_eq!(
        strokes(&spans),
        [
            vec![0, 2],
            vec![0, 3],
            vec![1],
            vec![1],
            vec![1],
            vec![1, 4]
        ]
    );
    assert_eq!(
        delayed_marks(&ink, MarkOrder::Strokes).strokes(),
        [0, 2, 3, 1, 4]
    );
}

#[test]
fn etabli_eduscol_needs_a_split_of_its_single_body() {
    let (ink, spans) = school("établi", FrenchHand::Eduscol2013B);
    // One body for the word, then accent, t bar and i dot.
    assert_eq!(
        strokes(&spans),
        [
            vec![0, 1],
            vec![0, 2],
            vec![0],
            vec![0],
            vec![0],
            vec![0, 3]
        ]
    );
    assert!(delayed_marks(&ink, MarkOrder::Strokes).is_identity());
    let split = delayed_marks(&ink, MarkOrder::Split);
    assert_eq!(split.strokes(), [0, 1, 0, 2, 0, 3]);
    // Each mark follows the body piece that ends its own letter.
    let pieces = split.pieces();
    for (mark, letter) in [(1, 0), (2, 1)] {
        let k = pieces.iter().position(|p| p.stroke == mark).unwrap();
        let end = spans[letter].ink[0].end;
        let host = pieces[k - 1];
        assert!(
            host.start < end && end <= host.end + 2,
            "{mark}: {host:?} vs {end}"
        );
    }
}

#[test]
fn words_without_delayed_marks_are_unchanged() {
    for hand in [FrenchHand::Ecole, FrenchHand::Eduscol2013B] {
        let (ink, _) = school("mur", hand);
        assert!(delayed_marks(&ink, MarkOrder::Strokes).is_identity());
        assert!(delayed_marks(&ink, MarkOrder::Split).is_identity());
    }
}
