use inkcommons_cursive::{export_inkml, layout_french_hand, FrenchStyle, PenPoint};
use inkcommons_gesture::{
    compare, compare_candidate, FrenchHand, Kind, Report, Severity, Status, REPORT_VERSION,
};
use inkcommons_inkml::profile;
use inkcommons_recognizer::{Candidate, Ink, Point, SpanKind, Stroke};
use FrenchHand::Ecole;

const SEED: u64 = 7;

fn sample(text: &str, hand: FrenchHand, edit: impl FnOnce(&mut Vec<PenPoint>)) -> (Ink, Candidate) {
    let mut points =
        layout_french_hand(text, SEED, &hand.pen(), &FrenchStyle::default(), hand).unwrap();
    edit(&mut points);
    for (i, p) in points.iter_mut().enumerate() {
        p.time_ms = i as f64;
    }
    let xml = export_inkml(text, &points, hand.name(), SEED, "fr").unwrap();
    let (doc, profile) = profile::read(&xml).unwrap();
    (
        doc.ink,
        Candidate {
            text: text.into(),
            score: 1.,
            spans: profile.truth_spans,
        },
    )
}

fn edited(text: &str, edit: impl FnOnce(&mut Vec<PenPoint>)) -> Report {
    let (ink, c) = sample(text, Ecole, edit);
    compare_candidate(&ink, &c, Ecole, SEED).unwrap()
}

fn kinds(report: &Report) -> Vec<(u32, Kind)> {
    report
        .characters
        .iter()
        .flat_map(|c| c.findings.iter().map(|f| (c.index, f.kind)))
        .collect()
}

#[test]
fn same_hand_is_quiet_for_every_preset_after_scaling_and_translation() {
    let text = "Ici e\u{301}té, Hello world!";
    for hand in FrenchHand::ALL {
        let (ink, c) = sample(text, hand, |p| {
            for q in p {
                q.x = 100. + 24. * q.x;
                q.y = -7. + 24. * q.y;
            }
        });
        let saved = ink.clone();
        let r = compare_candidate(&ink, &c, hand, SEED).unwrap();
        assert_eq!(ink, saved);
        assert_eq!(r, compare(&ink, text, &c.spans, hand, SEED).unwrap());
        assert_eq!(r.version, REPORT_VERSION);
        assert_eq!(r.hand, hand.name());
        assert_eq!(r.text, text);
        assert!((r.scale.unwrap() - 24.).abs() < 0.001);
        assert!(kinds(&r).is_empty(), "{hand:?} {:?}", kinds(&r));
        assert_eq!(r.characters.len(), text.chars().count());
        for row in &r.characters {
            assert_eq!(row.source, row.model);
            if row.character == ' ' || row.character == '\u{301}' {
                assert_eq!(row.status, Status::NoModelInk);
            } else {
                assert_eq!(row.status, Status::Compared);
                assert!(row.shape_distance.unwrap() < 0.001);
            }
        }
        // The decomposed accent belongs to the e, the acute on é to é.
        assert_eq!(r.characters[4].model.len(), 2);
        assert_eq!(r.characters[7].model.len(), 2);
    }
}

#[test]
fn reversed_bar_is_localized_without_an_order_or_shape_penalty() {
    let r = edited("t", |p| {
        let i = p.iter().rposition(|q| q.pen_down == 0).unwrap();
        p[i..].reverse();
        p[i].pen_down = 0;
        p.last_mut().unwrap().pen_down = 1;
    });
    assert_eq!(kinds(&r), [(0, Kind::StrokeDirection)]);
    let row = &r.characters[0];
    assert_eq!(row.findings[0].stroke, Some(1));
    assert_eq!(row.findings[0].severity, Severity::Major);
    assert!(row.matches[1].reversed);
    assert!(row.shape_distance.unwrap() < 0.001);
}

#[test]
fn swapped_body_and_dot_only_change_order() {
    let r = edited("i", |p| {
        let i = p.iter().rposition(|q| q.pen_down == 0).unwrap();
        p.rotate_left(i);
    });
    assert_eq!(kinds(&r), [(0, Kind::StrokeOrder)]);
    let row = &r.characters[0];
    assert_eq!(row.matches[0].model_stroke, 1);
    assert_eq!(row.matches[1].model_stroke, 0);
}

