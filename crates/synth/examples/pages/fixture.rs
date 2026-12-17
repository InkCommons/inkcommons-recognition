//! Tiny original smoke cases only. Truth comes from Cursive's scalar and
//! mark indices before layout analysis. Nothing is written to a corpus.
use inkcommons_cursive::{layout_french_with_marks, FrenchHand, FrenchStyle, MarkSchedule, Writer};
use inkcommons_recognizer::{Ink, Point, Stroke};
use serde::Deserialize;

#[derive(Default, Deserialize)]
pub struct Truth {
    pub lines: Vec<Vec<Vec<u32>>>,
    pub drawings: Vec<Vec<u32>>,
    pub math: Vec<Vec<u32>>,
    pub delayed: Vec<[u32; 2]>,
}

pub fn mixed() -> (Ink, Truth) {
    #[derive(Deserialize)]
    struct Sketch {
        strokes: Vec<Vec<[f32; 2]>>,
        #[serde(flatten)]
        truth: Truth,
    }
    let sketch: Sketch =
        serde_json::from_str(include_str!("../../../../eval/fixtures/page.json")).unwrap();
    let strokes = sketch
        .strokes
        .into_iter()
        .map(|points| Stroke {
            points: points.into_iter().map(|[x, y]| Point::new(x, y)).collect(),
        })
        .collect();
    (Ink { strokes }, sketch.truth)
}

pub struct Case {
    pub language: &'static str,
    pub hand: FrenchHand,
    pub lines: [&'static str; 3],
    pub seed: u64,
    pub slope: f32,
}

use FrenchHand::{Anglaise, Connected};

pub const CASES: [Case; 4] = [
    Case {
        language: "fr",
        hand: Anglaise,
        lines: ["été sur la rive", "une lune pâle", "près du lac"],
        seed: 50,
        slope: 0.,
    },
    Case {
        language: "en",
        hand: Anglaise,
        lines: ["time to sail", "a blue wave", "near the bay"],
        seed: 60,
        slope: 0.,
    },
    Case {
        language: "fr",
        hand: Connected,
        lines: ["un café ici", "le vélo vert", "mon ami dort"],
        seed: 70,
        slope: 0.06,
    },
    Case {
        language: "en",
        hand: Connected,
        lines: ["write it down", "the red kite", "over a hill"],
        seed: 80,
        slope: 0.06,
    },
];

impl Case {
    pub fn build(&self) -> (Ink, Truth) {
        let mut ink = Ink::default();
        let mut truth = Truth::default();
        let mut delayed = Vec::new();
        let mut time = 0.;
        let mut append = |stroke: &mut Stroke| {
            let start = stroke.points[0].t.unwrap();
            for point in &mut stroke.points {
                point.t = Some(time + (point.t.unwrap() - start));
            }
            time = stroke.points.last().unwrap().t.unwrap() + 40.;
            let id = ink.strokes.len() as u32;
            ink.strokes.push(std::mem::take(stroke));
            id
        };
        for (row, text) in self.lines.iter().enumerate() {
            let gesture = layout_french_with_marks(
                text,
                self.seed + row as u64,
                &self.hand.pen(),
                &FrenchStyle::default(),
                self.hand,
                &Writer::default(),
                MarkSchedule::default(),
            )
            .unwrap();
            let letters: Vec<_> = text.chars().collect();
            let mut hosts = vec![None; letters.len()];
            let mut words = vec![Vec::new(); text.split_whitespace().count()];
            let mut start = 0;
            for samples in gesture.points.chunk_by(|_, q| q.pen_down != 0) {
                let letter = samples[0].letter as usize;
                let word = letters[..letter].iter().filter(|&&c| c == ' ').count();
                let mut stroke = Stroke {
                    points: samples
                        .iter()
                        .map(|p| {
                            let x = p.x as f32 + [0., 0.35, -0.2][row];
                            Point {
                                x,
                                y: p.y as f32 + [0., 2., 6.][row] + self.slope * x,
                                pressure: Some(p.pressure as f32),
                                t: Some(p.time_ms as f32),
                            }
                        })
                        .collect(),
                };
                if row == 0 && gesture.marks.iter().any(|m| m.range.start == start) {
                    delayed.push((word, hosts[letter].unwrap(), stroke));
                } else {
                    let id = append(&mut stroke);
                    words[word].push(id);
                    for p in samples {
                        hosts[p.letter as usize].get_or_insert(id);
                    }
                }
                start += samples.len();
            }
            truth.lines.push(words);
            if row == 1 {
                for (word, host, mut stroke) in delayed.drain(..) {
                    let id = append(&mut stroke);
                    truth.lines[0][word].push(id);
                    truth.delayed.push([id, host]);
                }
            }
        }
        (ink, truth)
    }
}
