//! Regenerate the synthetic InkML fixtures in `eval/fixtures`.
//!
//! ```sh
//! cargo run -p inkcommons-fixtures
//! ```
//!
//! The fixtures are deterministic and contain no personal data. Coordinates
//! are in x-heights with y pointing down, time in milliseconds and force from
//! 0 to 1. CI regenerates them and fails if they differ from the committed files.

use inkcommons_cursive::{layout_french_hand, FrenchHand, FrenchStyle};
use inkcommons_inkml::profile;
use inkcommons_recognizer::{Ink, InkRange, Point, Span, SpanKind, Stroke};
use std::path::Path;

const SAMPLES: [(&str, FrenchHand, &str, &str, u64); 3] = [
    ("bonjour", FrenchHand::Ecole, "ecole", "fr", 7),
    ("été", FrenchHand::Connected, "connected", "fr", 7),
    ("Hello world", FrenchHand::Everyday, "everyday", "en", 7),
];

fn main() {
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../eval/fixtures");
    std::fs::create_dir_all(&out).expect("create eval/fixtures");
    for (text, hand, name, language, seed) in SAMPLES {
        let points = layout_french_hand(text, seed, &hand.pen(), &FrenchStyle::default(), hand)
            .unwrap_or_else(|e| panic!("{text}: {e:?}"));
        let mut ink = Ink::default();
        let mut spans: Vec<_> = (0..text.chars().count() as u32)
            .map(|i| Span {
                kind: SpanKind::Character,
                chars: i..i + 1,
                ink: Vec::new(),
            })
            .collect();
        for stroke in points.chunk_by(|_, next| next.pen_down != 0) {
            // Delayed marks can return to a letter in a later stroke.
            let mut start = 0;
            for run in stroke.chunk_by(|p, q| p.letter == q.letter) {
                let end = start + run.len() as u32;
                spans[run[0].letter as usize].ink.push(InkRange {
                    stroke: ink.strokes.len() as u32,
                    start,
                    end,
                });
                start = end;
            }
            ink.strokes.push(Stroke {
                points: stroke
                    .iter()
                    .map(|p| Point {
                        x: p.x as f32,
                        y: p.y as f32,
                        t: Some(p.time_ms as f32),
                        pressure: Some(p.pressure as f32),
                    })
                    .collect(),
            });
        }
        spans.retain(|span| !span.ink.is_empty());
        let document = profile::update(&inkcommons_inkml::write(&ink, &[]), |p| {
            p.truth = Some(text.into());
            p.source = Some("InkCommons Cursive synthetic sample".into());
            p.hand = Some(name.into());
            p.seed = Some(seed);
            p.language = Some(language.into());
            p.truth_spans = spans;
        })
        .expect("valid synthetic profile");
        let slug: String = text
            .to_lowercase()
            .chars()
            .map(|c| match c {
                'é' | 'è' | 'ê' | 'ë' => 'e',
                ' ' => '-',
                c => c,
            })
            .collect();
        let path = out.join(format!("{name}-{slug}.inkml"));
        std::fs::write(&path, document).expect("write fixture");
        println!("{}", path.display());
    }
}
