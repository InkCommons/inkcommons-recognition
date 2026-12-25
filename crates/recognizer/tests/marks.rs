//! Delayed-mark detection on small hand-built lines (y down, x-height 1).
use inkcommons_recognizer::marks::{
    delayed_marks, detect, early_marks, early_marks_order, MarkOrder, Piece, StrokeOrder,
};
use inkcommons_recognizer::{Ink, InkRange, Point, Stroke};

fn stroke(points: &[(f32, f32)]) -> Stroke {
    Stroke {
        points: points.iter().map(|&(x, y)| Point::new(x, y)).collect(),
    }
}

/// A connected body from `x0` to `x1`: up and down strokes of one x-height.
fn body(x0: f32, x1: f32) -> Stroke {
    let mut points = Vec::new();
    let mut x = x0;
    let mut up = false;
    while x <= x1 {
        points.push((x, if up { 0.0 } else { 1.0 }));
        up = !up;
        x += 0.25;
    }
    stroke(&points)
}

fn accent(x: f32) -> Stroke {
    stroke(&[(x + 0.1, -0.5), (x, -0.3), (x - 0.1, -0.2)])
}

fn dot(x: f32) -> Stroke {
    stroke(&[(x, -0.4), (x, -0.39)])
}

fn bar(x: f32) -> Stroke {
    stroke(&[(x - 0.25, 0.2), (x + 0.25, 0.2)])
}

fn ink(strokes: Vec<Stroke>) -> Ink {
    Ink { strokes }
}

fn order(ink: &Ink, mode: MarkOrder) -> Vec<u32> {
    delayed_marks(ink, mode).strokes()
}

#[test]
fn school_order_moves_each_mark_after_its_host() {
    // « établi »: é+t body, abli body, then accent, t bar and i dot.
    let line = ink(vec![
        body(0.0, 1.5),
        body(1.8, 4.0),
        accent(0.3),
        bar(1.2),
        dot(3.7),
    ]);
    assert_eq!(order(&line, MarkOrder::Strokes), [0, 2, 3, 1, 4]);
    assert_eq!(
        detect(&line, MarkOrder::Strokes),
        [None, None, Some(0), Some(0), None]
    );
    assert_eq!(order(&line, MarkOrder::Off), [0, 1, 2, 3, 4]);
}

#[test]
fn marks_written_first_or_in_place_stay() {
    let first = ink(vec![accent(0.3), body(0.0, 1.5), body(1.8, 4.0)]);
    assert!(delayed_marks(&first, MarkOrder::Strokes).is_identity());
    let in_place = ink(vec![body(0.0, 1.5), accent(0.3), body(1.8, 4.0), dot(3.7)]);
    assert!(delayed_marks(&in_place, MarkOrder::Strokes).is_identity());
    // A mark of the next word written before that word.
    let next = ink(vec![body(0.0, 1.5), accent(2.3), body(2.0, 4.0)]);
    assert!(delayed_marks(&next, MarkOrder::Strokes).is_identity());
}

#[test]
fn i_dot_and_t_bar_follow_their_word() {
    // « petit lit »: both words first, then two bars and two dots.
    let line = ink(vec![
        body(0.0, 2.5),
        body(3.0, 4.5),
        dot(1.8),
        bar(2.2),
        dot(3.7),
        bar(4.2),
    ]);
    assert_eq!(order(&line, MarkOrder::Strokes), [0, 2, 3, 1, 4, 5]);
}

#[test]
fn long_accent_touching_the_letter_is_a_mark() {
    // Longer than an x-height and reaching down into the body.
    let long = stroke(&[(0.9, -0.6), (0.5, -0.2), (0.2, 0.15)]);
    let line = ink(vec![body(0.0, 1.5), body(1.8, 4.0), long]);
    assert_eq!(order(&line, MarkOrder::Strokes), [0, 2, 1]);
}

