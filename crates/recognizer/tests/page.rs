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
    assert_eq!(page.lines[0].words, [vec![2], vec![1]]);
    assert_eq!(page.lines[0].strokes, [1, 2]);
    assert_eq!(page.lines[1].strokes, [0]);
    assert_eq!(page.unresolved, [3, 4]);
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
