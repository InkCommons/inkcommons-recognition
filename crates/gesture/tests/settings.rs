//! Writer and mark settings: defaults, replay and accepted variants.
use inkcommons_cursive::{
    export_inkml, layout_french_with_marks, FrenchStyle, MarkSchedule, MarkTiming, PenPoint, Writer,
};
use inkcommons_gesture::{
    compare,
    replay::{replay, Placement, Reading, Replay, SETTINGS_ANNOTATION},
    Bar, FrenchHand, Kind, Marks, Position, Settings, Side, Status, Timing, WriterSettings,
};
use inkcommons_inkml::profile;
use FrenchHand::Ecole;

const ALL: [Timing; 3] = [Timing::Letter, Timing::Lift, Timing::Word];

fn demo(text: &str, hand: FrenchHand, settings: &Settings) -> Replay {
    replay(
        Reading::Text(text),
        hand,
        7,
        settings,
        Placement::default(),
        None,
    )
    .unwrap()
}

fn marks(timing: Timing) -> Marks {
    Marks {
        accents: Some(timing),
        dots: Some(timing),
        t_bars: Some(timing),
    }
}

fn left() -> Settings {
    Settings {
        writer: WriterSettings {
            handedness: Some(Side::Left),
            ..Default::default()
        },
        ..Default::default()
    }
}

/// Letter of the first sample of each trace.
fn starts(points: &[PenPoint]) -> Vec<u32> {
    points
        .chunk_by(|_, q| q.pen_down != 0)
        .map(|s| s[0].letter)
        .collect()
}

#[test]
fn defaults_follow_each_preset() {
    for hand in FrenchHand::ALL {
        let r = Settings::default().resolve(hand);
        let timing = if [Ecole, FrenchHand::Eduscol2013A, FrenchHand::Eduscol2013B].contains(&hand)
        {
            Timing::Word
        } else {
            Timing::Lift
        };
        assert_eq!(r.marks, marks(timing), "{hand:?}");
        assert_eq!(
            r.writer,
            WriterSettings {
                handedness: Some(Side::Right),
                position: Some(Position::Below),
                crossbar: Some(Bar::Auto),
                paper_rotation: Some(0.),
                pen_angle: Some(0.),
            }
        );
        assert_eq!(demo("été", hand, &Settings::default()).settings, r);
        // Choosing the preset's own values explicitly changes nothing but
        // the recorded settings.
        let unset = demo("il était petit", hand, &Settings::default());
        let set = demo("il était petit", hand, &r);
        assert_eq!(set.points, unset.points);
        assert_eq!(set.characters, unset.characters);
        assert!(!unset.inkml.contains(SETTINGS_ANNOTATION));
        assert!(set.inkml.contains(SETTINGS_ANNOTATION));
    }
}

/// Without settings, every hand except the two 2013 models is exactly the
/// plain preset call. Those two follow the current guidance and add
/// their marks after the word.
#[test]
fn unset_settings_are_the_plain_preset_call() {
    let after_word = MarkSchedule {
        accents: Some(MarkTiming::Word),
        dots: Some(MarkTiming::Word),
        t_bars: Some(MarkTiming::Word),
    };
    for hand in FrenchHand::ALL {
        // "école" lifts before o in Écriture A, so lift and word differ.
        let text = "Œuf, ça! île été, école";
        let modern = [FrenchHand::Eduscol2013A, FrenchHand::Eduscol2013B].contains(&hand);
        let plan = |schedule| {
            layout_french_with_marks(
                text,
                7,
                &hand.pen(),
                &FrenchStyle::default(),
                hand,
                &Writer::default(),
                schedule,
            )
            .unwrap()
        };
        let plain = plan(MarkSchedule::default());
        let expected = if modern { plan(after_word) } else { plain };
        let d = demo(text, hand, &Settings::default());
        assert_eq!(d.points, expected.points, "{hand:?}");
        let inkml = export_inkml(text, &expected.points, hand.name(), 7, "und").unwrap();
        assert_eq!(d.inkml, inkml);
        if hand == FrenchHand::Eduscol2013A {
            assert_ne!(d.points, plan(MarkSchedule::default()).points);
        }
    }
}

