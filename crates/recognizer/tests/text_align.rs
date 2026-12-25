// SPDX-FileCopyrightText: 2026 InkCommons contributors
// SPDX-License-Identifier: MIT

//! Multi-line alignment: each line of ink aligned with its line of text.
use inkcommons_recognizer::text_align::{align_lines, Aligned, Method, Rejection};
use inkcommons_recognizer::{Ink, Point, Stroke};

/// One small stroke per character of `text`, on the line at height `y`.
fn line(text: &str, y: f32) -> Vec<Stroke> {
    text.chars()
        .enumerate()
        .filter(|(_, c)| !c.is_whitespace())
        .map(|(i, _)| {
            let x = i as f32 * 12.0;
            Stroke {
                points: [(x, y), (x + 3., y + 10.), (x + 10., y + 8.)]
                    .iter()
                    .map(|&(x, y)| Point::new(x, y))
                    .collect(),
            }
        })
        .collect()
}

/// A fake aligner: stroke k carries the k-th non-space character of `text`.
fn by_strokes(ink: &Ink, text: &str) -> Result<Aligned, Rejection> {
    let at: Vec<u32> = text
        .chars()
        .enumerate()
        .filter(|(_, c)| !c.is_whitespace())
        .map(|(i, _)| i as u32)
        .collect();
    if at.len() != ink.strokes.len() {
        return Err(Rejection::Failed);
    }
    Ok(Aligned {
        letters: ink
            .strokes
            .iter()
            .zip(&at)
            .map(|(s, &c)| vec![c; s.points.len()])
            .collect(),
        method: if text.len() > 4 {
            Method::StrokeGaps
        } else {
            Method::Ctc
        },
        frame_margin: Some(text.len() as f32),
        weakest: None,
    })
}

#[test]
fn every_line_maps_back_into_the_whole_text() {
    let text = "ab cd\n\nefg\nhi";
    let mut ink = Ink::default();
    ink.strokes.extend(line("ab cd", 0.0));
    ink.strokes.extend(line("efg", 60.0));
    ink.strokes.extend(line("hi", 120.0));
    let mut calls = Vec::new();
    let aligned = align_lines(&ink, text, |ink, line| {
        calls.push(line.to_string());
        by_strokes(ink, line)
    })
    .unwrap();
    assert_eq!(calls, ["ab cd", "efg", "hi"]);
    let chars: Vec<char> = text.chars().collect();
    let read: String = aligned
        .letters
        .iter()
        .map(|l| chars[l[0] as usize])
        .collect();
    assert_eq!(read, "abcdefghi");
    // One line fell back to stroke gaps; margins keep the weakest line.
    assert_eq!(aligned.method, Method::StrokeGaps);
    assert_eq!(aligned.frame_margin, Some(2.0));
    assert_eq!(aligned.weakest, None);
}

#[test]
fn a_line_count_mismatch_or_a_failed_line_rejects_the_page() {
    let mut ink = Ink::default();
    ink.strokes.extend(line("ab", 0.0));
    ink.strokes.extend(line("cd", 60.0));
    assert_eq!(
        align_lines(&ink, "ab\ncd\nef", by_strokes).unwrap_err(),
        Rejection::Failed
    );
    assert_eq!(
        align_lines(&ink, "ab\ncde", by_strokes).unwrap_err(),
        Rejection::Failed
    );
    assert!(align_lines(&ink, "ab\ncd", by_strokes).is_ok());
}
