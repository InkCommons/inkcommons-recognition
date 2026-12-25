#[path = "../examples/pages/fixture.rs"]
mod fixture;

use inkcommons_recognizer::page::{analyze_page, PageOptions, Ruling};

#[test]
fn mixed_page_retains_label_inline_and_display_fractions_and_empty_ordinal() {
    let (ink, truth) = fixture::mixed();
    let page = analyze_page(&ink, PageOptions::default()).unwrap();
    assert_eq!(page.math, truth.math);
    // The underline under the first word is an open drawing (#322).
    assert_eq!(page.drawings, truth.drawings);
    assert_eq!(page.unresolved, [12]); // empty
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

#[path = "../examples/pages/negatives.rs"]
mod negatives;

use negatives::{Class, Counts, Negative, CLASSES};

fn scores(pages: &[Negative]) -> [Counts; 4] {
    let mut total = [Counts::default(); 4];
    for neg in pages {
        let page = analyze_page(&neg.ink, PageOptions::default()).unwrap();
        for (t, n) in total.iter_mut().zip(negatives::score(neg, &page)) {
            t.add(n);
        }
    }
    total
}

fn class(counts: &[Counts; 4], c: Class) -> Counts {
    counts[CLASSES.iter().position(|&k| k == c).unwrap()]
}

#[test]
fn negatives_are_deterministic_and_cover_every_class() {
    let (a, b) = (negatives::all(), negatives::all());
    assert_eq!(a.len(), b.len());
    for (x, y) in a.iter().zip(&b) {
        assert_eq!(x.ink, y.ink, "{}", x.name);
        assert_eq!(x.classes.len(), x.ink.strokes.len());
        // Every ordinal is in exactly one truth group.
        let mut ids: Vec<u32> = x.truth.lines.concat().concat();
        ids.extend(x.truth.drawings.concat());
        ids.sort_unstable();
        assert_eq!(ids, (0..x.ink.strokes.len() as u32).collect::<Vec<_>>());
    }
    let total = scores(&a);
    for c in CLASSES {
        assert!(class(&total, c).total() >= 14, "{}", c.name());
    }
}

#[test]
fn punctuation_is_never_attached_as_a_dot_or_accent_of_another_word() {
    // Full stops, commas, colons and apostrophes at two line pitches. A
    // mark on one line's baseline can sit just above an `i` of the next.
    let p = class(&scores(&negatives::punctuation()), Class::Punctuation);
    assert_eq!(p.wrong, 0, "{p:?}");
    assert!(p.recall().unwrap() >= 0.9, "{p:?}");
    assert!(p.abstention().unwrap() <= 0.1, "{p:?}");
}

#[test]
fn superscripts_are_not_merged_into_the_baseline_word() {
    for neg in negatives::scripts() {
        let page = analyze_page(&neg.ink, PageOptions::default()).unwrap();
        for &s in &neg.raised {
            let word = page
                .lines
                .iter()
                .flat_map(|l| &l.words)
                .find(|w| w.contains(&s))
                .unwrap_or_else(|| panic!("{}: {s} outside every word", neg.name));
            assert!(
                word.iter()
                    .all(|&i| neg.classes[i as usize] == Class::Script),
                "{}: {s} in {word:?}",
                neg.name
            );
        }
    }
    let s = class(&scores(&negatives::scripts()), Class::Script);
    // A lowered `k` stacked under an exponent still joins its base: the
    // only script error, on both pitches.
    assert!(s.precision().unwrap() >= 0.85, "{s:?}");
}

#[test]
fn open_drawings_are_never_text_or_maths() {
    let pages = negatives::drawings();
    let d = class(&scores(&pages), Class::Drawing);
    assert_eq!(d.wrong, 0, "{d:?}");
    assert!(d.recall().unwrap() >= 0.8, "{d:?}");
    for neg in &pages {
        let page = analyze_page(&neg.ink, PageOptions::default()).unwrap();
        assert!(page.math.is_empty(), "{}", neg.name);
        check_partition(&neg.ink, &page);
    }
}

#[test]
fn letters_around_the_negatives_keep_their_lines() {
    let t = class(&scores(&negatives::all()), Class::Text);
    // Remaining errors are word merges of close cursive words.
    assert!(t.recall().unwrap() >= 0.88, "{t:?}");
    assert_eq!(t.abstained, 0, "{t:?}");
}

fn check_partition(
    ink: &inkcommons_recognizer::Ink,
    page: &inkcommons_recognizer::page::PageLayout,
) {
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