#[test]
fn dots_after_the_letter_change_the_stroke_order() {
    let text = "il";
    let word = demo(text, Ecole, &Settings::default());
    // Body of i joined to l, then the dot of i after the word.
    assert_eq!(starts(&word.points), [0, 0]);
    let mut s = Settings::default();
    s.marks.dots = Some(Timing::Letter);
    let letter = demo(text, Ecole, &s);
    // Body of i, its dot, then l from where the body stopped.
    assert_eq!(starts(&letter.points), [0, 0, 1]);
    assert_eq!(letter.settings.marks.dots, Some(Timing::Letter));
    let i = &letter.characters[0];
    assert_eq!(i.strokes.len(), 2);
    assert_eq!(i.strokes[1].mark_timing, Some("letter"));
    // The l starts its own trace where the i ended.
    let l = &letter.characters[1].strokes[0];
    assert_eq!((l.model.stroke, l.model.start), (2, 0));
}

#[test]
fn immediate_marks_never_leave_a_one_sample_stroke() {
    for hand in FrenchHand::ALL {
        let d = demo(
            "il était petit",
            hand,
            &Settings {
                marks: marks(Timing::Letter),
                ..Default::default()
            },
        );
        for c in &d.characters {
            for cue in &c.strokes {
                assert!(cue.model.end - cue.model.start > 1, "{hand:?} {c:?}");
            }
        }
    }
}

fn bar(d: &Replay) -> [f64; 2] {
    let t = d.characters.iter().find(|c| c.character == 't').unwrap();
    let mark = &t.strokes[1];
    [mark.start[0], mark.arrow_to.unwrap()[0]]
}

/// The gesture is the same for both hands unless a direction is chosen.
#[test]
fn both_hands_cross_the_t_from_the_left_by_default() {
    let right = bar(&demo("t", Ecole, &Settings::default()));
    assert!(right[1] > right[0]);
    let lefty = demo("t", Ecole, &left());
    let [from, to] = bar(&lefty);
    assert!(to > from);
    assert_eq!(lefty.settings.writer.handedness, Some(Side::Left));
    assert_eq!(lefty.settings.writer.crossbar, Some(Bar::Auto));
    let mut s = left();
    s.writer.crossbar = Some(Bar::Auto);
    assert_eq!(demo("t", Ecole, &s).points, lefty.points);
    // An explicit direction is drawn for either hand.
    for base in [left(), Settings::default()] {
        let mut s = base;
        s.writer.crossbar = Some(Bar::RightToLeft);
        let [from, to] = bar(&demo("t", Ecole, &s));
        assert!(to < from);
    }
}

#[test]
fn desk_angles_change_only_pressure() {
    let base = demo("lent", Ecole, &Settings::default());
    for writer in [
        WriterSettings {
            paper_rotation: Some(30.),
            ..Default::default()
        },
        WriterSettings {
            pen_angle: Some(-20.),
            position: Some(Position::Beside),
            ..Default::default()
        },
    ] {
        let d = demo(
            "lent",
            Ecole,
            &Settings {
                writer,
                ..Default::default()
            },
        );
        assert_eq!(d.points.len(), base.points.len());
        for (p, q) in d.points.iter().zip(&base.points) {
            assert_eq!(
                (p.x, p.y, p.time_ms, p.letter),
                (q.x, q.y, q.time_ms, q.letter)
            );
        }
        assert_ne!(d.points, base.points);
    }
}

#[test]
fn out_of_range_angles_are_rejected() {
    for writer in [
        WriterSettings {
            paper_rotation: Some(91.),
            ..Default::default()
        },
        WriterSettings {
            pen_angle: Some(f64::NAN),
            ..Default::default()
        },
    ] {
        let s = Settings {
            writer,
            ..Default::default()
        };
        let r = replay(Reading::Text("t"), Ecole, 7, &s, Placement::default(), None);
        assert_eq!(r.err(), Some("invalid Cursive hand settings"));
    }
}

