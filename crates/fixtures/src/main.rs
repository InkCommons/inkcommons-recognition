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
use inkcommons_recognizer::{Ink, Point, Stroke};
use std::path::Path;

const SAMPLES: [(&str, FrenchHand, &str, u64); 3] = [
    ("bonjour", FrenchHand::Ecole, "ecole", 7),
    ("été", FrenchHand::Connected, "connected", 7),
    ("Hello world", FrenchHand::Everyday, "everyday", 7),
];

fn main() {
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../eval/fixtures");
    std::fs::create_dir_all(&out).expect("create eval/fixtures");
    for (text, hand, name, seed) in SAMPLES {
        let points = layout_french_hand(text, seed, &hand.pen(), &FrenchStyle::default(), hand)
            .unwrap_or_else(|e| panic!("{text}: {e:?}"));
        let mut ink = Ink::default();
        for p in points {
            if p.pen_down == 0 || ink.strokes.is_empty() {
                ink.strokes.push(Stroke::default());
            }
            ink.strokes.last_mut().unwrap().points.push(Point {
                x: p.x as f32,
                y: p.y as f32,
                t: Some(p.time_ms as f32),
                pressure: Some(p.pressure as f32),
            });
        }
        ink.strokes.retain(|s| s.points.len() > 1);
        let seed = seed.to_string();
        let document = inkcommons_inkml::write(
            &ink,
            &[
                ("truth", text),
                ("source", "InkCommons Cursive synthetic sample"),
                ("hand", name),
                ("seed", &seed),
            ],
        );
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
