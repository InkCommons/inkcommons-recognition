//! Host overrides of line and word membership (M5.2 follow-up, #324).
//! Synthetic geometric strokes only.
use inkcommons_recognizer::page::{
    analyze_page, apply_overrides, recognize_layout, Override, PageLayout, PageOptions,
    PageRecognition, PageRecognizer, StrokeClass,
};
use inkcommons_recognizer::{
    Candidate, Error, Ink, InkRange, Model, Options, Point, Recognition, Recognizer, Span,
    SpanKind, Stroke, RESULT_VERSION,
};
use std::cell::Cell;

fn stroke(xy: &[(f32, f32)]) -> Stroke {
    Stroke {
        points: xy.iter().map(|&(x, y)| Point::new(x, y)).collect(),
    }
}
fn body(x: f32, y: f32) -> Stroke {
    stroke(&[(x, y), (x + 3., y + 10.), (x + 10., y + 8.)])
}

/// Reads one letter from the local stroke count and first x, so most
/// content changes give a different text. Counts calls.
#[derive(Default)]
struct Reader {
    calls: Cell<usize>,
}
impl Recognizer for Reader {
    fn languages(&self) -> &[String] {
        &[]
    }
    fn recognize(&self, ink: &Ink, _: &Options) -> Result<Recognition, Error> {
        self.calls.set(self.calls.get() + 1);
        let x = ink.strokes[0].points.first().map_or(0., |p| p.x);
        let ink: Vec<InkRange> = ink
            .strokes
            .iter()
            .enumerate()
            .map(|(i, s)| InkRange {
                stroke: i as u32,
                start: 0,
                end: s.points.len() as u32,
            })
            .collect();
        let code = (ink.len() * 7 + x as usize) % 26;
        let text = char::from(b'a' + code as u8).to_string();
        Ok(Recognition {
            version: RESULT_VERSION,
            language: "fr".into(),
            partial: false,
            model: Model {
                id: "test".into(),
                version: "1".into(),
            },
            candidates: vec![Candidate {
                text,
                score: 0.5,
                spans: vec![Span {
                    kind: SpanKind::Character,
                    chars: 0..1,
                    ink,
                }],
            }],
        })
    }
}

// Line 0: words [0 1] [2]. Line 1: words [3] [4]. Stroke 5 is a small
// detached mark between the lines, left unresolved.
fn page() -> (Ink, Vec<u64>) {
    let ink = Ink {
        strokes: vec![
            body(0., 0.),
            body(11., 0.),
            body(30., 0.),
            body(0., 30.),
            body(30., 30.),
            stroke(&[(60., 20.), (61., 21.)]),
        ],
    };
    (ink, vec![100, 101, 102, 103, 104, 105])
}

fn words(layout: &PageLayout) -> Vec<Vec<Vec<u32>>> {
    layout.lines.iter().map(|l| l.words.clone()).collect()
}

/// Batch reference: fresh analysis, the same overrides, one batch call per line.
fn batch(ink: &Ink, ids: &[u64], overrides: &[Override]) -> PageRecognition {
    let mut layout = analyze_page(ink, PageOptions::default()).unwrap();
    apply_overrides(&mut layout, ink, ids, overrides);
    recognize_layout(&Reader::default(), ink, &Options::default(), layout).unwrap()
}

fn check_partition(ink: &Ink, page: &PageLayout) {
    let mut all = page.unresolved.clone();
    for line in &page.lines {
        let mut w = line.words.concat();
        w.sort_unstable();
        assert_eq!(line.strokes, w);
        assert!(line.words.iter().all(|w| !w.is_empty() && w.is_sorted()));
        all.extend(w);
    }
    all.extend(page.math.concat());
    all.extend(page.drawings.concat());
    all.sort_unstable();
    assert_eq!(all, (0..ink.strokes.len() as u32).collect::<Vec<_>>());
}

struct Editor<'a> {
    page: PageRecognizer<'a>,
    model: &'a Reader,
    revision: u64,
}
impl Editor<'_> {
    /// Update, check the partition and batch equality, return the result
    /// and the number of lines read again.
    fn update(&mut self, ink: &Ink, ids: &[u64]) -> (PageRecognition, usize) {
        let before = self.model.calls.get();
        self.revision += 1;
        let got = self
            .page
            .update(self.revision, ink, ids, PageOptions::default())
            .unwrap();
        check_partition(ink, &got.layout);
        let active: Vec<_> = self.page.overrides().map(|(_, o)| o.clone()).collect();
        assert_eq!(got, batch(ink, ids, &active));
        (got, self.model.calls.get() - before)
    }
}

