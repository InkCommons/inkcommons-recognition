//! Gesture loop on synthetic ink with known truth spans (M5.3).
//!
//! The pinned Cursive engine writes each text in every school preset. Each
//! line is left unchanged or receives one controlled perturbation of a known
//! letter, then is compared with its own hand in four ways:
//!
//! - `truth`: the engine's own character spans (upper bound);
//! - `raw`: the dense CTC links passed directly, without abstention;
//! - `previous`: `compare_text_with(.., None)`, no line test and one-frame
//!   joins, as before the shared line alignment;
//! - `gated`: `compare_text`, default line thresholds and joins within
//!   `CONFIDENT_JOIN_FRAMES`.
//!
//! Usage: `gesture_eval MODEL_DIR OUT.tsv [SEEDS]`, where MODEL_DIR holds
//! `model.safetensors` and `model.alphabet.txt` and SEEDS is a comma list
//! (default `1,2,3`). The reference uses the same seed as the ink. Writes one
//! row per letter and arm to OUT.tsv, a manifest to OUT.tsv.manifest.json and
//! a Markdown summary to standard output. Synthetic ink only.
use inkcommons_cursive::{export_inkml, layout_french_hand, FrenchStyle, PenPoint};
use inkcommons_gesture::{
    compare, compare_text_with, Bar, FrenchHand, Kind, Report, Settings, Status, Thresholds,
    CONFIDENT_JOIN_FRAMES,
};
use inkcommons_inkml::profile;
use inkcommons_recognizer::marks::MarkOrder;
use inkcommons_recognizer::CtcRecognizer;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::ops::Range;
use std::{env, fs, path::PathBuf};

const TEXTS: [&str; 16] = [
    "lit",
    "petit",
    "lait",
    "elle",
    "fille",
    "titre",
    "ville",
    "lime",
    "little",
    "tilt",
    "toile",
    "liste",
    "utile",
    "huit",
    "lutin",
    "lune et lit",
];

const ARMS: [&str; 4] = ["truth", "raw", "previous", "gated"];

#[derive(Clone, Copy)]
struct Perturbation {
    name: &'static str,
    /// Target letter; `None` targets every letter of the line.
    letter: Option<char>,
    expected: &'static [Kind],
    /// Compare against an explicit left-to-right t bar.
    strict_bar: bool,
}

const PERTURBATIONS: [Perturbation; 8] = [
    Perturbation {
        name: "same hand",
        letter: None,
        expected: &[],
        strict_bar: false,
    },
    Perturbation {
        name: "reverse t bar",
        letter: Some('t'),
        expected: &[Kind::StrokeDirection],
        strict_bar: true,
    },
    Perturbation {
        name: "i dot first",
        letter: Some('i'),
        expected: &[Kind::StrokeOrder],
        strict_bar: false,
    },
    Perturbation {
        name: "omit i dot",
        letter: Some('i'),
        expected: &[Kind::StrokeCount],
        strict_bar: false,
    },
    Perturbation {
        name: "split l",
        letter: Some('l'),
        expected: &[Kind::StrokeCount, Kind::ExtraLift],
        strict_bar: false,
    },
    Perturbation {
        name: "halve l height",
        letter: Some('l'),
        expected: &[Kind::Proportions],
        strict_bar: false,
    },
    Perturbation {
        name: "shift l loop",
        letter: Some('l'),
        expected: &[Kind::Shape],
        strict_bar: false,
    },
    Perturbation {
        name: "shear line",
        letter: None,
        expected: &[Kind::Slant],
        strict_bar: false,
    },
];

/// Point ranges of the strokes: each starts at a `pen_down == 0` sample.
fn strokes(p: &[PenPoint]) -> Vec<Range<usize>> {
    let starts: Vec<usize> = (0..p.len())
        .filter(|&i| i == 0 || p[i].pen_down == 0)
        .collect();
    starts
        .iter()
        .zip(starts.iter().skip(1).chain([&p.len()]))
        .map(|(&a, &b)| a..b)
        .collect()
}

/// A detached mark of `letter`: a later stroke entirely owned by it.
fn mark(p: &[PenPoint], letter: u32) -> Option<Range<usize>> {
    let all = strokes(p);
    let first = all
        .iter()
        .position(|r| p[r.clone()].iter().any(|q| q.letter == letter))?;
    all.into_iter()
        .skip(first + 1)
        .find(|r| p[r.clone()].iter().all(|q| q.letter == letter))
}

