#[path = "../examples/pages/rulings.rs"]
mod rulings;

use rulings::{analyze, grouping, truth, Ruled};

/// What the analyser gives a page, with and without its ruling.
fn outcome(page: &Ruled) -> (bool, bool, bool) {
    let want = truth(&page.lines);
    let ruled = grouping(&analyze(&page.ink, Some(page.ruling)));
    let unruled = grouping(&analyze(&page.ink, None));
    (ruled == want, unruled == want, ruled == unruled)
}

fn check(name: &str) {
    let pages: Vec<_> = rulings::all()
        .into_iter()
        .filter(|p| p.name == name)
        .collect();
    assert_eq!(pages.len(), 2, "{name}");
    for page in &pages {
        let (exact, _, same) = outcome(page);
        if std::env::var_os("RULINGS_VERBOSE").is_some() {
            let want = truth(&page.lines);
            let got = grouping(&analyze(&page.ink, Some(page.ruling)));
            eprintln!("{name}\n want {want:?}\n got  {got:?}");
        }
        // Each pattern is read exactly, or the hint is ignored and the
        // page reads as without a ruling.
        assert!(exact || same, "{name}: {:?}", outcome(page));
    }
}

#[test]
fn large_squares() {
    check("large squares");
}

#[test]
fn small_squares() {
    check("small squares");
}

#[test]
fn skipped_rows() {
    check("skipped rows");
}

#[test]
fn margin_notes() {
    check("margin");
}

#[test]
fn rotated_sheet() {
    check("rotation");
    check("rotation back");
}

#[test]
fn drifting_lines() {
    check("drift");
}

#[test]
fn wrong_metadata() {
    check("wrong spacing");
    check("wrong origin");
    check("wrong slope");
}

#[test]
fn every_true_ruling_reads_the_page_exactly() {
    let failed: Vec<_> = rulings::all()
        .into_iter()
        .filter(|p| !p.name.starts_with("wrong") && !outcome(p).0)
        .map(|p| (p.name, outcome(&p)))
        .collect();
    assert!(failed.is_empty(), "{failed:?}");
}

#[test]
fn a_page_whose_writing_size_doubles_keeps_its_lines_and_words() {
    for (ink, lines) in rulings::scales() {
        assert_eq!(grouping(&analyze(&ink, None)), truth(&lines));
    }
}
