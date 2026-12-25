//! Reproduce the M5.2 smoke report. All inputs are synthetic and in memory.
mod fixture;
mod negatives;
mod rulings;
use fixture::{Truth, CASES};
use inkcommons_eval::{metrics::Variant, page::score_groups};
use inkcommons_recognizer::page::{
    analyze_page, recognize_page, PageLayout, PageOptions, Ruling, TextLine,
};
use inkcommons_recognizer::{CtcRecognizer, Ink, Options, Recognition, Recognizer};
use std::{env, fs, path::PathBuf, time::Instant};

// Capture-adjacent control. A large change of lower edge starts a new
// row. A forward gap or return to the left starts a new word.
fn adjacent(ink: &Ink) -> PageLayout {
    let mut page = PageLayout::default();
    let bounds: Vec<_> = ink
        .strokes
        .iter()
        .map(|s| {
            Ink {
                strokes: vec![s.clone()],
            }
            .bounds()
        })
        .collect();
    let mut heights: Vec<_> = bounds
        .iter()
        .flatten()
        .map(|b| b.3 - b.1)
        .filter(|&h| h > 0.)
        .collect();
    heights.sort_by(f32::total_cmp);
    let h = heights.get(heights.len() / 2).copied().unwrap_or(1.);
    let mut prev = None;
    for (i, b) in bounds.into_iter().enumerate() {
        let Some((x, _, r, y)) = b else {
            page.unresolved.push(i as u32);
            continue;
        };
        let (right, bottom): (f32, f32) = prev.unwrap_or((r, y));
        if prev.is_none() || (bottom - y).abs() > 0.72 * h {
            page.lines.push(TextLine::default());
        }
        let line = page.lines.last_mut().unwrap();
        if line.words.is_empty() || x - right > 0.25 * h || r < right - 0.25 * h {
            line.words.push(vec![]);
        }
        line.words.last_mut().unwrap().push(i as u32);
        line.strokes.push(i as u32);
        prev = Some((r, y));
    }
    page
}

fn reference(truth: &Truth) -> PageLayout {
    let lines = truth
        .lines
        .iter()
        .map(|words| {
            let mut strokes = words.concat();
            strokes.sort_unstable();
            TextLine {
                strokes,
                words: words.clone(),
            }
        })
        .collect();
    PageLayout {
        lines,
        math: truth.math.clone(),
        drawings: truth.drawings.clone(),
        ..Default::default()
    }
}

fn score(label: &str, ink: &Ink, truth: &Truth, page: &PageLayout) {
    let target = reference(truth);
    let groups = |p: &PageLayout| {
        [
            p.lines
                .iter()
                .map(|l| l.strokes.clone())
                .collect::<Vec<_>>(),
            p.lines.iter().flat_map(|l| l.words.clone()).collect(),
            p.drawings.clone(),
            p.math.clone(),
        ]
    };
    let classes = |p: &PageLayout| {
        let mut class = vec![3; ink.strokes.len()];
        let [lines, _, drawings, math] = groups(p);
        for (c, ids) in [lines, drawings, math].into_iter().enumerate() {
            for i in ids.concat() {
                class[i as usize] = c;
            }
        }
        class
    };
    let mut confusion = [[0; 4]; 3];
    for (i, (r, p)) in classes(&target).into_iter().zip(classes(page)).enumerate() {
        if !ink.strokes[i].points.is_empty() {
            confusion[r][p] += 1;
        }
    }
    println!("{label} {confusion:?} overflow={}", page.overflow);
    for (k, (r, p)) in groups(&target).iter().zip(groups(page)).enumerate() {
        if r.is_empty() && p.is_empty() {
            continue;
        }
        let marks = if k < 2 { truth.delayed.as_slice() } else { &[] };
        let g = score_groups(r, &p, marks).unwrap();
        let name = ["lines", "words", "drawings", "math"][k];
        let f = |v: Option<f64>| v.map_or("-".to_owned(), |v| format!("{v:.3}"));
        println!(
            " {name} exact={} IoU={} pairs={} splits={} merges={} marks={}/{}",
            f(g.exact.f1()),
            f(g.iou_half.f1()),
            f(g.pairs.f1()),
            g.pairs.reference - g.pairs.matched,
            g.pairs.predicted - g.pairs.matched,
            g.attached,
            marks.len()
        );
    }
}