#[test]
fn analysis_without_overrides_is_unchanged() {
    let (ink, ids) = page();
    let plain = analyze_page(&ink, PageOptions::default()).unwrap();
    assert_eq!(
        words(&plain),
        [vec![vec![0, 1], vec![2]], vec![vec![3], vec![4]]]
    );
    assert_eq!(plain.unresolved, [5]);
    let mut same = plain.clone();
    apply_overrides(&mut same, &ink, &ids, &[]);
    assert_eq!(same, plain);
    // Dormant overrides (unknown IDs, non-text anchors) change nothing.
    apply_overrides(
        &mut same,
        &ink,
        &ids,
        &[
            Override::ToLine {
                stroke: 100,
                anchor: 999,
            },
            Override::ToWord {
                stroke: 101,
                anchor: 105,
            },
            Override::Merge { a: 100, b: 105 },
            Override::Split {
                strokes: vec![105, 998],
            },
            Override::Class {
                stroke: 100,
                class: StrokeClass::Text,
            },
            Override::ToLine {
                stroke: 100,
                anchor: 102,
            },
        ],
    );
    assert_eq!(same, plain);
}

#[test]
fn each_override_kind() {
    let (ink, ids) = page();
    let apply = |overrides: &[Override]| {
        let mut layout = analyze_page(&ink, PageOptions::default()).unwrap();
        apply_overrides(&mut layout, &ink, &ids, overrides);
        check_partition(&ink, &layout);
        layout
    };
    // Stroke to line: its own word, placed by left edge.
    let moved = apply(&[Override::ToLine {
        stroke: 101,
        anchor: 104,
    }]);
    assert_eq!(
        words(&moved),
        [vec![vec![0], vec![2]], vec![vec![3], vec![1], vec![4]]]
    );
    // Stroke to word across lines.
    let joined = apply(&[Override::ToWord {
        stroke: 104,
        anchor: 102,
    }]);
    assert_eq!(
        words(&joined),
        [vec![vec![0, 1], vec![2, 4]], vec![vec![3]]]
    );
    // Merge within a line and across lines; merging a word with itself is a no-op.
    let merged = apply(&[Override::Merge { a: 102, b: 100 }]);
    assert_eq!(
        words(&merged),
        [vec![vec![0, 1, 2]], vec![vec![3], vec![4]]]
    );
    let across = apply(&[
        Override::Merge { a: 103, b: 102 },
        Override::Merge { a: 100, b: 101 },
    ]);
    assert_eq!(
        words(&across),
        [vec![vec![0, 1]], vec![vec![2, 3], vec![4]]]
    );
    // Split: detach strokes into a new word of the first stroke's line.
    let split = apply(&[Override::Split { strokes: vec![101] }]);
    assert_eq!(
        words(&split),
        [vec![vec![0], vec![1], vec![2]], vec![vec![3], vec![4]]]
    );
    // Splitting a whole line into one word keeps it as one line.
    let whole = apply(&[Override::Split {
        strokes: vec![104, 103],
    }]);
    assert_eq!(words(&whole), [vec![vec![0, 1], vec![2]], vec![vec![3, 4]]]);
    // Class: drawing out of text, text out of the unresolved list.
    let drawn = apply(&[Override::Class {
        stroke: 102,
        class: StrokeClass::Drawing,
    }]);
    assert_eq!(words(&drawn), [vec![vec![0, 1]], vec![vec![3], vec![4]]]);
    assert_eq!(drawn.drawings, [vec![2]]);
    let text = apply(&[Override::Class {
        stroke: 105,
        class: StrokeClass::Text,
    }]);
    assert_eq!(text.lines.len(), 3);
    assert_eq!(text.lines[1].words, [vec![5]]);
    assert!(text.unresolved.is_empty());
    // Later overrides act on the result of earlier ones.
    let chain = apply(&[
        Override::Class {
            stroke: 105,
            class: StrokeClass::Text,
        },
        Override::ToWord {
            stroke: 105,
            anchor: 104,
        },
    ]);
    assert_eq!(
        words(&chain),
        [vec![vec![0, 1], vec![2]], vec![vec![3], vec![4, 5]]]
    );
    // A whole line can be emptied; empty words and lines disappear.
    let emptied = apply(&[
        Override::ToWord {
            stroke: 103,
            anchor: 100,
        },
        Override::ToWord {
            stroke: 104,
            anchor: 100,
        },
    ]);
    assert_eq!(words(&emptied), [vec![vec![0, 1, 3, 4], vec![2]]]);
    // An empty stroke stays unresolved.
    let mut blank = ink.clone();
    blank.strokes.push(stroke(&[]));
    let mut ids6 = ids.clone();
    ids6.push(106);
    let mut layout = analyze_page(&blank, PageOptions::default()).unwrap();
    apply_overrides(
        &mut layout,
        &blank,
        &ids6,
        &[Override::Class {
            stroke: 106,
            class: StrokeClass::Text,
        }],
    );
    assert_eq!(layout.unresolved, [5, 6]);
}

