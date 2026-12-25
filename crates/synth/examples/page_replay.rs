//! Replay synthetic pages stroke by stroke through `PageRecognizer` and
//! time the changed-line preview and the final reading of every edit (#325).
//!
//! The model is seeded and untrained. `m22` has the shape of the M2.2 line
//! model (three bidirectional 64-unit layers, 126 classes, step 0.15), so
//! encoder and search costs match a released model of that size without
//! using any trained weights. `small` is a one-layer model for CI.
//!
//! ```sh
//! page_replay measure [m22|small] [repetitions]   # native p50/p95
//! page_replay emit m22|small FILE [pages]         # fixture for js/page-replay.mjs
//! ```
#[allow(dead_code)]
#[path = "pages/fixture.rs"]
mod fixture;
use fixture::CASES;
use inkcommons_recognizer::page::{
    recognize_page, PageOptions, PageRecognition, PageRecognizer, Ruling,
};
use inkcommons_recognizer::{CtcRecognizer, Ink, Options};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::time::Instant;
use std::{env, fs};

/// Seeded random weights. A larger output layer gives peaked frame
/// distributions, closer to a trained model than a flat posterior.
fn model(shape: &str) -> (Vec<u8>, String) {
    let (layers, hidden) = match shape {
        "m22" => (3, 64),
        "small" => (1, 8),
        _ => panic!("model shape is m22 or small"),
    };
    let mut alphabet: Vec<String> = vec!["<blank>".into()];
    alphabet.extend((0x20u8..0x7f).map(|c| (c as char).to_string()));
    alphabet.extend(
        ('\u{c0}'..='\u{ff}')
            .filter(|c| !matches!(c, '×' | '÷'))
            .take(125 - 95)
            .map(String::from),
    );
    let classes = alphabet.len();
    let alphabet = alphabet.join("\n") + "\n";
    let mut header = json!({"__metadata__": {
        "architecture": "bilstm-ctc-v1", "layers": layers.to_string(),
        "hidden": hidden.to_string(), "classes": classes.to_string(), "inputs": "3",
        "features_version": "1", "step": "0.15", "baseline": "0", "slant": "0",
        "alphabet_sha256": hex::encode(Sha256::digest(&alphabet)),
        "id": format!("test/page-replay-{shape}"), "version": "1", "languages": "fr,en",
        "training_commit": "untrained"
    }});
    let mut seed = 20261225u32;
    let mut data = Vec::new();
    let mut tensor = |name: String, shape: &[usize], scale: f32| {
        let start = data.len();
        for _ in 0..shape.iter().product::<usize>() {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            data.extend((scale * ((seed >> 8) as f32 / (1u32 << 23) as f32 - 1.0)).to_le_bytes());
        }
        header[name] = json!({"dtype": "F32", "shape": shape, "data_offsets": [start, data.len()]});
    };
    for layer in 0..layers {
        let inputs = if layer == 0 { 3 } else { 2 * hidden };
        for dir in ["forward", "backward"] {
            tensor(format!("{layer}.{dir}.Wi"), &[4 * hidden, inputs], 0.5);
            tensor(format!("{layer}.{dir}.Wh"), &[4 * hidden, hidden], 0.5);
            tensor(format!("{layer}.{dir}.bias"), &[4 * hidden], 0.5);
        }
    }
    tensor("head.weight".into(), &[classes, 2 * hidden], 4.0);
    tensor("head.bias".into(), &[classes], 1.0);
    let mut bytes = serde_json::to_vec(&header).unwrap();
    bytes.resize(bytes.len().next_multiple_of(8), b' ');
    let weights = [(bytes.len() as u64).to_le_bytes().to_vec(), bytes, data].concat();
    (weights, alphabet)
}

struct Page {
    label: String,
    ink: Ink,
    options: Options,
    page: PageOptions,
}

fn pages() -> Vec<Page> {
    CASES
        .iter()
        .map(|case| Page {
            label: format!("{} {} {}", case.seed, case.hand.name(), case.language),
            ink: case.build().0,
            options: Options {
                languages: vec![case.language.into()],
                ..Default::default()
            },
            page: PageOptions {
                ruling: Some(Ruling {
                    origin: [0., 0.],
                    spacing: 2.,
                    slope: case.slope,
                }),
                attach_marks: true,
            },
        })
        .collect()
}

fn ids(n: usize) -> Vec<u64> {
    (0..n as u64).map(|i| 7000 + 5 * i).collect()
}

/// One edit: the first `strokes` strokes of the page, in capture order.
struct Step {
    preview: PageRecognition,
    finished: PageRecognition,
    changed: usize,
    preview_ms: f64,
    final_ms: f64,
}