#[test]
fn capital_bars_and_bodies_are_not_marks() {
    // E: stem, then three bars written in place, then the next word.
    let e = ink(vec![
        stroke(&[(0.0, -1.0), (0.0, 1.0)]),
        stroke(&[(0.0, -1.0), (0.6, -1.0)]),
        stroke(&[(0.0, 0.0), (0.45, 0.0)]),
        stroke(&[(0.0, 1.0), (0.6, 1.0)]),
        body(1.0, 3.0),
    ]);
    assert!(delayed_marks(&e, MarkOrder::Strokes).is_identity());
    // A large late stroke is never treated as a mark.
    let late = ink(vec![body(0.0, 1.5), body(1.8, 4.0), body(0.2, 1.4)]);
    assert!(delayed_marks(&late, MarkOrder::Strokes).is_identity());
}

#[test]
fn empty_and_invalid_ink_keep_their_order() {
    let empty = ink(vec![
        body(0.0, 1.5),
        Stroke::default(),
        body(1.8, 4.0),
        accent(0.3),
    ]);
    assert_eq!(order(&empty, MarkOrder::Strokes), [0, 3, 1, 2]);
    let nan = ink(vec![
        body(0.0, 1.5),
        body(1.8, 4.0),
        stroke(&[(f32::NAN, 0.0)]),
    ]);
    assert!(delayed_marks(&nan, MarkOrder::Strokes).is_identity());
    let still = ink(vec![dot(0.0), dot(0.0), dot(0.0)]);
    assert!(delayed_marks(&still, MarkOrder::Strokes).is_identity());
    assert!(delayed_marks(&Ink::default(), MarkOrder::Strokes).is_identity());
}

#[test]
fn split_cuts_a_whole_word_host_after_the_marked_letter() {
    // One body for the whole word, marks after it (Eduscol-2013-b style).
    let line = ink(vec![body(0.0, 4.0), accent(0.3), bar(1.2), dot(3.0)]);
    assert!(delayed_marks(&line, MarkOrder::Strokes).is_identity());
    let split = delayed_marks(&line, MarkOrder::Split);
    let pieces = split.pieces();
    assert_eq!(split.strokes(), [0, 1, 0, 2, 0, 3, 0]);
    // Every original point appears exactly once.
    let mut covered = vec![0; line.strokes[0].points.len()];
    for p in pieces.iter().filter(|p| p.stroke == 0) {
        for k in p.start..p.end {
            covered[k as usize] += 1;
        }
    }
    assert!(covered.iter().all(|&c| c == 1));
    // Pieces are cut after the marked letter, left to right.
    let cuts: Vec<u32> = pieces
        .iter()
        .filter(|p| p.stroke == 0)
        .map(|p| p.end)
        .collect();
    assert!(cuts.windows(2).all(|w| w[0] < w[1]));
    let x = |k: u32| line.strokes[0].points[k as usize - 1].x;
    assert!(x(cuts[0]) <= 0.3 + 0.3 && x(cuts[1]) <= 1.2 + 0.3);
    // A short exit stroke is not cut off on its own.
    let end = ink(vec![body(0.0, 4.0), dot(3.9)]);
    assert!(delayed_marks(&end, MarkOrder::Split).is_identity());
}

#[test]
fn ranges_map_back_to_original_strokes_and_points() {
    let line = ink(vec![body(0.0, 4.0), accent(0.3)]);
    let split = delayed_marks(&line, MarkOrder::Split);
    let copy = split.apply(&line);
    assert_eq!(copy.point_count(), line.point_count());
    let first = split.pieces()[0];
    let second = split.pieces()[2];
    assert_eq!(second.start, first.end);
    // A range in the third reordered stroke maps into stroke 0.
    let back = split.restore(InkRange {
        stroke: 2,
        start: 1,
        end: 3,
    });
    assert_eq!(
        back,
        InkRange {
            stroke: 0,
            start: second.start + 1,
            end: second.start + 3,
        }
    );
    // Adjacent pieces of one stroke join again.
    let mut ranges = vec![
        InkRange {
            stroke: 0,
            start: 0,
            end: first.end,
        },
        InkRange {
            stroke: 2,
            start: 0,
            end: 2,
        },
    ];
    split.restore_all(&mut ranges);
    assert_eq!(
        ranges,
        [InkRange {
            stroke: 0,
            start: 0,
            end: first.end + 2,
        }]
    );
    assert_eq!(
        copy.strokes[1].points, line.strokes[1].points,
        "the mark keeps its own points"
    );
}

