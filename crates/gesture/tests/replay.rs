use inkcommons_cursive::{layout_french_hand, FrenchStyle};
use inkcommons_gesture::{
    compare_candidate,
    replay::{replay, Fit, Placement, Reading, Replay},
    Bar, FrenchHand, Kind, Settings,
};
use inkcommons_inkml::profile;
use inkcommons_recognizer::{v2, Candidate, Ink, Model, Recognition, SpanKind};
use FrenchHand::Ecole;

fn demo(text: &str, hand: FrenchHand) -> Replay {
    replay(
        Reading::Text(text),
        hand,
        7,
        &Settings::default(),
        Placement::default(),
        None,
    )
    .unwrap()
}

#[test]
fn preset_points_lifts_and_truth_links_agree_for_every_school_hand() {
    let text = "Ax île e\u{301}té";
    for hand in FrenchHand::ALL
        .into_iter()
        .filter(|h| h.school_features().is_some())
    {
        let d = demo(text, hand);
        assert_eq!(d, demo(text, hand));
        assert_eq!(
            d.points,
            layout_french_hand(text, 7, &hand.pen(), &FrenchStyle::default(), hand).unwrap()
        );
        assert!(d.points.windows(2).all(|w| w[0].time_ms < w[1].time_ms));
        assert!(d.report.is_none());
        let (doc, ann) = profile::read(&d.inkml).unwrap();
        assert_eq!(ann.truth.as_deref(), Some(text));
        assert_eq!(ann.hand.as_deref(), Some(hand.name()));
        assert_eq!(ann.seed, Some(7));
        assert!(ann.recognition.is_none());
        assert_eq!(
            doc.ink.strokes.len(),
            d.points.iter().filter(|p| p.pen_down == 0).count()
        );
        assert_eq!(d.characters.len(), text.chars().count());
        for (i, row) in d.characters.iter().enumerate() {
            assert_eq!(row.index as usize, i);
            assert_eq!(row.character, text.chars().nth(i).unwrap());
            let expected: Vec<_> = ann
                .truth_spans
                .iter()
                .filter(|s| s.chars.start == row.index)
                .flat_map(|s| &s.ink)
                .collect();
            assert_eq!(row.strokes.len(), expected.len());
            if row.character == ' ' || row.character == '\u{301}' {
                assert!(row.strokes.is_empty());
            }
            for (j, cue) in row.strokes.iter().enumerate() {
                assert_eq!(cue.number, j + 1);
                assert_eq!(&cue.model, expected[j]);
                let range = cue.model;
                let path = &doc.ink.strokes[range.stroke as usize].points;
                let start = path[range.start as usize];
                assert!((cue.start[0] - f64::from(start.x)).abs() < 1e-5);
                assert!((cue.start[1] - f64::from(start.y)).abs() < 1e-5);
                assert!(start.t.is_some() && start.pressure.is_some());
                assert_ne!(cue.arrow_to.unwrap(), cue.start);
            }
        }
    }
}

#[test]
fn delayed_marks_keep_their_owners_and_joined_bodies_share_a_trace() {
    for (hand, timing) in [
        (Ecole, "word"),
        (FrenchHand::Eduscol2013B, "word"),
        (FrenchHand::Traditionnelle, "lift"),
    ] {
        let d = demo("été", hand);
        for row in d.characters {
            let [body, mark] = &row.strokes[..] else {
                panic!("expected body and mark")
            };
            assert_eq!(body.model.stroke, 0);
            assert_eq!(body.mark_timing, None);
            assert_eq!(mark.model.stroke, row.index + 1);
            assert_eq!(mark.mark_timing, Some(timing));
            if row.character == 't' {
                assert!(mark.arrow_to.unwrap()[0] > mark.start[0]);
            }
        }
    }
}

fn captured() -> (Recognition, Ink) {
    let (doc, ann) = profile::read(&demo("t", Ecole).inkml).unwrap();
    let mut ink = doc.ink;
    ink.strokes[1].points.reverse();
    for p in ink.strokes.iter_mut().flat_map(|s| &mut s.points) {
        p.x = 50. + 20. * (p.x - 0.1 * p.y);
        p.y = 25. + 20. * p.y;
    }
    (
        Recognition {
            version: 1,
            partial: false,
            language: "fr".into(),
            model: Model {
                id: "synthetic".into(),
                version: "1".into(),
            },
            candidates: vec![
                Candidate {
                    text: "l".into(),
                    score: 0.6,
                    spans: vec![],
                },
                Candidate {
                    text: "t".into(),
                    score: 0.4,
                    spans: ann.truth_spans,
                },
            ],
        },
        ink,
    )
}

