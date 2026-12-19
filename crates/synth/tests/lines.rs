//! Line segmentation on synthetic multi-line pages (examples/lines/pages.rs):
//! 2 to 4 lines, slant and drift, accents, dots and t-bars written late.
#[path = "../examples/lines/pages.rs"]
mod pages;
use inkcommons_recognizer::lines::segment_lines;

#[test]
fn synthetic_pages_split_into_their_lines() {
    let (mut pages, mut count_ok, mut strokes, mut strokes_ok, mut marks, mut marks_ok) =
        (0, 0, 0, 0, 0, 0);
    for index in 2000..2040 {
        let page = pages::page(index);
        let lines = segment_lines(&page.ink);
        pages += 1;
        count_ok += usize::from(lines.len() == page.texts.len());
        let mut of = vec![None; page.line.len()];
        for (k, line) in lines.iter().enumerate() {
            for &i in &line.strokes {
                assert!(
                    of[i as usize].replace(k).is_none(),
                    "stroke {i} in two lines"
                );
            }
        }
        // Every stroke of these pages has ink, so every stroke has a line.
        assert!(of.iter().all(Option::is_some));
        if lines.len() == page.texts.len() {
            strokes += page.line.len();
            strokes_ok += (0..page.line.len())
                .filter(|&i| of[i] == Some(page.line[i]))
                .count();
        }
        for &[mark, host] in &page.delayed {
            marks += 1;
            marks_ok += usize::from(of[mark] == of[host]);
        }
        // Lines go top to bottom and keep capture order.
        assert!(lines.windows(2).all(|w| w[0].bbox[1] < w[1].bbox[1]));
        assert!(lines
            .iter()
            .all(|l| l.strokes.windows(2).all(|w| w[0] < w[1])));
    }
    assert!(
        count_ok * 100 >= pages * 95,
        "{count_ok}/{pages} line counts"
    );
    assert!(
        strokes_ok * 1000 >= strokes * 990,
        "{strokes_ok}/{strokes} strokes"
    );
    assert!(marks_ok * 100 >= marks * 98, "{marks_ok}/{marks} marks");
}