/// Apply `name` to the points of letter index `k`; `None` if not applicable.
fn perturb(name: &str, p: &mut Vec<PenPoint>, k: u32) -> Option<()> {
    match name {
        "same hand" => {}
        "reverse t bar" => {
            let r = mark(p, k)?;
            p[r.clone()].reverse();
            p[r.start].pen_down = 0;
            p[r.end - 1].pen_down = 1;
        }
        "i dot first" => {
            let dot = mark(p, k)?;
            let body = strokes(p)
                .into_iter()
                .find(|r| p[r.clone()].iter().any(|q| q.letter == k))?;
            let moved: Vec<PenPoint> = p.drain(dot).collect();
            p.splice(body.start..body.start, moved);
        }
        "omit i dot" => {
            let dot = mark(p, k)?;
            p.drain(dot);
        }
        "split l" => {
            let run: Vec<usize> = (0..p.len()).filter(|&i| p[i].letter == k).collect();
            let i = run[run.len() / 2];
            if i == 0 || p[i].pen_down == 0 {
                return None;
            }
            p[i].pen_down = 0;
        }
        "halve l height" => p.iter_mut().filter(|q| q.letter == k).for_each(|q| {
            q.y *= 0.5;
        }),
        "shift l loop" => p
            .iter_mut()
            .filter(|q| q.letter == k && q.y < -0.5)
            .for_each(|q| q.x += 0.5),
        "shear line" => p.iter_mut().for_each(|q| q.x -= 0.3 * q.y),
        _ => return None,
    }
    Some(())
}

#[derive(Default)]
struct Tally {
    lines: usize,
    eligible: usize,
    compared: usize,
    rejected_lines: usize,
    targets: usize,
    targets_compared: usize,
    detected: usize,
    findings: usize,
    on_target: usize,
    expected_kind: usize,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().skip(1).collect();
    let [dir, out, rest @ ..] = args.as_slice() else {
        return Err("usage: gesture_eval MODEL_DIR OUT.tsv [SEEDS]".into());
    };
    let seeds: Vec<u64> = match rest.first() {
        Some(s) => s.split(',').map(str::parse).collect::<Result<_, _>>()?,
        None => vec![1, 2, 3],
    };
    let dir = PathBuf::from(dir);
    let weights = fs::read(dir.join("model.safetensors"))?;
    let alphabet = fs::read(dir.join("model.alphabet.txt"))?;
    let model = CtcRecognizer::from_bytes(&weights, &alphabet)?;