fn replay(model: &CtcRecognizer, page: &Page) -> Vec<Step> {
    let mut editor = PageRecognizer::new(model, &page.options);
    let ids = ids(page.ink.strokes.len());
    let mut steps = Vec::new();
    for n in 1..=page.ink.strokes.len() {
        let ink = Ink {
            strokes: page.ink.strokes[..n].to_vec(),
        };
        let revision = n as u64;
        let start = Instant::now();
        let preview = editor
            .preview(revision, &ink, &ids[..n], page.page)
            .unwrap();
        let middle = Instant::now();
        let finished = editor.update(revision, &ink, &ids[..n], page.page).unwrap();
        let end = Instant::now();
        let changed = preview.results.iter().filter(|r| r.partial).count();
        steps.push(Step {
            preview,
            finished,
            changed,
            preview_ms: (middle - start).as_secs_f64() * 1e3,
            final_ms: (end - middle).as_secs_f64() * 1e3,
        });
    }
    // The last final reading equals batch recognition of the whole page.
    let batch = recognize_page(model, &page.ink, &page.options, page.page).unwrap();
    assert_eq!(steps.last().unwrap().finished, batch);
    steps
}

/// Nearest-rank percentile.
fn rank(values: &mut [f64], p: f64) -> f64 {
    values.sort_by(f64::total_cmp);
    values[((p * values.len() as f64).ceil() as usize).max(1) - 1]
}

fn measure(model: &CtcRecognizer, repetitions: usize) {
    let pages = pages();
    for page in &pages {
        replay(model, page);
    }
    let (mut preview, mut finished, mut total) = (vec![], vec![], vec![]);
    let mut changed = [0usize; 4];
    for _ in 0..repetitions {
        for page in &pages {
            for step in replay(model, page) {
                preview.push(step.preview_ms);
                finished.push(step.final_ms);
                total.push(step.preview_ms + step.final_ms);
                changed[step.changed.min(3)] += 1;
            }
        }
    }
    let edits: usize = pages.iter().map(|p| p.ink.strokes.len()).sum();
    println!(
        "native, {repetitions} repetitions of {} pages, {edits} edits each",
        pages.len()
    );
    println!("edits by changed lines (0, 1, 2, 3+): {changed:?}");
    for (name, values) in [
        ("preview", &mut preview),
        ("final", &mut finished),
        ("edit to final", &mut total),
    ] {
        println!(
            "{name} ms p50 {:.2} p95 {:.2} max {:.2}",
            rank(values, 0.5),
            rank(values, 0.95),
            rank(values, 1.)
        );
    }
}

fn emit(shape: &str, path: &str, limit: usize) {
    let (weights, alphabet) = model(shape);
    let model = CtcRecognizer::from_bytes(&weights, alphabet.as_bytes()).unwrap();
    let pages: Vec<Value> = pages()
        .into_iter()
        .take(limit)
        .map(|page| {
            let steps = replay(&model, &page);
            let strokes: Vec<Value> = page
                .ink
                .strokes
                .iter()
                .map(|s| {
                    json!({
                        "x": s.points.iter().map(|p| p.x).collect::<Vec<_>>(),
                        "y": s.points.iter().map(|p| p.y).collect::<Vec<_>>(),
                        "t": s.points.iter().map(|p| p.t).collect::<Vec<_>>(),
                        "pressure": s.points.iter().map(|p| p.pressure).collect::<Vec<_>>(),
                    })
                })
                .collect();
            json!({
                "label": page.label,
                "languages": page.options.languages,
                "ruling": page.page.ruling,
                "ids": ids(page.ink.strokes.len()),
                "strokes": strokes,
                "previews": steps.iter().map(|s| &s.preview).collect::<Vec<_>>(),
                "finals": steps.iter().map(|s| &s.finished).collect::<Vec<_>>(),
            })
        })
        .collect();
    let fixture = json!({
        "model": shape,
        "weights": hex::encode(&weights),
        "alphabet": alphabet,
        "pages": pages,
    });
    fs::write(path, serde_json::to_vec(&fixture).unwrap()).unwrap();
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let arg = |i: usize| args.get(i).map(String::as_str);
    match arg(0) {
        Some("measure") => {
            let (weights, alphabet) = model(arg(1).unwrap_or("m22"));
            let model = CtcRecognizer::from_bytes(&weights, alphabet.as_bytes()).unwrap();
            measure(&model, arg(2).map_or(5, |n| n.parse().unwrap()));
        }
        Some("emit") => emit(
            arg(1).expect("model shape"),
            arg(2).expect("output file"),
            arg(3).map_or(usize::MAX, |n| n.parse().unwrap()),
        ),
        _ => {
            panic!("usage: page_replay measure [m22|small] [repetitions] | emit SHAPE FILE [pages]")
        }
    }
}