#[test]
fn v1_pairs_only_on_request_and_fits_after_comparison() {
    let (result, ink) = captured();
    let plain = replay(
        Reading::V1(&result, 1),
        Ecole,
        7,
        &Settings::default(),
        Placement::default(),
        None,
    )
    .unwrap();
    assert!(plain.report.is_none());
    assert_eq!(plain.characters[0].source_spans, [0]);
    assert_eq!(plain.spans[0].ink, result.candidates[1].spans[0].ink);
    // The default automatic crossbar accepts the reversed bar.
    let lenient = compare_candidate(&ink, &result.candidates[1], Ecole, 7, &Settings::default());
    assert!(lenient.unwrap().characters[0].findings.is_empty());
    let mut strict = Settings::default();
    strict.writer.crossbar = Some(Bar::LeftToRight);
    let fit = Placement {
        fit: Fit::Ink,
        ..Default::default()
    };
    let paired = replay(Reading::V1(&result, 1), Ecole, 7, &strict, fit, Some(&ink)).unwrap();
    let report = paired.report.unwrap();
    assert_eq!(
        report,
        compare_candidate(&ink, &result.candidates[1], Ecole, 7, &strict).unwrap()
    );
    assert_eq!(report.characters[0].findings[0].kind, Kind::StrokeDirection);
    assert_eq!(
        report.characters[0].model,
        paired.characters[0]
            .strokes
            .iter()
            .map(|s| s.model)
            .collect::<Vec<_>>()
    );
    assert!((report.scale.unwrap() - 20.).abs() < 0.001);
    assert!((report.slant_delta.unwrap() - 0.1).abs() < 0.001);
    let (doc, ann) = profile::read(&paired.inkml).unwrap();
    assert_eq!(ann.language.as_deref(), Some("fr"));
    let (x, y, _, _) = ink.bounds().unwrap();
    let (u, v, _, _) = doc.ink.bounds().unwrap();
    assert!((x - u).abs() < 1e-4 && (y - v).abs() < 1e-4);
}

#[test]
fn v2_keeps_original_polygons_and_never_treats_pixels_as_captured_ink() {
    let (v1, ink) = captured();
    let mut result = v2::Recognition::try_from(v1).unwrap();
    result.image = Some(v2::ImageSource {
        id: "card".into(),
        revision: "a".into(),
        width: 100,
        height: 200,
        orientation: 90,
    });
    result.candidates[1].spans[0].regions.push(v2::Region {
        polygon: vec![[10, 20], [90, 20], [90, 120], [10, 120]],
    });
    let fit = Placement {
        fit: Fit::Regions,
        slant_delta: Some(0.2),
        ..Default::default()
    };
    let run = |r: &v2::Recognition| {
        replay(
            Reading::V2(r, 1),
            Ecole,
            7,
            &Settings::default(),
            fit,
            Some(&ink),
        )
    };
    assert!(run(&result).unwrap().report.is_some());
    result.candidates[1].spans[0].ink.clear();
    let photo = run(&result).unwrap();
    assert_eq!(photo.image, result.image);
    assert_eq!(photo.spans, result.candidates[1].spans);
    assert_eq!(photo.characters[0].source_spans, [0]);
    assert!(photo.report.is_none());
    let (x, y, u, v) = profile::read(&photo.inkml).unwrap().0.ink.bounds().unwrap();
    assert_eq!((x, y), (80., 10.));
    assert!(u <= 180. && v <= 90.);
    result.candidates[1].spans[0].kind = SpanKind::Word;
    assert!(run(&result).unwrap().characters[0].source_spans.is_empty());
    result.candidates[1].spans[0].regions[0].polygon[0][0] = 101;
    assert!(run(&result).is_err());
}

#[test]
fn reject_partial_missing_out_of_bounds_and_invalid_placement() {
    let (mut result, ink) = captured();
    let run = |r: &Recognition, i| {
        replay(
            Reading::V1(r, i),
            Ecole,
            7,
            &Settings::default(),
            Placement::default(),
            Some(&ink),
        )
    };
    assert!(run(&result, 2).is_err());
    result.partial = true;
    assert!(run(&result, 1).is_err());
    result.partial = false;
    result.candidates[1].spans[0].ink[0].stroke = 99;
    assert!(run(&result, 1).is_err());
    for scale in [0., -1., f64::INFINITY, f64::NAN] {
        let bad = Placement {
            scale: Some(scale),
            ..Default::default()
        };
        assert!(replay(
            Reading::Text("t"),
            Ecole,
            7,
            &Settings::default(),
            bad,
            None
        )
        .is_err());
    }
}