#[test]
fn split_stroke_differs_from_missing_mark() {
    let r = edited("l", |p| {
        let i = p.len() / 2;
        p[i].pen_down = 0;
    });
    assert_eq!(kinds(&r), [(0, Kind::StrokeCount), (0, Kind::ExtraLift)]);
    assert_eq!(r.characters[0].findings[1].stroke, Some(1));
    let r = edited("i", |p| {
        p.truncate(p.iter().rposition(|q| q.pen_down == 0).unwrap())
    });
    assert_eq!(kinds(&r), [(0, Kind::StrokeCount)]);
}

#[test]
fn short_ascender_is_measured_relative_to_the_x_height() {
    let r = edited("al", |p| {
        for q in p.iter_mut().filter(|q| q.letter == 1) {
            q.y *= 0.5;
        }
    });
    assert!(kinds(&r).contains(&(1, Kind::Proportions)));
    assert!(r.characters[0].findings.is_empty());
    assert!((r.characters[1].height_ratio.unwrap() - 0.5).abs() < 0.001);
}

#[test]
fn line_shear_is_reported_but_removed_from_shape() {
    let r = edited("lit", |p| {
        for q in p {
            q.x -= 0.3 * q.y;
        }
    });
    assert!((r.slant_delta.unwrap() - 0.3).abs() < 0.001);
    for row in &r.characters {
        assert_eq!(row.findings.len(), 1);
        assert_eq!(row.findings[0].kind, Kind::Slant);
        assert_eq!(row.findings[0].severity, Severity::Minor);
        assert!(row.shape_distance.unwrap() < 0.001);
    }
}

#[test]
fn distorted_path_has_a_shape_penalty_even_with_unchanged_endpoints() {
    let r = edited("lee", |p| {
        for q in p.iter_mut().filter(|q| q.letter == 0 && q.y < -0.5) {
            q.x += 0.5;
        }
    });
    assert!(kinds(&r).contains(&(0, Kind::Shape)));
    assert!(r.characters[0].shape_distance.unwrap() > 0.18);
    assert!(r.characters[1..].iter().all(|c| c.findings.is_empty()));
}

#[test]
fn capture_order_comes_from_page_ordinals_and_ranges_are_unioned() {
    let (mut ink, mut c) = sample("ité", Ecole, |_| {});
    ink.strokes.insert(0, Stroke::default());
    for s in &mut c.spans {
        s.ink.reverse();
        for r in &mut s.ink {
            r.stroke += 1;
        }
    }
    let mut word = c.spans[0].clone();
    word.kind = SpanKind::Word;
    word.chars = 0..3;
    c.spans.push(word);
    let mut first = c.spans[0].clone();
    first.ink.last_mut().unwrap().end = 10;
    c.spans[0].ink.last_mut().unwrap().start = 9;
    c.spans.push(first);
    c.spans.reverse();
    let r = compare_candidate(&ink, &c, Ecole, SEED).unwrap();
    assert!(kinds(&r).is_empty());
    for row in &r.characters {
        assert_eq!(row.source.len(), 2);
        assert_eq!(row.source[0].stroke, 1);
        for (a, b) in row.source.iter().zip(&row.model) {
            assert_eq!(a.stroke, b.stroke + 1);
            assert_eq!((a.start, a.end), (b.start, b.end));
        }
    }
}

#[test]
fn sparse_and_fragmented_alignments_abstain_without_inventing_lifts() {
    let (ink, mut c) = sample("abc", Ecole, |_| {});
    let mut tail = c.spans[0].ink[0];
    tail.start = 20;
    c.spans[0].ink[0].end = 10;
    c.spans[0].ink.push(tail);
    let b = &mut c.spans[1].ink[0];
    b.end = b.start + 1;
    c.spans.pop();
    let r = compare_candidate(&ink, &c, Ecole, SEED).unwrap();
    assert!(kinds(&r).is_empty());
    assert_eq!(r.characters[0].status, Status::Fragmented);
    assert_eq!(r.characters[1].status, Status::InsufficientInk);
    assert_eq!(r.characters[2].status, Status::Unaligned);
    assert_eq!(r.scale, None);
}

