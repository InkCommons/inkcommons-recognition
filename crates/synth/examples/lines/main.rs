//! Multi-line segmentation benchmark: synthetic pages only, in memory.
//!
//! Each page has 2 to 4 lines of original French or English words written
//! by the MIT Cursive engine (anglaise or connected hand, a seed per line),
//! a page slope and a drift per line, varied line spacing and margins.
//! Supplementary strokes (accents, dots, t-bars) are kept where the engine
//! wrote them, moved after the next line or moved to the end of the page.
//! Truth comes from the engine's letter indices before any analysis.
//!
//! ```text
//! cargo run --release -p inkcommons-synth --example lines -- [FIRST+]PAGES [MODEL_DIR]
//! ```
//!
//! It prints line count, stroke assignment and delayed mark accuracy for
//! `lines::segment_lines`, the M5.2 page analyser and a capture-order
//! control, then, with a model directory (model.safetensors and
//! model.alphabet.txt), the CER of reading each page as one line, by
//! segmented lines and by the true lines.
mod pages;
use inkcommons_eval::metrics::{cer, Tally};
use inkcommons_recognizer::lines::{recognize_multiline, segment_lines};
use inkcommons_recognizer::page::{analyze_page, PageOptions};
use inkcommons_recognizer::{CtcRecognizer, Ink, Options, Recognizer};
use pages::{page, Page};
use std::{env, fs, path::PathBuf};

#[derive(Default)]
struct Score {
    pages: usize,
    count_ok: usize,
    exact: usize,
    strokes: usize,
    strokes_ok: usize,
    marks: usize,
    marks_ok: usize,
}

impl Score {
    fn add(&mut self, page: &Page, predicted: &[Vec<u32>]) {
        let lines = page.texts.len();
        self.pages += 1;
        self.count_ok += usize::from(predicted.len() == lines);
        // Each predicted line takes its majority truth line, each truth line
        // at most once (largest first). Unassigned strokes count as wrong.
        let mut votes: Vec<(usize, usize, usize)> = predicted
            .iter()
            .enumerate()
            .flat_map(|(p, members)| {
                (0..lines).map(move |t| {
                    (
                        members
                            .iter()
                            .filter(|&&i| page.line[i as usize] == t)
                            .count(),
                        p,
                        t,
                    )
                })
            })
            .collect();
        votes.sort_by_key(|v| std::cmp::Reverse(v.0));
        let (mut taken_p, mut taken_t) = (vec![false; predicted.len()], vec![false; lines]);
        let mut label = vec![usize::MAX; predicted.len()];
        for (_, p, t) in votes {
            if !taken_p[p] && !taken_t[t] {
                taken_p[p] = true;
                taken_t[t] = true;
                label[p] = t;
            }
        }
        let mut of = vec![None; page.line.len()];
        for (p, members) in predicted.iter().enumerate() {
            for &i in members {
                of[i as usize] = Some(p);
            }
        }
        let ok = (0..page.line.len())
            .filter(|&i| of[i].is_some_and(|p| label[p] == page.line[i]))
            .count();
        self.strokes += page.line.len();
        self.strokes_ok += ok;
        self.exact += usize::from(ok == page.line.len() && predicted.len() == lines);
        for &[mark, host] in &page.delayed {
            self.marks += 1;
            self.marks_ok += usize::from(of[mark].is_some() && of[mark] == of[host]);
        }
    }

    fn row(&self, name: &str) {
        let pct = |a: usize, b: usize| 100. * a as f64 / b.max(1) as f64;
        println!(
            "| {name} | {}/{} ({:.1}%) | {}/{} ({:.1}%) | {}/{} ({:.2}%) | {}/{} ({:.1}%) |",
            self.count_ok,
            self.pages,
            pct(self.count_ok, self.pages),
            self.exact,
            self.pages,
            pct(self.exact, self.pages),
            self.strokes_ok,
            self.strokes,
            pct(self.strokes_ok, self.strokes),
            self.marks_ok,
            self.marks,
            pct(self.marks_ok, self.marks),
        );
    }
}