#[test]
fn explicit_orders_must_be_permutations() {
    let line = ink(vec![body(0.0, 1.0), dot(0.5)]);
    assert!(StrokeOrder::from_order(&line, &[1, 0]).is_some());
    assert!(StrokeOrder::from_order(&line, &[0, 0]).is_none());
    assert!(StrokeOrder::from_order(&line, &[0]).is_none());
    assert!(StrokeOrder::from_order(&line, &[0, 2]).is_none());
    let identity = StrokeOrder::identity(&line);
    assert!(identity.is_identity());
    assert_eq!(
        identity.pieces()[1],
        Piece {
            stroke: 1,
            start: 0,
            end: 2
        }
    );
}

#[test]
fn pieces_must_cover_each_stroke_once_in_order() {
    let line = ink(vec![body(0.0, 2.0), accent(0.3)]);
    let n = line.strokes[0].points.len() as u32;
    let piece = |stroke, start, end| Piece { stroke, start, end };
    let after_letter = vec![piece(0, 0, 3), piece(1, 0, 3), piece(0, 3, n)];
    let order = StrokeOrder::from_pieces(&line, after_letter.clone()).unwrap();
    assert_eq!(order.pieces(), &after_letter[..]);
    assert_eq!(order.apply(&line).strokes.len(), 3);
    for wrong in [
        vec![piece(0, 3, n), piece(1, 0, 3), piece(0, 0, 3)],
        vec![piece(0, 0, 3), piece(1, 0, 3)],
        vec![piece(0, 0, n), piece(1, 0, 3), piece(1, 0, 3)],
        vec![piece(0, 0, n + 1), piece(1, 0, 3)],
        vec![piece(0, 0, n), piece(2, 0, 0)],
    ] {
        assert!(StrokeOrder::from_pieces(&line, wrong).is_none());
    }
}

#[test]
fn marks_written_before_their_letter_follow_it() {
    // « lit » with the dot written before the word, then the t bar.
    let line = ink(vec![dot(1.8), body(0.0, 2.5), bar(2.2)]);
    assert_eq!(early_marks(&line), [Some(1), None, None]);
    assert_eq!(early_marks_order(&line).strokes(), [1, 0, 2]);
    // The accent of « été » before its first word, the mark of the next
    // word before that word.
    let first = ink(vec![accent(0.3), body(0.0, 1.5), body(1.8, 4.0)]);
    assert_eq!(early_marks_order(&first).strokes(), [1, 0, 2]);
    let next = ink(vec![body(0.0, 1.5), accent(2.3), body(2.0, 4.0)]);
    assert_eq!(early_marks_order(&next).strokes(), [0, 2, 1]);
}

#[test]
fn marks_in_place_or_late_are_not_early() {
    let in_place = ink(vec![body(0.0, 1.5), accent(0.3), body(1.8, 4.0), dot(3.7)]);
    assert_eq!(early_marks(&in_place), [None; 4]);
    let late = ink(vec![body(0.0, 2.5), body(3.0, 4.5), dot(1.8), bar(2.2)]);
    assert!(early_marks_order(&late).is_identity());
    // Capital bars are written in place, and a host never moves.
    let e = ink(vec![
        stroke(&[(0.0, -1.0), (0.0, 1.0)]),
        stroke(&[(0.0, -1.0), (0.6, -1.0)]),
        stroke(&[(0.0, 0.0), (0.45, 0.0)]),
        stroke(&[(0.0, 1.0), (0.6, 1.0)]),
        body(1.0, 3.0),
    ]);
    assert!(early_marks_order(&e).is_identity());
    // A short body next to the following letter is not a mark of it.
    let short = ink(vec![body(0.0, 0.5), body(0.6, 3.0)]);
    assert!(early_marks_order(&short).is_identity());
    for empty in [ink(vec![]), ink(vec![dot(0.0)])] {
        assert!(early_marks_order(&empty).is_identity());
    }
}