#[test]
fn overrides_survive_edits_and_only_changed_lines_are_read_again() {
    let model = Reader::default();
    let mut editor = Editor {
        page: PageRecognizer::new(&model, &Options::default()),
        model: &model,
        revision: 0,
    };
    let (mut ink, mut ids) = page();
    let (plain, read) = editor.update(&ink, &ids);
    assert_eq!(read, 2);

    // Merging words inside one line keeps its membership: nothing is read.
    let merge = editor.page.apply(Override::Merge { a: 100, b: 102 });
    let (merged, read) = editor.update(&ink, &ids);
    assert_eq!(read, 0);
    assert_eq!(merged.layout.lines[0].words, [vec![0, 1, 2]]);
    assert_eq!(merged.results, plain.results);

    // Moving a stroke to the other line reads exactly those two lines.
    let to_line = editor.page.apply(Override::ToLine {
        stroke: 101,
        anchor: 104,
    });
    let (moved, read) = editor.update(&ink, &ids);
    assert_eq!(read, 2);
    assert_eq!(
        words(&moved.layout),
        [vec![vec![0, 2]], vec![vec![3], vec![1], vec![4]]]
    );

    // An unrelated new line below: the overrides hold, one new read.
    ink.strokes.push(body(0., 60.));
    ids.push(106);
    let (grown, read) = editor.update(&ink, &ids);
    assert_eq!(read, 1);
    assert_eq!(grown.layout.lines[..2], moved.layout.lines[..]);
    assert_eq!(grown.results[..2], moved.results[..]);

    // Delete stroke 0: page ordinals shift but IDs still name the strokes.
    let (saved, saved_ids) = (ink.clone(), ids.clone());
    ink.strokes.remove(0);
    ids.remove(0);
    let (shifted, read) = editor.update(&ink, &ids);
    assert_eq!(read, 1);
    assert_eq!(
        words(&shifted.layout),
        [
            vec![vec![1]],
            vec![vec![2], vec![0], vec![3]],
            vec![vec![5]]
        ]
    );

    // Undo the deletion: the earlier partition and readings come back.
    let (undone, _) = editor.update(&saved, &saved_ids);
    assert_eq!(undone, grown);
    let (ink, ids) = (saved, saved_ids);

    // Undo the move, then the merge: each previous partition comes back.
    assert!(editor.page.remove(to_line).is_some());
    assert!(editor.page.remove(to_line).is_none());
    let (back, read) = editor.update(&ink, &ids);
    assert_eq!(read, 2);
    assert_eq!(back.layout.lines[..2], merged.layout.lines[..]);
    assert_eq!(back.results[..2], merged.results[..]);
    editor.page.remove(merge);
    let (plain_again, read) = editor.update(&ink, &ids);
    assert_eq!(read, 0);
    assert_eq!(
        plain_again.layout,
        analyze_page(&ink, PageOptions::default()).unwrap()
    );
    assert_eq!(plain_again.results[..2], plain.results[..]);

    // A dormant override applies once its stroke exists, and goes dormant
    // again when the stroke is deleted.
    editor.page.apply(Override::Class {
        stroke: 107,
        class: StrokeClass::Drawing,
    });
    let (same, read) = editor.update(&ink, &ids);
    assert_eq!((same.layout.clone(), read), (plain_again.layout.clone(), 0));
    let mut drawn = ink.clone();
    drawn.strokes.push(body(30., 60.));
    let drawn_ids = [&ids[..], &[107]].concat();
    let (with, read) = editor.update(&drawn, &drawn_ids);
    assert_eq!(read, 0);
    assert_eq!(with.layout.drawings, [vec![7]]);
    assert_eq!(with.results, same.results);
    let (without, _) = editor.update(&ink, &ids);
    assert_eq!(without.layout, same.layout);
    assert_eq!(editor.page.overrides().count(), 1);
}

#[test]
fn preview_reads_changed_lines_partially_and_keeps_the_cache() {
    let model = Reader::default();
    let mut editor = PageRecognizer::new(&model, &Options::default());
    let (mut ink, mut ids) = page();
    let first = editor
        .update(1, &ink, &ids, PageOptions::default())
        .unwrap();
    assert_eq!(model.calls.get(), 2);
    ink.strokes.push(body(0., 60.));
    ids.push(106);
    let preview = editor
        .preview(2, &ink, &ids, PageOptions::default())
        .unwrap();
    assert_eq!(model.calls.get(), 3);
    assert_eq!(preview.results[..2], first.results[..]);
    assert!(preview.results[2].partial);
    // A preview does not end the revision, and reads again when repeated.
    editor
        .preview(2, &ink, &ids, PageOptions::default())
        .unwrap();
    assert_eq!(model.calls.get(), 4);
    let last = editor
        .update(2, &ink, &ids, PageOptions::default())
        .unwrap();
    assert_eq!(model.calls.get(), 5);
    assert_eq!(last.layout, preview.layout);
    assert!(!last.results[2].partial);
    let mut partial = last.results[2].clone();
    partial.partial = true;
    assert_eq!(preview.results[2], partial);
    // Replies older than the last final revision are rejected.
    for stale in [1, 2] {
        assert!(editor
            .preview(stale, &ink, &ids, PageOptions::default())
            .is_err());
        assert!(editor
            .update(stale, &ink, &ids, PageOptions::default())
            .is_err());
    }
}