// Control: a new line when a stroke starts well below the previous one and
// to its left (a carriage return in capture order).
fn control(ink: &Ink) -> Vec<Vec<u32>> {
    let mut lines: Vec<Vec<u32>> = vec![];
    let mut prev: Option<(f32, f32)> = None;
    for (i, s) in ink.strokes.iter().enumerate() {
        let (x0, y0) = s
            .points
            .iter()
            .fold((f32::MAX, f32::MAX), |(a, b), p| (a.min(p.x), b.min(p.y)));
        if prev.is_none_or(|(px, py)| y0 > py + 1.0 && x0 < px - 1.0) || lines.is_empty() {
            lines.push(vec![]);
        }
        lines.last_mut().unwrap().push(i as u32);
        prev = Some((x0, y0));
    }
    lines
}

fn main() {
    let mut args = env::args().skip(1);
    // Pages 0 to 199 tuned the method; later pages were not looked at.
    let range = args.next().unwrap_or_else(|| "200".into());
    let (first, pages): (u64, u64) = match range.split_once('+') {
        Some((a, b)) => (
            a.parse().expect("first page"),
            b.parse().expect("page count"),
        ),
        None => (0, range.parse().expect("page count")),
    };
    let model = args.next().map(|dir| {
        let dir = PathBuf::from(dir);
        CtcRecognizer::from_bytes(
            &fs::read(dir.join("model.safetensors")).unwrap(),
            &fs::read(dir.join("model.alphabet.txt")).unwrap(),
        )
        .unwrap()
    });
    let (mut ours, mut analyser, mut capture) =
        (Score::default(), Score::default(), Score::default());
    let (mut lines_total, mut strokes_total) = (0, 0);
    let (mut one, mut split, mut oracle) = (Tally::default(), Tally::default(), Tally::default());
    let options = Options {
        max_candidates: 1,
        ..Default::default()
    };
    for index in first..first + pages {
        let page = page(index);
        lines_total += page.texts.len();
        strokes_total += page.line.len();
        let segmented = segment_lines(&page.ink);
        ours.add(
            &page,
            &segmented
                .iter()
                .map(|l| l.strokes.clone())
                .collect::<Vec<_>>(),
        );
        let layout = analyze_page(&page.ink, PageOptions::default()).unwrap();
        analyser.add(
            &page,
            &layout
                .lines
                .iter()
                .map(|l| l.strokes.clone())
                .collect::<Vec<_>>(),
        );
        capture.add(&page, &control(&page.ink));
        if let Some(model) = &model {
            let truth = page.texts.join(" ");
            let best = |r: inkcommons_recognizer::Recognition| {
                r.candidates
                    .first()
                    .map(|c| c.text.clone())
                    .unwrap_or_default()
            };
            one.add(cer(
                &truth,
                &best(model.recognize(&page.ink, &options).unwrap()),
            ));
            let read = recognize_multiline(model, &page.ink, &options).unwrap();
            split.add(cer(&truth, &read.text().replace('\n', " ")));
            let true_lines: Vec<String> = (0..page.texts.len())
                .map(|t| {
                    let strokes = (0..page.line.len())
                        .filter(|&i| page.line[i] == t)
                        .map(|i| page.ink.strokes[i].clone())
                        .collect();
                    best(model.recognize(&Ink { strokes }, &options).unwrap())
                })
                .collect();
            oracle.add(cer(&truth, &true_lines.join(" ")));
        }
    }
    println!(
        "{pages} synthetic pages ({first} to {}), {lines_total} lines, {strokes_total} strokes.\n",
        first + pages - 1
    );
    println!("| Method | Line count right | Pages exact | Strokes on the right line | Delayed marks with their host |");
    println!("| --- | --- | --- | --- | --- |");
    ours.row("segment_lines");
    analyser.row("analyze_page (M5.2)");
    capture.row("capture-order control");
    if model.is_some() {
        println!("\n| Reading | CER |\n| --- | --- |");
        for (name, t) in [
            ("whole page as one line", one),
            ("segment_lines, line by line", split),
            ("true lines, line by line", oracle),
        ] {
            println!(
                "| {name} | {}/{} ({:.2}%) |",
                t.errors,
                t.reference,
                100. * t.rate()
            );
        }
    }
}
