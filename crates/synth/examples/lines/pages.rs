//! Synthetic multi-line pages for `lines::segment_lines`, shared by the
//! `lines` example (benchmark) and `tests/lines.rs`. Original words only,
//! written by the MIT Cursive engine; nothing is written to disk.
use inkcommons_cursive::{layout_french_with_marks, FrenchHand, FrenchStyle, MarkSchedule, Writer};
use inkcommons_recognizer::{Ink, Point, Stroke};

const FR: &[&str] = &[
    "été", "île", "forêt", "petit", "jardin", "lune", "rive", "mère", "fête", "où", "garçon",
    "lit", "tôt", "vélo", "école", "pâle", "déjà", "ami", "il", "fil", "bête", "noix", "titre",
    "ici", "café", "même", "à", "très", "lac", "vite",
];
const EN: &[&str] = &[
    "time", "little", "it", "is", "this", "night", "kite", "a", "write", "light", "with", "list",
    "tide", "find", "bit", "quiet", "first", "visit", "fit", "trip", "sit", "in", "hill", "sail",
];

pub struct Page {
    pub ink: Ink,
    /// The truth line of every stroke.
    pub line: Vec<usize>,
    pub texts: Vec<String>,
    /// Delayed mark and a host stroke of its letter.
    pub delayed: Vec<[usize; 2]>,
}

pub fn page(index: u64) -> Page {
    let mut rng = fastrand::Rng::with_seed(index * 7919 + 1);
    let french = rng.bool();
    let hand = if rng.bool() {
        FrenchHand::Anglaise
    } else {
        FrenchHand::Connected
    };
    let count = rng.usize(2..=4);
    let slope = rng.f32() * 0.16 - 0.08;
    let mut out = Page {
        ink: Ink::default(),
        line: vec![],
        texts: vec![],
        delayed: vec![],
    };
    // Strokes waiting until after the next line, and until the end.
    let mut next_line: Vec<(usize, usize, Stroke)> = vec![];
    let mut end: Vec<(usize, usize, Stroke)> = vec![];
    let mut time = 0.;
    let mut push = |out: &mut Page, line: usize, mut stroke: Stroke| -> usize {
        let start = stroke.points[0].t.unwrap();
        for p in &mut stroke.points {
            p.t = Some(time + (p.t.unwrap() - start));
        }
        time = stroke.points.last().unwrap().t.unwrap() + 40.;
        out.ink.strokes.push(stroke);
        out.line.push(line);
        out.ink.strokes.len() - 1
    };
    let mut baseline = 0.;
    for row in 0..count {
        let words = if french { FR } else { EN };
        let text: Vec<&str> = (0..rng.usize(2..=4))
            .map(|_| words[rng.usize(..words.len())])
            .collect();
        let text = text.join(" ");
        let gesture = layout_french_with_marks(
            &text,
            index * 31 + row as u64,
            &hand.pen(),
            &FrenchStyle::default(),
            hand,
            &Writer::default(),
            MarkSchedule::default(),
        )
        .unwrap();
        let drift = slope + rng.f32() * 0.06 - 0.03;
        let margin = rng.f32() * 0.6 - 0.3;
        // Where this line's marks go: as written, after the next line or at the end.
        let delay = rng.usize(0..3);
        let letters = text.chars().count();
        let mut hosts = vec![None; letters];
        let mut start = 0;
        for samples in gesture.points.chunk_by(|_, q| q.pen_down != 0) {
            let letter = samples[0].letter as usize;
            let stroke = Stroke {
                points: samples
                    .iter()
                    .map(|p| {
                        let x = p.x as f32 + margin;
                        Point {
                            x,
                            y: p.y as f32 + baseline + drift * x,
                            pressure: Some(p.pressure as f32),
                            t: Some(p.time_ms as f32),
                        }
                    })
                    .collect(),
            };
            let is_mark = gesture.marks.iter().any(|m| m.range.start == start);
            start += samples.len();
            if is_mark && delay > 0 && row + 1 < count {
                let host = hosts[letter].unwrap_or(usize::MAX);
                if delay == 1 {
                    next_line.push((row, host, stroke))
                } else {
                    end.push((row, host, stroke))
                }
                continue;
            }
            let id = push(&mut out, row, stroke);
            if is_mark {
                if let Some(host) = hosts[letter] {
                    out.delayed.push([id, host]);
                }
            } else {
                for p in samples {
                    hosts[p.letter as usize].get_or_insert(id);
                }
            }
        }
        // Marks of the line above, written after this one.
        for (line, host, stroke) in std::mem::take(&mut next_line)
            .into_iter()
            .filter(|m| m.0 + 1 == row)
        {
            let id = push(&mut out, line, stroke);
            if host != usize::MAX {
                out.delayed.push([id, host]);
            }
        }
        out.texts.push(text);
        baseline += 1.7 + rng.f32() * 0.9;
    }
    for (line, host, stroke) in next_line.into_iter().chain(end) {
        let id = push(&mut out, line, stroke);
        if host != usize::MAX {
            out.delayed.push([id, host]);
        }
    }
    out
}