fn transcript(label: &str, text: &str, results: &[Recognition]) {
    let hyp = results
        .iter()
        .map(|r| r.best().map_or("", |c| c.text.as_str()))
        .collect::<Vec<_>>()
        .join(" ");
    for mode in [Variant::Strict, Variant::Lenient] {
        let (c, w) = mode.score(text, &hyp);
        println!(
            "{label} {mode:?} CER {}/{} {:.4} WER {}/{} {:.4}",
            c.errors,
            c.reference,
            c.rate(),
            w.errors,
            w.reference,
            w.rate()
        );
    }
}

fn time(ink: &Ink, options: PageOptions) {
    let mut times = vec![];
    for trial in 0..110 {
        let start = Instant::now();
        std::hint::black_box(analyze_page(ink, options).unwrap());
        if trial >= 10 {
            times.push(start.elapsed());
        }
    }
    times.sort_unstable();
    println!(
        "{} strokes {} points p50 {:?} p95 {:?}",
        ink.strokes.len(),
        ink.point_count(),
        times[49],
        times[94]
    );
}

fn probe(label: &str, ink: &Ink, options: PageOptions) {
    let mut offsets = vec![0];
    let (mut x, mut y) = (Vec::new(), Vec::new());
    for stroke in &ink.strokes {
        for p in &stroke.points {
            x.push(p.x);
            y.push(p.y);
        }
        offsets.push(x.len());
    }
    println!(
        "{}",
        serde_json::json!({
            "label":label,
            "request":{"flat":{"x":x,"y":y,"offsets":offsets},"ruling":options.ruling},
            "expected":analyze_page(ink,options).unwrap()
        })
    );
}

fn main() {
    let probing = env::args_os().nth(1).is_some_and(|p| p == "--probe");
    if env::args_os().nth(1).is_some_and(|p| p == "--negatives") {
        return negatives_report();
    }
    if env::args_os().nth(1).is_some_and(|p| p == "--rulings") {
        return rulings_report();
    }
    let (ink, truth) = fixture::mixed();
    if probing {
        probe("mixed", &ink, PageOptions::default());
        for neg in negatives::all() {
            probe(&neg.name, &neg.ink, PageOptions::default());
        }
        for page in rulings::all() {
            let ruling = Some(page.ruling);
            let options = PageOptions {
                ruling,
                ..Default::default()
            };
            probe(page.name, &page.ink, options);
        }
        for (k, (ink, _)) in rulings::scales().iter().enumerate() {
            probe(&format!("sizes {k}"), ink, PageOptions::default());
        }
    } else {
        score("mixed adjacent", &ink, &truth, &adjacent(&ink));
        score(
            "mixed full",
            &ink,
            &truth,
            &analyze_page(&ink, PageOptions::default()).unwrap(),
        );
    }
    let model = env::args_os().nth(1).filter(|_| !probing).map(|p| {
        let dir = PathBuf::from(p);
        CtcRecognizer::from_bytes(
            &fs::read(dir.join("model.safetensors")).unwrap(),
            &fs::read(dir.join("model.alphabet.txt")).unwrap(),
        )
        .unwrap()
    });
    for case in &CASES {
        let (ink, truth) = case.build();
        let ruling = Ruling {
            origin: [0., 0.],
            spacing: 2.,
            slope: case.slope,
        };
        let full = PageOptions {
            ruling: Some(ruling),
            attach_marks: true,
        };
        let mut edit = ink.clone();
        edit.strokes.truncate(truth.delayed[0][0] as usize + 1);
        if probing {
            probe(&format!("{} full", case.seed), &ink, full);
            probe(&format!("{} edit", case.seed), &edit, full);
            continue;
        }
        println!("{} {} seed {}", case.hand.name(), case.language, case.seed);
        score("adjacent", &ink, &truth, &adjacent(&ink));
        for (name, page) in [
            (
                "graph",
                PageOptions {
                    ruling: None,
                    attach_marks: false,
                },
            ),
            (
                "ruled",
                PageOptions {
                    attach_marks: false,
                    ..full
                },
            ),
            ("full", full),
            (
                "wrong",
                PageOptions {
                    ruling: Some(Ruling {
                        origin: [1., 1.],
                        slope: -0.2,
                        spacing: 1.75,
                    }),
                    ..full
                },
            ),
        ] {
            score(name, &ink, &truth, &analyze_page(&ink, page).unwrap());
        }
        time(&ink, full);
        time(&edit, full);
        if let Some(model) = &model {
            let options = Options {
                languages: vec![case.language.into()],
                ..Default::default()
            };
            let text = case.lines.join(" ");
            let gold: Vec<_> = reference(&truth)
                .lines
                .iter()
                .map(|l| {
                    let local = Ink {
                        strokes: l
                            .strokes
                            .iter()
                            .map(|&i| ink.strokes[i as usize].clone())
                            .collect(),
                    };
                    model.recognize(&local, &options).unwrap()
                })
                .collect();
            let predicted = recognize_page(model, &ink, &options, full).unwrap();
            transcript("reference", &text, &gold);
            transcript("predicted", &text, &predicted.results);
        }
    }
}