#[test]
fn chosen_settings_are_recorded_outside_the_profile() {
    let mut s = left();
    s.marks.dots = Some(Timing::Letter);
    s.writer.paper_rotation = Some(-12.5);
    let d = demo("été", Ecole, &s);
    let json = r#"{"marks":{"accents":"word","dots":"letter","tBars":"word"},"writer":{"handedness":"left","position":"below","crossbar":"auto","paperRotation":-12.5,"penAngle":0.0}}"#;
    assert_eq!(s.resolved_json(Ecole), json);
    assert!(d.inkml.contains(&format!(
        "<annotation type=\"{SETTINGS_ANNOTATION}\" encoding=\"application/json\">{json}</annotation>\n  <annotation type=\"inkcommons-profile\""
    )));
    // Profile readers ignore the extra annotation.
    let (doc, ann) = profile::read(&d.inkml).unwrap();
    assert_eq!(ann.truth.as_deref(), Some("été"));
    assert_eq!(doc.ink.strokes.len(), starts(&d.points).len());
    #[cfg(feature = "serde")]
    {
        let value: serde_json::Value = serde_json::from_str(json).unwrap();
        assert_eq!(serde_json::to_value(d.settings).unwrap(), value);
        let back: Settings = serde_json::from_value(value).unwrap();
        assert_eq!(back, s.resolve(Ecole));
        assert!(serde_json::from_str::<Settings>(r#"{"writer":{"hand":"left"}}"#).is_err());
    }
}

/// A learner who follows any legitimate choice gets no finding from the
/// preset model with an automatic crossbar.
#[test]
fn legitimate_mark_timing_and_bar_direction_are_not_errors() {
    let text = "il était petit";
    for hand in FrenchHand::ALL {
        for timing in ALL {
            for (side, crossbar) in [(Side::Right, None), (Side::Left, Some(Bar::RightToLeft))] {
                // A left-hander who crosses the t from the right.
                let s = Settings {
                    marks: marks(timing),
                    writer: WriterSettings {
                        handedness: Some(side),
                        crossbar,
                        ..Default::default()
                    },
                };
                let learner = demo(text, hand, &s);
                let (doc, ann) = profile::read(&learner.inkml).unwrap();
                let r = compare(
                    &doc.ink,
                    text,
                    &ann.truth_spans,
                    hand,
                    7,
                    &Settings::default(),
                )
                .unwrap();
                for c in &r.characters {
                    assert!(
                        matches!(c.status, Status::Compared | Status::NoModelInk)
                            && c.findings.is_empty(),
                        "{hand:?} {timing:?} {side:?} {c:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn an_explicit_bar_direction_flags_the_other_one() {
    let text = "petit";
    let mut lefty = left();
    lefty.writer.crossbar = Some(Bar::RightToLeft);
    let learner = demo(text, Ecole, &lefty);
    let (doc, ann) = profile::read(&learner.inkml).unwrap();
    let mut strict = Settings::default();
    strict.writer.crossbar = Some(Bar::LeftToRight);
    let r = compare(&doc.ink, text, &ann.truth_spans, Ecole, 7, &strict).unwrap();
    let flagged: Vec<_> = r
        .characters
        .iter()
        .filter(|c| c.findings.iter().any(|f| f.kind == Kind::StrokeDirection))
        .map(|c| c.character)
        .collect();
    assert_eq!(flagged, ['t', 't']);
    assert_eq!(r.settings.writer.crossbar, Some(Bar::LeftToRight));
    // Without a chosen direction, or with the learner's own, it is quiet.
    for settings in [left(), lefty] {
        let r = compare(&doc.ink, text, &ann.truth_spans, Ecole, 7, &settings).unwrap();
        assert!(r.characters.iter().all(|c| c.findings.is_empty()));
    }
}

#[test]
fn grip_angle_follows_the_hand_and_desk() {
    assert_eq!(demo("a", Ecole, &Settings::default()).grip_angle, 45.);
    assert_eq!(demo("a", Ecole, &left()).grip_angle, 135.);
    let mut s = left();
    s.writer.paper_rotation = Some(20.);
    assert_eq!(demo("a", Ecole, &s).grip_angle, 115.);
}
