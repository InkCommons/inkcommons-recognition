use inkcommons_recognizer::page::{
    analyze_page, recognize_page, PageLayout, PageOptions, PageRecognizer, Ruling,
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

fn layout(ink: &Ink) -> PageLayout {
    analyze_page(ink, PageOptions::default()).unwrap()
}

fn check_partition(ink: &Ink, page: &PageLayout) {
    let mut ids = page.unresolved.clone();
    for line in &page.lines {
        let mut words = line.words.concat();
        words.sort_unstable();
        assert_eq!(line.strokes, words);
        ids.extend(words);
    }
    ids.extend(page.math.concat());
    ids.extend(page.drawings.concat());
    ids.sort_unstable();
    assert_eq!(ids, (0..ink.strokes.len() as u32).collect::<Vec<_>>());
}

#[test]
fn no_loss_or_unbounded_search_on_degenerate_input() {
    assert_eq!(layout(&Ink::default()), PageLayout::default());
    let mut ink = Ink {
        strokes: vec![
            stroke(&[]),
            stroke(&[(0., 0.)]),
            stroke(&[(0., 1.), (20., 1.)]),
        ],
    };
    assert_eq!(layout(&ink).unresolved, [0, 1, 2]);
    ink.strokes.extend(vec![body(0., 0.); 100]);
    ink.strokes.push(stroke(&[(-f32::MAX, 0.), (f32::MAX, 1.)]));
    let page = layout(&ink);
    assert!(page.overflow);
    check_partition(&ink, &page);
    assert_eq!(page, layout(&ink));
    ink.strokes.push(stroke(&[(f32::NAN, 0.)]));
    assert!(analyze_page(&ink, PageOptions::default()).is_err());
}

#[test]
fn order_and_conflicting_hosts() {
    let ink = Ink {
        strokes: vec![
            body(0., 30.),
            body(13., 0.),
            body(0., 0.),
            stroke(&[(11.5, -4.)]),
            stroke(&[(11., 10.)]),
        ],
    };
    let page = layout(&ink);
    // The dot above both words is a tie. The dot on the baseline right
    // after the left word is its full stop, not a dot of either word (#322).
    assert_eq!(page.lines[0].words, [vec![2, 4], vec![1]]);
    assert_eq!(page.lines[0].strokes, [1, 2, 4]);
    assert_eq!(page.lines[1].strokes, [0]);
    assert_eq!(page.unresolved, [3]);
    check_partition(&ink, &page);
}

#[test]
fn major_baselines_help_drift_and_allow_skipped_rows_and_margin_notes() {
    let ink = Ink {
        strokes: vec![body(0., 0.), body(40., 8.), body(-70., 30.), body(1., 60.)],
    };
    let mut rule = Ruling {
        origin: [5., 10.],
        slope: 0.2,
        spacing: 20.,
    };
    let ruled = |rule| {
        analyze_page(
            &ink,
            PageOptions {
                ruling: Some(rule),
                ..Default::default()
            },
        )
        .unwrap()
    };
    let unruled = layout(&ink);
    assert_eq!(unruled.lines.len(), 4);
    for spacing in [10., 20., 30.] {
        rule.spacing = spacing;
        let page = ruled(rule);
        assert_eq!(page.lines.len(), 3);
        assert_eq!(page.lines[0].strokes, [0, 1]);
        check_partition(&ink, &page);
    }
    for spacing in [0., -1., f32::NAN, 0.1, 10000.] {
        rule.spacing = spacing;
        assert_eq!(ruled(rule), unruled);
    }
    rule.spacing = 20.;
    rule.origin[1] += 8.;
    assert_eq!(ruled(rule), unruled);
}

// Deliberately cover every sample, even the dot. CTC may leave it blank.
#[derive(Default)]
struct Reader {
    calls: Cell<usize>,
    bad: bool,
}
impl Recognizer for Reader {
    fn languages(&self) -> &[String] {
        &[]
    }
    fn recognize(&self, ink: &Ink, _: &Options) -> Result<Recognition, Error> {
        self.calls.set(self.calls.get() + 1);
        let ranges = ink
            .strokes
            .iter()
            .enumerate()
            .map(|(i, s)| InkRange {
                stroke: i as u32,
                start: 0,
                end: s.points.len() as u32 + u32::from(self.bad),
            })
            .collect();
        let candidate = Candidate {
            text: "é".into(),
            score: 0.5,
            spans: vec![Span {
                kind: SpanKind::Character,
                chars: 0..1,
                ink: ranges,
            }],
        };
        Ok(Recognition {
            version: RESULT_VERSION,
            language: "fr".into(),
            partial: false,
            model: Model {
                id: "test".into(),
                version: "1".into(),
            },
            candidates: vec![candidate; 2],
        })
    }
}

#[test]
fn late_mark_after_commit_reassignment_undo_and_shifted_ordinals() {
    let model = Reader::default();
    let mut editor = PageRecognizer::new(&model, &Options::default());
    let mut ink = Ink {
        strokes: vec![body(0., 0.), body(18., 0.), body(0., 30.)],
    };
    let mut edit = |rev, ink: &Ink, ids: &[u64], calls| {
        let result = editor
            .update(rev, ink, ids, PageOptions::default())
            .unwrap();
        assert_eq!(model.calls.get(), calls);
        let fresh = recognize_page(
            &Reader::default(),
            ink,
            &Options::default(),
            PageOptions::default(),
        )
        .unwrap();
        assert_eq!(result, fresh);
        result
    };
    let before = edit(0, &ink, &[10, 11, 12], 2);
    ink.strokes.push(stroke(&[(4., -4.)]));
    let saved = ink.clone();
    let dotted = edit(1, &ink, &[10, 11, 12, 13], 3);
    assert_eq!(ink, saved);
    assert_eq!(dotted.layout.lines[0].strokes, [0, 1, 3]);
    assert_eq!(dotted.layout.lines[0].words, [vec![0, 3], vec![1]]);
    assert_eq!(dotted.layout.lines[1].strokes, [2]);
    for c in &dotted.results[0].candidates {
        assert_eq!(
            c.spans[0].ink[2],
            InkRange {
                stroke: 3,
                start: 0,
                end: 1
            }
        );
    }
    ink.strokes.pop();
    assert_eq!(edit(2, &ink, &[10, 11, 12], 4), before);
    ink.strokes.push(stroke(&[(3., 27.), (5., 25.)]));
    let b = edit(3, &ink, &[10, 11, 12, 14], 5);
    assert_eq!(b.layout.lines[1].strokes, [2, 3]);
    ink.strokes[3] = stroke(&[(3., -3.), (5., -5.)]);
    let a = edit(4, &ink, &[10, 11, 12, 14], 7);
    assert_eq!(a.layout, dotted.layout);
    ink.strokes[3].points[0].x += 0.1;
    edit(5, &ink, &[10, 11, 12, 14], 8);
    ink.strokes.remove(0);
    edit(6, &ink, &[11, 12, 14], 9);
    assert!(editor
        .update(5, &ink, &[11, 12, 14], PageOptions::default())
        .is_err());
    assert!(editor
        .update(7, &ink, &[11, 11, 14], PageOptions::default())
        .is_err());
    let bad = Reader {
        bad: true,
        ..Default::default()
    };
    assert!(recognize_page(&bad, &ink, &Options::default(), PageOptions::default()).is_err());
}

// Both rows contain a seed. The tall k makes the lower row nearly as
// high as the operator. Write it before continuing on the main row.
fn operator_row() -> Vec<Stroke> {
    vec![
        stroke(&[(0., -1.), (13., -1.), (4., 5.), (13., 12.), (0., 12.)]),
        stroke(&[(-6., 13.), (-4., 25.), (-1., 23.)]),
        stroke(&[(2., 19.), (6., 19.)]),
        stroke(&[(2., 21.), (6., 21.)]),
        stroke(&[(10., 14.), (10., 24.)]),
        body(19., 0.),
        stroke(&[(34., 3.), (41., 3.)]),
        stroke(&[(34., 6.), (41., 6.)]),
        body(45., 0.),
        body(58., 0.),
    ]
}

#[test]
fn lower_relation_between_operator_and_continuation() {
    let ink = Ink {
        strokes: operator_row(),
    };
    let page = layout(&ink);
    check_partition(&ink, &page);
    if cfg!(feature = "math-operator-limits") {
        assert_eq!(page.math, [(0..10).collect::<Vec<_>>()]);
    } else {
        assert_eq!(page.math, [vec![0, 5, 6, 7, 8, 9], vec![1, 2, 3, 4]]);
    }
}

#[test]
fn a_separate_equation_is_not_a_lower_limit() {
    for case in 0..5 {
        let mut strokes = operator_row();
        match case {
            0 => strokes[1..].rotate_left(4), // Written after the main row.
            1 => {
                for s in &mut strokes[1..5] {
                    for p in &mut s.points {
                        p.y += 15.;
                    }
                }
            }
            2 => strokes[0] = body(0., 0.), // Ordinary letter.
            3 => {
                for s in &mut strokes[5..] {
                    for p in &mut s.points {
                        p.x -= 78.;
                    }
                }
            }
            _ => strokes[1].points[1].y = 28., // Taller than the operator.
        }
        let ink = Ink { strokes };
        let page = layout(&ink);
        check_partition(&ink, &page);
        assert_eq!(page.math.len(), 2, "case {case}");
    }
}

// A short cursive function and its dot. Its arrow and final digit are
// close enough to the main row, but the left operand can be stranded.
fn dotted_function() -> Vec<Stroke> {
    vec![
        stroke(&[
            (0., 20.),
            (6., 0.),
            (4., 19.),
            (11., 9.),
            (12., 20.),
            (20., 9.),
            (21., 20.),
            (26., 9.),
            (32., 19.),
        ]),
        stroke(&[(12., 5.)]),
        stroke(&[(1., 29.), (5., 34.), (8., 29.)]),
        stroke(&[(11., 31.), (19., 31.), (16., 29.)]),
        stroke(&[(19., 31.), (16., 33.)]),
        stroke(&[(23., 23.), (27., 34.), (29., 25.)]),
        body(36., 5.),
        stroke(&[(50., 8.), (57., 8.)]),
        stroke(&[(50., 11.), (57., 11.)]),
        body(61., 5.),
        body(76., 5.),
        body(89., 5.),
    ]
}

#[test]
fn a_dotted_function_needs_a_lower_arrow_and_continuation() {
    for case in 0..5 {
        let mut strokes = dotted_function();
        match case {
            0 => {}
            1 => strokes[1] = stroke(&[]),
            2 => strokes[4] = stroke(&[(19., 31.), (19.1, 31.)]),
            3 => strokes[4] = stroke(&[(18., 31.), (18., 35.)]),
            _ => strokes[2..].rotate_left(4),
        }
        let ink = Ink { strokes };
        let page = layout(&ink);
        check_partition(&ink, &page);
        let x = if case == 4 { 8 } else { 2 };
        assert_eq!(
            page.math.iter().any(|r| r.contains(&x) && r.contains(&0)),
            case == 0 && cfg!(feature = "math-operator-limits"),
            "case {case}"
        );
    }
}

#[cfg(feature = "math-coordinate-pair")]
mod coordinates {
    use super::*;

    fn pair() -> Ink {
        // A(-1,1) with a separate crossbar.
        Ink {
            strokes: vec![
                stroke(&[(0., 10.), (4., 0.), (8., 10.)]),
                stroke(&[(2., 6.), (6., 6.)]),
                stroke(&[(14., -2.), (11., 2.), (11., 8.), (14., 12.)]),
                stroke(&[(17., 5.), (23., 5.)]),
                stroke(&[(25., 3.), (28., 0.), (28., 10.)]),
                stroke(&[(32., 9.), (31., 12.)]),
                stroke(&[(36., 3.), (39., 0.), (39., 10.)]),
                stroke(&[(43., -2.), (46., 2.), (46., 8.), (43., 12.)]),
            ],
        }
    }

    #[test]
    fn a_delayed_hook_requires_the_replay_option() {
        let mut ink = pair();
        ink.strokes.remove(5);
        ink.strokes
            .push(stroke(&[(32., 10.), (33., 9.), (31., 12.)]));
        for signed in [true, false] {
            if !signed {
                ink.strokes.remove(3);
            }
            let page = layout(&ink);
            check_partition(&ink, &page);
            if cfg!(feature = "math-late-comma") {
                assert_eq!(
                    page.math,
                    [(0..ink.strokes.len() as u32).collect::<Vec<_>>()]
                );
            } else {
                assert!(page.math.is_empty());
            }
            // A pen flourish may cross between samples or touch midway.
            for mark in [
                stroke(&[(29., 10.), (27., 9.), (28.5, 12.)]),
                stroke(&[(30., 10.), (28., 9.), (29., 12.)]),
            ] {
                let mut contact = ink.clone();
                *contact.strokes.last_mut().unwrap() = mark;
                let page = layout(&contact);
                check_partition(&contact, &page);
                assert!(page.math.is_empty());
            }
        }
        for bad in [
            // The apparent separator starts exactly at the tip of the first digit.
            stroke(&[(28., 10.), (29., 9.), (27., 12.)]),
            stroke(&[(32., 10.), (32.05, 10.1)]),
            stroke(&[(32., 4.), (33., 3.), (31., 6.)]),
            stroke(&[(31., 12.), (33., 9.), (32., 10.)]),
            stroke(&[(46., 10.), (47., 9.), (45., 12.)]),
        ] {
            *ink.strokes.last_mut().unwrap() = bad;
            let page = layout(&ink);
            check_partition(&ink, &page);
            assert!(page.math.is_empty());
        }
    }

    #[test]
    fn labelled_pair_keeps_both_parts_of_the_label_and_the_comma() {
        let ink = pair();
        let page = layout(&ink);
        check_partition(&ink, &page);
        assert_eq!(page.math, [(0..8).collect::<Vec<_>>()]);
    }

    #[test]
    fn parentheses_require_a_label_low_separator_and_aligned_entries() {
        for index in [0, 2, 4, 5, 6, 7] {
            let mut ink = pair();
            ink.strokes.remove(index);
            let page = layout(&ink);
            check_partition(&ink, &page);
            assert!(page.math.is_empty(), "missing stroke {index}");
        }
        let mut ink = pair();
        ink.strokes[5] = stroke(&[(32., 3.), (31., 6.)]);
        assert!(layout(&ink).math.is_empty());
    }

    #[test]
    fn reversed_fences_and_slanted_ink_keep_the_same_ordinals() {
        let mut ink = pair();
        for index in [2, 7] {
            ink.strokes[index].points.reverse();
        }
        for p in ink.strokes.iter_mut().flat_map(|s| &mut s.points) {
            p.x = (p.x - 0.5 * p.y) * 3. + 200.;
            p.y = p.y * 3. - 80.;
        }
        let page = layout(&ink);
        check_partition(&ink, &page);
        assert_eq!(page.math, [(0..8).collect::<Vec<_>>()]);
    }

    #[test]
    fn no_cursive_word_as_label_or_extra_prose_in_the_region() {
        let word = stroke(&[(-36., 10.), (-25., 0.), (-15., 10.), (-6., 0.)]);
        let mut ink = pair();
        ink.strokes.insert(0, word);
        let page = layout(&ink);
        check_partition(&ink, &page);
        assert_eq!(page.math, [(1..9).collect::<Vec<_>>()]);
        ink.strokes.drain(1..3);
        assert!(layout(&ink).math.is_empty());
    }

    #[cfg(feature = "math-coordinate-order")]
    #[test]
    fn delayed_pair_keeps_capture_order_and_rejects_misplaced_marks() {
        for order in [
            [0, 1, 3, 4, 5, 6, 2, 7],
            [0, 1, 4, 6, 2, 3, 5, 7],
            [2, 3, 4, 5, 6, 7, 0, 1],
        ] {
            let mut original = pair();
            original.strokes[5] = stroke(&[(32., 10.), (33., 9.), (31., 12.)]);
            let reordered = |ink: &Ink| Ink {
                strokes: order.iter().map(|&i| ink.strokes[i].clone()).collect(),
            };
            let ink = reordered(&original);
            let page = layout(&ink);
            check_partition(&ink, &page);
            assert_eq!(page.math, [(0..8).collect::<Vec<_>>()], "{order:?}");
            original.strokes[5] = stroke(&[(29., 10.), (27., 9.), (28.5, 12.)]);
            assert!(layout(&reordered(&original)).math.is_empty());
            original.strokes[5] = stroke(&[(32., 3.), (33., 2.), (31., 5.)]);
            assert!(layout(&reordered(&original)).math.is_empty());
        }
    }
}