// Per-class outcomes on the synthetic negatives (issue #322).
fn negatives_report() {
    use negatives::{Counts, CLASSES};
    let f = |v: Option<f64>| v.map_or("-".to_owned(), |v| format!("{v:.3}"));
    let mut total = [Counts::default(); 4];
    let verbose = env::var_os("PAGES_VERBOSE").is_some();
    for neg in negatives::all() {
        let page = analyze_page(&neg.ink, PageOptions::default()).unwrap();
        let counts = negatives::score(&neg, &page);
        print!("{}:", neg.name);
        for (c, n) in CLASSES.iter().zip(&counts) {
            if n.total() > 0 {
                print!(" {} {}/{}/{}", c.name(), n.correct, n.wrong, n.abstained);
            }
        }
        println!();
        if verbose {
            println!(
                "  truth {:?} drawings {:?}",
                neg.truth.lines, neg.truth.drawings
            );
            println!(
                "  got {:?} drawings {:?} math {:?} unresolved {:?}",
                page.lines.iter().map(|l| &l.words).collect::<Vec<_>>(),
                page.drawings,
                page.math,
                page.unresolved
            );
        }
        for (t, n) in total.iter_mut().zip(counts) {
            t.add(n);
        }
    }
    let mut raised = (0, 0);
    for neg in negatives::scripts() {
        let page = analyze_page(&neg.ink, PageOptions::default()).unwrap();
        for &s in &neg.raised {
            raised.1 += 1;
            let word = page
                .lines
                .iter()
                .flat_map(|l| &l.words)
                .find(|w| w.contains(&s));
            if word.is_some_and(|w| {
                w.iter()
                    .all(|&i| neg.classes[i as usize] == negatives::Class::Script)
            }) {
                raised.0 += 1;
            }
        }
    }
    println!(
        "raised scripts in a word of their own: {}/{}",
        raised.0, raised.1
    );
    println!(
        "| Class | Strokes | Correct | Wrong | Unresolved | Precision | Recall | Abstention |"
    );
    for (c, n) in CLASSES.iter().zip(total) {
        println!(
            "| {} | {} | {} | {} | {} | {} | {} | {} |",
            c.name(),
            n.total(),
            n.correct,
            n.wrong,
            n.abstained,
            f(n.precision()),
            f(n.recall()),
            f(n.abstention())
        );
    }
}

// Exact line and word grouping on the ruled pages and the pages whose
// writing size changes (issue #323), with the ruling and without it.
fn rulings_report() {
    use rulings::{analyze, grouping, truth};
    println!("| Pattern | Hand | With ruling | Without ruling | Same result |");
    println!("| --- | --- | --- | --- | --- |");
    let yes = |b: bool| if b { "exact" } else { "not exact" };
    for (k, page) in rulings::all().iter().enumerate() {
        let want = truth(&page.lines);
        let ruled = grouping(&analyze(&page.ink, Some(page.ruling)));
        let unruled = grouping(&analyze(&page.ink, None));
        let hand = if k < rulings::all().len() / 2 {
            "anglaise"
        } else {
            "connected"
        };
        println!(
            "| {} | {hand} | {} | {} | {} |",
            page.name,
            yes(ruled == want),
            yes(unruled == want),
            if ruled == unruled { "yes" } else { "no" }
        );
    }
    for (k, (ink, lines)) in rulings::scales().iter().enumerate() {
        let exact = grouping(&analyze(ink, None)) == truth(lines);
        println!(
            "| sizes {} | {} | - | {} | - |",
            ["1 1 1 1 1", "1 2 1 2 1", "2 1 1 2 2"][k % 3],
            ["anglaise", "connected"][k / 3],
            yes(exact)
        );
    }
}
