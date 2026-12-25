// SPDX-FileCopyrightText: 2026 InkCommons contributors
// SPDX-License-Identifier: MIT

//! Coherence measures on synthetic ink only.
use inkcommons_cursive::{layout_school_with_options, FrenchHand, FrenchStyle};
use inkcommons_graphometry::coherence::{measure, OVERLAP_TOLERANCE};
use inkcommons_graphometry::engine::ink_of;
use inkcommons_graphometry::style::AlignedLine;

fn school(text: &str, seed: u64) -> (inkcommons_recognizer::Ink, Vec<Vec<u32>>) {
    let features = FrenchHand::Traditionnelle.school_features().unwrap();
    let points = layout_school_with_options(
        text,
        seed,
        &features.pen(),
        &FrenchStyle::default(),
        &features,
    )
    .unwrap();
    ink_of(&points, 40.0)
}

#[test]
fn school_ink_holds_together() {
    for (i, text) in [
        "simplement du faux texte",
        "mmmnnn",
        "la mise en page avant impression",
    ]
    .iter()
    .enumerate()
    {
        let (ink, letters) = school(text, 3 + i as u64);
        let c = measure(&AlignedLine {
            ink: &ink,
            letters: &letters,
            text,
        })
        .unwrap();
        assert_eq!(c.overlapping, 0, "{text}: {:?}", c.piled);
        assert!(
            c.worst_overlap <= OVERLAP_TOLERANCE,
            "{text}: {}",
            c.worst_overlap
        );
        assert!(
            c.arch_mismatches.is_empty(),
            "{text}: {:?}",
            c.arch_mismatches
        );
        assert!(c.x_height_cv.unwrap() < 0.1, "{text}: {:?}", c.x_height_cv);
    }
    let (ink, letters) = school("mmmnnn", 1);
    let c = measure(&AlignedLine {
        ink: &ink,
        letters: &letters,
        text: "mmmnnn",
    })
    .unwrap();
    assert_eq!(c.arch_letters, 6);
}

#[test]
fn letters_drawn_on_top_of_their_neighbour_are_found() {
    let text = "simplement";
    let (mut ink, letters) = school(text, 2);
    // Move the i (index 1) back onto the s, as a misplaced glyph would be.
    let xs: Vec<f32> = ink
        .strokes
        .iter()
        .zip(&letters)
        .flat_map(|(s, l)| {
            s.points
                .iter()
                .zip(l)
                .filter(|(_, &c)| c == 0)
                .map(|(p, _)| p.x)
        })
        .collect();
    let s_width =
        xs.iter().copied().fold(f32::MIN, f32::max) - xs.iter().copied().fold(f32::MAX, f32::min);
    for (s, l) in ink.strokes.iter_mut().zip(&letters) {
        for (p, &c) in s.points.iter_mut().zip(l) {
            if c >= 1 {
                p.x -= 0.7 * s_width;
            }
        }
    }
    let c = measure(&AlignedLine {
        ink: &ink,
        letters: &letters,
        text,
    })
    .unwrap();
    assert!(c.piled.iter().any(|&(i, _)| i == 0), "{:?}", c.piled);
    assert!(c.worst_overlap > OVERLAP_TOLERANCE);
}

#[test]
fn flattened_arches_are_reported() {
    let text = "mmmnnn";
    let (mut ink, letters) = school(text, 4);
    // Squash the m and n vertically to half an x-height around mid-height.
    let ys: Vec<f32> = ink
        .strokes
        .iter()
        .flat_map(|s| s.points.iter().map(|p| p.y))
        .collect();
    let (top, bottom) = (
        ys.iter().copied().fold(f32::MAX, f32::min),
        ys.iter().copied().fold(f32::MIN, f32::max),
    );
    let mid = (top + bottom) / 2.0;
    for (s, l) in ink.strokes.iter_mut().zip(&letters) {
        for (p, &c) in s.points.iter_mut().zip(l) {
            if c == 1 {
                p.y = mid + (p.y - mid) * 0.3;
            }
        }
    }
    let c = measure(&AlignedLine {
        ink: &ink,
        letters: &letters,
        text,
    })
    .unwrap();
    assert!(
        c.arch_mismatches.iter().any(|m| m.0 == 1),
        "{:?}",
        c.arch_mismatches
    );
}