#[test]
fn rejects_bad_links_nonfinite_coordinates_and_unsupported_layouts() {
    let (mut ink, mut c) = sample("a", Ecole, |_| {});
    for text in ["", " ", "あ", &"a".repeat(129)] {
        assert!(compare(&ink, text, &[], Ecole, SEED).is_err());
    }
    ink.strokes[0].points[0] = Point::new(f32::NAN, 0.);
    assert!(compare_candidate(&ink, &c, Ecole, SEED).is_err());
    ink.strokes[0].points[0] = Point::new(0., 0.);
    c.spans[0].ink[0].end += 1;
    assert!(compare_candidate(&ink, &c, Ecole, SEED).is_err());
}

#[cfg(feature = "serde")]
#[test]
fn json_keeps_full_seed_ranges_and_findings() {
    let (ink, c) = sample("i", Ecole, |p| {
        p.truncate(p.iter().rposition(|q| q.pen_down == 0).unwrap())
    });
    let report = compare_candidate(&ink, &c, Ecole, u64::MAX).unwrap();
    let v = serde_json::to_value(report).unwrap();
    assert_eq!(v["version"], 1);
    assert_eq!(v["seed"], u64::MAX.to_string());
    let row = &v["characters"][0];
    assert_eq!(row["source"][0]["end"], ink.strokes[0].points.len());
    assert_eq!(row["status"], "compared");
    assert_eq!(row["findings"][0]["kind"], "strokeCount");
    assert_eq!(row["findings"][0]["severity"], "major");
    assert!(row["shapeDistance"].is_null());
}

#[test]
fn ctc_blanks_can_leave_only_a_fragment_despite_correct_text() {
    use inkcommons_recognizer::{
        decode::{Alphabet, Decoder},
        Model,
    };
    let (ink, _) = sample("l", Ecole, |_| {});
    let alphabet = Alphabet::from_bytes(b"l\n<blank>").unwrap();
    let decoder = Decoder {
        alphabet: &alphabet,
        model: &Model {
            id: "test".into(),
            version: "1".into(),
        },
        language: "fr",
    };
    let end = ink.strokes[0].points.len() as u32 - 1;
    let map = [[0, 0], [0, 20], [0, 30], [0, end]];
    for (edge, expected) in [
        ([0., -10.], Status::Compared),
        ([-10., 0.], Status::PartialTrace),
    ] {
        let scores = [edge, [0., -10.], [0., -10.], edge];
        let result = decoder.greedy(scores.as_flattened(), &map, &ink).unwrap();
        let candidate = result.best().unwrap();
        assert_eq!(candidate.text, "l");
        let report = compare_candidate(&ink, candidate, Ecole, SEED).unwrap();
        assert_eq!(report.characters[0].status, expected);
        assert!(kinds(&report).is_empty());
    }
}

#[test]
fn continuous_t_bar_is_a_missing_lift() {
    let r = edited("t", |p| {
        let i = p.iter().rposition(|q| q.pen_down == 0).unwrap();
        p[i].pen_down = 1;
    });
    assert_eq!(kinds(&r), [(0, Kind::StrokeCount), (0, Kind::MissingLift)]);
    assert_eq!(r.characters[0].findings[1].stroke, Some(0));
}

#[test]
fn school_hands_tolerate_a_different_seed_and_sampling_density() {
    for hand in FrenchHand::ALL
        .into_iter()
        .filter(|h| h.school_features().is_some())
    {
        let (ink, c) = sample("lune et vélo", hand, |points| {
            let mut sparse = Vec::new();
            for run in points.chunk_by(|a, b| b.pen_down != 0 && a.letter == b.letter) {
                for (i, p) in run.iter().enumerate() {
                    if i % 4 == 0 || i + 1 == run.len() {
                        sparse.push(*p);
                    }
                }
            }
            *points = sparse;
        });
        let r = compare_candidate(&ink, &c, hand, 42).unwrap();
        assert_eq!(
            r.characters
                .iter()
                .filter(|c| c.status == Status::Compared)
                .count(),
            10
        );
        assert!(kinds(&r).is_empty(), "{hand:?} {:?}", kinds(&r));
    }
}