    let mut tsv = String::from(
        "perturbation\thand\tseed\ttext\tarm\tindex\tcharacter\ttarget\tstatus\tfindings\n",
    );
    let mut tally: BTreeMap<(usize, usize), Tally> = BTreeMap::new();
    let mut statuses: BTreeMap<(usize, String), usize> = BTreeMap::new();
    for (pi, pert) in PERTURBATIONS.iter().enumerate() {
        let mut settings = Settings::default();
        if pert.strict_bar {
            settings.writer.crossbar = Some(Bar::LeftToRight);
        }
        for hand in FrenchHand::ALL {
            for &seed in &seeds {
                for text in TEXTS {
                    let chars: Vec<char> = text.chars().collect();
                    let k = match pert.letter {
                        Some(c) => match chars.iter().position(|&x| x == c) {
                            Some(k) => Some(k as u32),
                            None => continue,
                        },
                        None => None,
                    };
                    let mut points =
                        layout_french_hand(text, seed, &hand.pen(), &FrenchStyle::default(), hand)
                            .map_err(|e| format!("{e:?}"))?;
                    if perturb(pert.name, &mut points, k.unwrap_or(0)).is_none() {
                        continue;
                    }
                    for (i, p) in points.iter_mut().enumerate() {
                        p.time_ms = i as f64;
                    }
                    let xml = export_inkml(text, &points, hand.name(), seed, "fr")
                        .map_err(|e| format!("{e:?}"))?;
                    let (doc, prof) = profile::read(&xml)?;
                    let ink = doc.ink;
                    let raw_spans = model.force_align_with(&ink, text, MarkOrder::Off)?.spans;
                    let reports: [Report; 4] = [
                        compare(&ink, text, &prof.truth_spans, hand, seed, &settings)?,
                        compare(&ink, text, &raw_spans, hand, seed, &settings)?,
                        compare_text_with(&ink, text, &model, hand, seed, &settings, None)?,
                        compare_text_with(
                            &ink,
                            text,
                            &model,
                            hand,
                            seed,
                            &settings,
                            Some(Thresholds::default()),
                        )?,
                    ];
                    for (ai, report) in reports.iter().enumerate() {
                        let t = tally.entry((pi, ai)).or_default();
                        t.lines += 1;
                        if report
                            .characters
                            .iter()
                            .any(|c| c.status == Status::RejectedAlignment)
                        {
                            t.rejected_lines += 1;
                        }
                        for c in &report.characters {
                            let target = match (pert.letter, k) {
                                (Some(_), Some(k)) => c.index == k,
                                _ => !pert.expected.is_empty(),
                            };
                            let eligible = c.status != Status::NoModelInk;
                            *statuses.entry((ai, format!("{:?}", c.status))).or_default() +=
                                usize::from(pi == 0 && eligible);
                            t.eligible += usize::from(eligible);
                            t.compared += usize::from(c.status == Status::Compared);
                            if target && eligible {
                                t.targets += 1;
                                t.targets_compared += usize::from(c.status == Status::Compared);
                                t.detected += usize::from(
                                    c.findings.iter().any(|f| pert.expected.contains(&f.kind)),
                                );
                            }
                            t.findings += c.findings.len();
                            if target {
                                t.on_target += c.findings.len();
                                t.expected_kind += c
                                    .findings
                                    .iter()
                                    .filter(|f| pert.expected.contains(&f.kind))
                                    .count();
                            }
                            let kinds: Vec<String> =
                                c.findings.iter().map(|f| format!("{:?}", f.kind)).collect();
                            writeln!(
                                tsv,
                                "{}\t{}\t{seed}\t{text}\t{}\t{}\t{}\t{target}\t{:?}\t{}",
                                pert.name,
                                hand.name(),
                                ARMS[ai],
                                c.index,
                                c.character,
                                c.status,
                                kinds.join(",")
                            )?;
                        }
                    }
                }
            }
        }
    }
    fs::write(out, tsv)?;
    let manifest = format!(
        "{{\n  \"tool\": \"inkcommons-gesture example gesture_eval\",\n  \"model_sha256\": \"{}\",\n  \"alphabet_sha256\": \"{}\",\n  \"seeds\": {seeds:?},\n  \"texts\": {TEXTS:?},\n  \"hands\": {:?},\n  \"thresholds\": {{\"frame_margin\": {}, \"character\": {}}},\n  \"confident_join_frames\": {CONFIDENT_JOIN_FRAMES}\n}}\n",
        hex::encode(Sha256::digest(&weights)),
        hex::encode(Sha256::digest(&alphabet)),
        FrenchHand::ALL.map(|h| h.name()),
        Thresholds::default().frame_margin,
        Thresholds::default().character,
    );
    fs::write(format!("{out}.manifest.json"), manifest)?;

    let pct = |a: usize, b: usize| {
        if b == 0 {
            "—".to_string()
        } else {
            format!("{:.1} %", 100. * a as f64 / b as f64)
        }
    };
    println!("| Perturbation | Arm | Lines | Rejected lines | Letters compared | Target compared | Recall | Findings | On target | Expected kind |");
    println!("| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |");
    for ((pi, ai), t) in &tally {
        println!(
            "| {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |",
            PERTURBATIONS[*pi].name,
            ARMS[*ai],
            t.lines,
            t.rejected_lines,
            pct(t.compared, t.eligible),
            pct(t.targets_compared, t.targets),
            pct(t.detected, t.targets),
            t.findings,
            pct(t.on_target, t.findings),
            pct(t.expected_kind, t.findings),
        );
    }
    println!("\nStatuses of letters with model ink, unchanged lines:\n");
    for ((ai, status), n) in statuses.iter().filter(|(_, &n)| n > 0) {
        println!("- {} {status}: {n}", ARMS[*ai]);
    }
    Ok(())
}
