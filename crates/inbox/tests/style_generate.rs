//! Style previews on synthetic ink only (ADR 0043, rule 6).
use inkcommons_cursive::{layout_school_with_options, CursiveOptions, FrenchHand, FrenchStyle};
use inkcommons_graphometry::profile::{build, InputCounts, Options, Role, Sample, SampleMeta};
use inkcommons_inbox::style_generate::{fit, generate, refusal};
use inkcommons_recognizer::{Ink, Point, Stroke};

#[test]
fn signatures_and_names_are_refused_ordinary_text_is_not() {
    let names = ["Camille Martin".to_string(), "c.martin".to_string()];
    for text in [
        "Jean Dupont",
        "signature",
        "Lu et approuvé",
        "bonjour camille",
        "merci, Martin",
        "",
    ] {
        assert!(refusal(text, &names).is_some(), "{text}");
    }
    for text in [
        "le chat enseigne la lecture",
        "Bonjour à tous",
        "Le chat",
        "une martingale",
        "x",
    ] {
        assert_eq!(refusal(text, &names), None, "{text}");
    }
}

#[test]
fn fitted_global_parameters_reproduce_a_synthetic_writer() {
    let lines = [
        "le chat boit du lait dans la cuisine",
        "une petite maison au bord de la mer",
        "il fait beau ce matin sur la colline",
        "nous lisons un livre dans le jardin",
    ];
    let mut features = FrenchHand::Traditionnelle.school_features().unwrap();
    features.lift_before_rounds = true;
    let pen = CursiveOptions {
        slant: 0.35,
        width: 1.2,
        word_spacing: 0.9,
        variation: 0.3,
        ..features.pen()
    };
    let mut owned = Vec::new();
    for i in 0..12 {
        let text = lines[i % lines.len()];
        let points = layout_school_with_options(
            text,
            40 + i as u64,
            &pen,
            &FrenchStyle::default(),
            &features,
        )
        .unwrap();
        let (mut ink, mut letters) = (Ink::default(), Vec::<Vec<u32>>::new());
        for p in points {
            if p.pen_down == 0 || ink.strokes.is_empty() {
                ink.strokes.push(Stroke { points: Vec::new() });
                letters.push(Vec::new());
            }
            ink.strokes.last_mut().unwrap().points.push(Point {
                x: p.x as f32 * 30.0,
                y: p.y as f32 * 30.0,
                t: Some(p.time_ms as f32),
                pressure: None,
            });
            letters.last_mut().unwrap().push(p.letter);
        }
        owned.push((text, ink, letters));
    }
    let samples: Vec<Sample> = owned
        .iter()
        .map(|(text, ink, letters)| Sample {
            ink,
            text: Some(text),
            letters: Some(letters),
            role: Role::Training,
            meta: SampleMeta::default(),
        })
        .collect();
    let profile = build(&samples, &InputCounts::default(), &Options::default());
    let f = fit(&profile);
    assert!((f.pen.slant - 0.35).abs() < 0.05, "slant {}", f.pen.slant);
    assert!((f.pen.width - 1.2).abs() < 0.12, "width {}", f.pen.width);
    assert!(f.features.lift_before_rounds);
    // The profile's own letters and joins drive the engine too.
    assert!(!f.style.letters.is_empty(), "no letter template");
    assert!(f.style.valid());
    let preview = generate(&f, "bonjour à tous", 3).unwrap();
    assert!(preview["ink"]["strokes"].as_array().unwrap().len() > 1);
    // Letters without a template are listed, each once.
    let fallback: Vec<&str> = preview["fallback"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert!(fallback.windows(2).all(|w| w[0] < w[1]));
    assert!(fallback
        .iter()
        .all(|c| !f.style.letters.contains_key(&c.chars().next().unwrap())));
    assert!((preview["fitted"]["slant"].as_f64().unwrap() - 0.35).abs() < 0.05);
}

#[test]
fn name_matching_ignores_case_accents_digits_and_particles() {
    let names = ["Zoé de La Fontaine".to_string(), "li.wu42".to_string()];
    for text in [
        "merci ZOE",
        "la fontaine est froide",
        "bonjour li",
        "WU et moi",
    ] {
        let why = refusal(text, &names).unwrap_or_default();
        assert!(why.contains("name"), "{text}: {why}");
        // The reason never echoes the name or the text.
        for n in ["zo", "Zo", "fontaine", "Fontaine", "li", "wu"] {
            assert!(
                !why.to_lowercase().split(' ').any(|w| w == n.to_lowercase()),
                "{why}"
            );
        }
    }
    // Particles alone, and words that merely contain a name, are allowed.
    for text in ["le chat de la voisine", "une lime", "zoologie"] {
        assert_eq!(refusal(text, &names), None, "{text}");
    }
}
