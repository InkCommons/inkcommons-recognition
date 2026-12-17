#[path = "../examples/pages/fixture.rs"]
mod fixture;

use inkcommons_recognizer::page::{analyze_page, PageOptions, Ruling};

#[test]
fn mixed_page_retains_label_inline_and_display_fractions_and_empty_ordinal() {
    let (ink, truth) = fixture::mixed();
    let page = analyze_page(&ink, PageOptions::default()).unwrap();
    assert_eq!(page.math, truth.math);
    assert_eq!(page.drawings, [truth.drawings[0].clone()]);
    assert_eq!(page.unresolved, [5, 12]); // ambiguous underline and empty
    assert_eq!(
        page.lines
            .iter()
            .map(|l| l.words.clone())
            .collect::<Vec<_>>(),
        truth.lines
    );
}

#[test]
fn cursive_pages_preserve_capture_order_and_cross_line_hosts() {
    for case in fixture::CASES {
        let (ink, truth) = case.build();
        let other = case.build();
        assert_eq!(ink, other.0);
        assert_eq!(truth.lines, other.1.lines);
        assert!(ink
            .strokes
            .iter()
            .flat_map(|s| &s.points)
            .map(|p| p.t.unwrap())
            .is_sorted());
        assert!(!truth.delayed.is_empty());
        for ruling in [
            None,
            Some(Ruling {
                origin: [0., 0.],
                spacing: 2.,
                slope: case.slope,
            }),
        ] {
            let page = analyze_page(
                &ink,
                PageOptions {
                    ruling,
                    ..Default::default()
                },
            )
            .unwrap();
            assert_eq!(page.lines.len(), truth.lines.len(), "{}", case.language);
            for (line, words) in page.lines.iter().zip(&truth.lines) {
                let mut ids = words.concat();
                ids.sort_unstable();
                assert_eq!(line.strokes, ids);
            }
            for [mark, host] in &truth.delayed {
                assert!(page.lines[0]
                    .words
                    .iter()
                    .any(|w| w.contains(mark) && w.contains(host)));
            }
        }
    }
}
