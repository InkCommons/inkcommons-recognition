//! Page groups (M5.2) feeding the text-only gesture comparison (M5.3).
mod support;

use inkcommons_cursive::{layout_french_hand, FrenchStyle};
use inkcommons_gesture::{compare_text, compare_text_in, FrenchHand, Report, Settings, Status};
use inkcommons_recognizer::page::{analyze_page, PageOptions};
use inkcommons_recognizer::{Ink, InkRange, Point, Stroke};
use FrenchHand::Ecole;

const SEED: u64 = 7;

/// One Cursive line as strokes, moved down by `dy` engine units.
fn line(text: &str, dy: f32) -> Vec<Stroke> {
    let points =
        layout_french_hand(text, SEED, &Ecole.pen(), &FrenchStyle::default(), Ecole).unwrap();
    points
        .chunk_by(|_, q| q.pen_down != 0)
        .map(|run| Stroke {
            points: run
                .iter()
                .map(|p| Point::new(p.x as f32, p.y as f32 + dy))
                .collect(),
        })
        .collect()
}

/// The report of `group` with its source ordinals mapped to the page.
fn mapped(mut report: Report, strokes: &[u32]) -> Report {
    for row in &mut report.characters {
        for r in &mut row.source {
            r.stroke = strokes[r.stroke as usize];
        }
        for m in &mut row.matches {
            m.source_stroke = strokes[m.source_stroke as usize];
        }
        for f in &mut row.findings {
            f.stroke = f.stroke.map(|s| strokes[s as usize]);
        }
    }
    report
}

fn group(page: &Ink, strokes: &[u32]) -> Ink {
    Ink {
        strokes: strokes
            .iter()
            .map(|&s| page.strokes[s as usize].clone())
            .collect(),
    }
}

#[test]
fn lines_and_words_of_a_page_are_compared_with_page_ordinals() {
    let mut strokes = line("lune et", 0.);
    strokes.extend(line("lit", 3.));
    let page = Ink { strokes };
    let layout = analyze_page(&page, PageOptions::default()).unwrap();
    assert_eq!(layout.lines.len(), 2);
    assert_eq!(layout.lines[0].words.len(), 2);
    let model = support::random_model("l\nu\nn\ne\nt\ni\n \n<blank>");
    let settings = Settings::default();
    let cases = [
        (&layout.lines[0].strokes, "lune et"),
        (&layout.lines[0].words[0], "lune"),
        (&layout.lines[0].words[1], "et"),
        (&layout.lines[1].strokes, "lit"),
    ];
    for (strokes, text) in cases {
        let report = compare_text_in(&page, strokes, text, &model, Ecole, SEED, &settings).unwrap();
        let local =
            compare_text(&group(&page, strokes), text, &model, Ecole, SEED, &settings).unwrap();
        assert_eq!(report, mapped(local, strokes));
        for row in &report.characters {
            assert!(row.source.iter().all(|r| strokes.contains(&r.stroke)));
        }
    }
}

#[test]
fn separate_letters_keep_their_page_strokes() {
    // A drawing first, then two separate l, as in a printed word.
    let l = line("l", 0.)[0].clone();
    let width = l.points.iter().map(|p| p.x).fold(f32::MIN, f32::max)
        - l.points.iter().map(|p| p.x).fold(f32::MAX, f32::min);
    let shifted = |dx: f32| Stroke {
        points: l.points.iter().map(|p| Point::new(p.x + dx, p.y)).collect(),
    };
    let page = Ink {
        strokes: vec![shifted(-10.), l.clone(), shifted(width + 0.5)],
    };
    let model = support::biased_model("l\n<blank>", 20.);
    let settings = Settings::default();
    let report = compare_text_in(&page, &[1, 2], "ll", &model, Ecole, SEED, &settings).unwrap();
    for (row, stroke) in report.characters.iter().zip([1, 2]) {
        assert_eq!(row.status, Status::Compared);
        assert_eq!(
            row.source,
            [InkRange {
                stroke,
                start: 0,
                end: l.points.len() as u32
            }]
        );
        assert!(row.matches.iter().all(|m| m.source_stroke == stroke));
    }
    for bad in [&[2, 1][..], &[1, 1], &[1, 3]] {
        assert!(compare_text_in(&page, bad, "ll", &model, Ecole, SEED, &settings).is_err());
    }
}
