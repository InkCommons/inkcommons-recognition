//! Emit synthetic page cases with host overrides and the native Rust
//! layouts for js/page-smoke.mjs (#324). Geometric ink only.
use inkcommons_recognizer::page::{
    analyze_page, apply_overrides, Override, PageOptions, StrokeClass,
};
use inkcommons_recognizer::{Ink, Point, Stroke};
use serde_json::json;

fn body(x: f32, y: f32, jitter: &mut impl FnMut() -> f32) -> Stroke {
    let pts = [(0., 0.), (1.5, 6.), (3., 10.), (6.5, 9.), (10., 8.)];
    Stroke {
        points: pts
            .iter()
            .map(|&(dx, dy)| Point::new(x + dx + jitter(), y + dy + jitter()))
            .collect(),
    }
}

fn main() {
    let mut seed = 11u32;
    let mut jitter = move || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        (seed >> 8) as f32 / (1u32 << 24) as f32 - 0.5
    };
    // Three lines of words; a dot above the first word; an empty trace.
    let mut strokes = Vec::new();
    for (row, y) in [0., 30., 60.].into_iter().enumerate() {
        for x in [0., 11., 30., 41., 70.] {
            if row == 2 && x > 40. {
                continue;
            }
            strokes.push(body(x, y, &mut jitter));
        }
    }
    strokes.push(Stroke {
        points: vec![Point::new(4., -4.)],
    });
    strokes.push(Stroke { points: vec![] });
    strokes.push(Stroke {
        points: vec![Point::new(100., 20.), Point::new(101., 21.)],
    });
    let ink = Ink { strokes };
    let ids: Vec<u64> = (0..ink.strokes.len() as u64)
        .map(|i| 1000 + 3 * i)
        .collect();
    let id = |i: usize| ids[i];
    let cases: Vec<(&str, Vec<Override>)> = vec![
        ("plain", vec![]),
        (
            "to-line",
            vec![Override::ToLine {
                stroke: id(1),
                anchor: id(7),
            }],
        ),
        (
            "to-word",
            vec![Override::ToWord {
                stroke: id(4),
                anchor: id(12),
            }],
        ),
        (
            "merge",
            vec![Override::Merge {
                a: id(5),
                b: id(12),
            }],
        ),
        (
            "split",
            vec![Override::Split {
                strokes: vec![id(1), id(0)],
            }],
        ),
        (
            "drawing",
            vec![Override::Class {
                stroke: id(9),
                class: StrokeClass::Drawing,
            }],
        ),
        (
            "text",
            vec![Override::Class {
                stroke: id(15),
                class: StrokeClass::Text,
            }],
        ),
        (
            "chain-and-dormant",
            vec![
                Override::Class {
                    stroke: id(15),
                    class: StrokeClass::Text,
                },
                Override::ToWord {
                    stroke: id(15),
                    anchor: id(9),
                },
                Override::Merge { a: id(0), b: 7 },
                Override::Class {
                    stroke: id(14),
                    class: StrokeClass::Text,
                },
                Override::Split {
                    strokes: vec![id(2), id(3)],
                },
                Override::ToLine {
                    stroke: id(13),
                    anchor: id(10),
                },
            ],
        ),
    ];
    let (x, y): (Vec<f32>, Vec<f32>) = ink
        .strokes
        .iter()
        .flat_map(|s| &s.points)
        .map(|p| (p.x, p.y))
        .unzip();
    let mut offsets = vec![0];
    for s in &ink.strokes {
        offsets.push(offsets.last().unwrap() + s.points.len());
    }
    for (label, overrides) in cases {
        let mut layout = analyze_page(&ink, PageOptions::default()).unwrap();
        apply_overrides(&mut layout, &ink, &ids, &overrides);
        let request = json!({
            "flat": {"x": x, "y": y, "offsets": offsets},
            "ids": ids,
            "overrides": overrides,
        });
        println!(
            "{}",
            json!({"label": label, "request": request, "expected": layout})
        );
    }
}
