//! Style previews on synthetic ink only (ADR 0043, rule 6).
use inkcommons_cursive::{layout_school_with_options, CursiveOptions, FrenchHand, FrenchStyle};
use inkcommons_graphometry::profile::{build, InputCounts, Options, Role, Sample, SampleMeta};
use inkcommons_inbox::style_generate::{
    fit, generate, generate_with, lines, reader, refusal, same_text, DEFAULT_LINE_SPACING,
    ENGINE_MAX, LINE_WIDTH, READ_BACK_MODEL,
};
use inkcommons_recognizer::{Ink, Point, Stroke};

#[test]
fn signature_wording_and_own_names_are_refused_other_names_are_not() {
    let names = ["Camille Martin".to_string(), "c.martin".to_string()];
    for (text, rule) in [
        ("signature", "signature"),
        ("Lu et approuvé", "signature"),
        ("bon pour accord", "signature"),
        ("signé le 3 mai", "signature"),
        ("bonjour camille", "own name"),
        ("merci, Martin", "own name"),
        ("Camille Martin", "own name"),
        ("C. Martin.", "own name"),
    ] {
        let why = refusal(text, &names).unwrap_or_default();
        assert!(why.contains(rule), "{text}: {why}");
    }
    assert!(refusal("", &names).is_some());
    for text in [
        "le chat enseigne la lecture",
        "Bonjour à tous",
        "Salut Antoine",
        "Cher Paul, merci",
        "Jean Dupont",
        "Le chat",
        "une martingale",
        "x",
    ] {
        assert_eq!(refusal(text, &names), None, "{text}");
    }
}

/// A line of the synthetic writer: the school model slanted, wider, with
/// lifts before rounds, and its exact letter indices.
fn synthetic_line(text: &str, seed: u64) -> (Ink, Vec<Vec<u32>>) {
    let mut features = FrenchHand::Traditionnelle.school_features().unwrap();
    features.lift_before_rounds = true;
    let pen = CursiveOptions {
        slant: 0.35,
        width: 1.2,
        word_spacing: 0.9,
        variation: 0.3,
        ..features.pen()
    };
    let points =
        layout_school_with_options(text, seed, &pen, &FrenchStyle::default(), &features).unwrap();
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
    (ink, letters)
}

/// Profile of the synthetic writer of [synthetic_line].
fn synthetic_profile() -> serde_json::Value {
    let lines = [
        "le chat boit du lait dans la cuisine",
        "une petite maison au bord de la mer",
        "il fait beau ce matin sur la colline",
        "nous lisons un livre dans le jardin",
    ];
    let mut owned = Vec::new();
    for i in 0..12 {
        let text = lines[i % lines.len()];
        let (ink, letters) = synthetic_line(text, 40 + i as u64);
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
    build(&samples, &InputCounts::default(), &Options::default())
}

#[test]
fn fitted_global_parameters_reproduce_a_synthetic_writer() {
    let profile = synthetic_profile();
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

/// Synthetic prose of at least `n` characters, no newline.
fn prose(n: usize) -> String {
    let words = [
        "le", "chat", "boit", "du", "lait", "dans", "la", "cuisine", "une", "petite", "maison",
        "au", "bord", "de", "mer", "il", "fait", "beau", "ce", "matin",
    ];
    let mut text = String::new();
    let mut i = 0;
    while text.chars().count() < n {
        if !text.is_empty() {
            text.push(' ');
        }
        text.push_str(words[(i * 7) % words.len()]);
        i += 1;
    }
    text
}

fn neutral() -> inkcommons_inbox::style_generate::Fitted {
    fit(&serde_json::json!({}))
}

/// Top and bottom of every stroke, in page units.
fn stroke_rows(preview: &serde_json::Value) -> Vec<(f64, f64)> {
    preview["ink"]["strokes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| {
            let ys: Vec<f64> = s
                .as_array()
                .unwrap()
                .iter()
                .map(|p| p[1].as_f64().unwrap())
                .collect();
            (
                ys.iter().copied().fold(f64::INFINITY, f64::min),
                ys.iter().copied().fold(f64::NEG_INFINITY, f64::max),
            )
        })
        .collect()
}

#[test]
fn long_text_without_newline_is_wrapped_and_written() {
    let text = prose(500);
    let lines = lines(&text, LINE_WIDTH);
    assert!(lines.len() >= 8, "{} lines", lines.len());
    assert!(lines.iter().all(|l| l.chars().count() <= LINE_WIDTH));
    assert_eq!(lines.join(" "), text);
    let f = neutral();
    let preview = generate(&f, &text, 7).unwrap();
    // Several page lines, stacked downwards four x-heights apart.
    let rows = stroke_rows(&preview);
    let (top, bottom) = (
        rows.iter().map(|r| r.0).fold(f64::INFINITY, f64::min),
        rows.iter().map(|r| r.1).fold(f64::NEG_INFINITY, f64::max),
    );
    let x_height = preview["ink"]["x_height"].as_f64().unwrap();
    let span = (lines.len() - 1) as f64 * DEFAULT_LINE_SPACING * x_height;
    assert!(
        bottom - top > span && bottom - top < span + 8.0 * x_height,
        "{} lines span {} (x-height {x_height})",
        lines.len(),
        bottom - top
    );
    // Deterministic per seed; the first line is the one-line layout with the same seed.
    assert_eq!(preview, generate(&f, &text, 7).unwrap());
    assert_ne!(preview, generate(&f, &text, 8).unwrap());
    let first = &generate(&f, &lines[0], 7).unwrap()["ink"]["strokes"];
    let first = first.as_array().unwrap();
    assert_eq!(
        &preview["ink"]["strokes"].as_array().unwrap()[..first.len()],
        &first[..]
    );
    // Time runs forward from one line to the next.
    let times: Vec<f64> = preview["ink"]["strokes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s[0][2].as_f64().unwrap())
        .collect();
    assert!(times.windows(2).all(|w| w[0] <= w[1]));
}

#[test]
fn paragraphs_keep_their_breaks() {
    let text = format!("{}\n\n{}\r\nfin", prose(90), prose(40));
    let lines = lines(&text, LINE_WIDTH);
    let blank = lines
        .iter()
        .position(String::is_empty)
        .expect("a blank line");
    assert!(blank >= 2);
    assert_eq!(lines.last().unwrap(), "fin");
    assert!(lines.iter().all(|l| !l.contains('\r')));
    let preview = generate(&neutral(), &text, 1).unwrap();
    assert!(preview["ink"]["strokes"].as_array().unwrap().len() > 10);
    // Only blank lines: nothing to write.
    assert!(generate(&neutral(), "\n\n", 1).is_err());
}

#[test]
fn a_word_longer_than_the_engine_limit_is_cut() {
    let word: String = "anticonstitutionnellement"
        .chars()
        .cycle()
        .take(200)
        .collect();
    let text = format!("un {word} deux");
    let lines = lines(&text, LINE_WIDTH);
    assert!(lines.iter().all(|l| l.chars().count() <= ENGINE_MAX));
    assert_eq!(lines.concat().replace(' ', ""), text.replace(' ', ""));
    assert!(generate(&neutral(), &text, 2).is_ok());
}

#[test]
fn a_name_late_in_a_long_text_is_still_refused() {
    let names = ["Camille Martin".to_string()];
    let text = prose(300);
    assert_eq!(refusal(&text, &names), None);
    let late = format!("{text} et merci martin pour tout");
    assert!(late.find("martin").unwrap() > 300);
    assert!(refusal(&late, &names).unwrap().contains("name"));
}

#[test]
fn a_very_long_text_is_written_in_bounded_time() {
    let text = prose(5_000);
    let f = neutral();
    let start = std::time::Instant::now();
    let preview = generate(&f, &text, 1).unwrap();
    let elapsed = start.elapsed();
    eprintln!(
        "{} characters, {} lines, {} strokes in {elapsed:?}",
        text.chars().count(),
        lines(&text, LINE_WIDTH).len(),
        preview["ink"]["strokes"].as_array().unwrap().len()
    );
    let one = generate(&f, &lines(&text, LINE_WIDTH)[0], 1).unwrap();
    let advance = one["ink"]["viewBox"][2].as_f64().unwrap()
        / one["ink"]["x_height"].as_f64().unwrap()
        / lines(&text, LINE_WIDTH)[0].chars().count() as f64;
    eprintln!("advance {advance:.2} x-heights per character");
    // Generous: the measured time is a small fraction of this (debug build).
    assert!(elapsed.as_secs() < 60, "{elapsed:?}");
}

#[test]
fn the_preview_carries_coherence_measures_against_the_profile() {
    let profile = synthetic_profile();
    let f = fit(&profile);
    let preview = generate_with(&f, "mmmnnn", 2, LINE_WIDTH, Some(&profile), None).unwrap();
    let c = &preview["coherence"];
    // Five consecutive pairs, none piled beyond the tolerance.
    assert_eq!(c["overlap"]["pairs"], 5, "{c}");
    assert_eq!(c["overlap"]["piled"], 0, "{c}");
    assert!(c["overlap"]["worst"].as_f64().unwrap() <= c["overlap"]["tolerance"].as_f64().unwrap());
    // Every m has three arches and every n two.
    assert_eq!(c["arches"]["letters"], 6, "{c}");
    assert_eq!(c["arches"]["mismatched"], 0, "{c}");
    assert!(c["x_height_cv"].as_f64().unwrap() < 0.1, "{c}");
    // No reader, no read-back.
    assert!(c["read_back"].is_null());

    let preview = generate_with(&f, &prose(200), 2, LINE_WIDTH, Some(&profile), None).unwrap();
    let c = &preview["coherence"];
    // Ratios the profile measured (its training lines have few descenders).
    assert!(c["ascender_ratio"]["profile"].is_f64(), "{c}");
    for key in ["ascender_ratio", "descender_ratio"] {
        let Some(target) = c[key]["profile"].as_f64() else {
            continue;
        };
        let generated = c[key]["generated"].as_f64().unwrap();
        assert!((generated / target - 1.0).abs() < 0.25, "{key}: {c}");
    }
    let (piled, pairs) = (
        c["overlap"]["piled"].as_u64().unwrap(),
        c["overlap"]["pairs"].as_u64().unwrap(),
    );
    assert!(pairs > 100 && piled * 20 <= pairs, "{c}");
    // Tremor and connection rates, generated against the profile's, with
    // the most frequent bigrams the profile has its own entry for.
    let tremor = c["tremor"]["generated"].as_f64().unwrap();
    assert!(
        tremor < c["tremor"]["profile"].as_f64().unwrap() + 0.02,
        "{c}"
    );
    let rate = c["connection"]["generated"].as_f64().unwrap();
    let target = c["connection"]["profile"].as_f64().unwrap();
    assert!((rate - target).abs() < 0.2, "{c}");
    let bigrams = c["connection"]["pairs"].as_array().unwrap();
    assert!(!bigrams.is_empty() && bigrams.len() <= 6, "{c}");
    for b in bigrams {
        assert_eq!(b["pair"].as_str().unwrap().chars().count(), 2, "{b}");
        assert!(b["n"].as_u64().unwrap() > 0 && b["profile"].is_f64() && b["generated"].is_f64());
    }
    assert!(c["x_height_cv"].as_f64().unwrap() < 0.15, "{c}");
    assert_eq!(c["arches"]["mismatched"], 0, "{c}");
}

#[test]
#[ignore = "requires the m2.9-preview bundle under INKCOMMONS_MODEL_CACHE"]
fn read_back_of_a_style_is_close_to_the_school_model() {
    let cache = std::path::PathBuf::from(std::env::var_os("INKCOMMONS_MODEL_CACHE").unwrap());
    let model = reader(Some(&cache)).expect("the read-back model loads");
    let profile = synthetic_profile();
    let text = prose(300);
    let cer = |preview: serde_json::Value| {
        let r = &preview["coherence"]["read_back"];
        assert_eq!(r["model"], READ_BACK_MODEL);
        r["cer"].as_f64().unwrap()
    };
    let styled = cer(generate_with(
        &fit(&profile),
        &text,
        4,
        LINE_WIDTH,
        Some(&profile),
        Some(&model),
    )
    .unwrap());
    let school = cer(generate_with(&neutral(), &text, 4, LINE_WIDTH, None, Some(&model)).unwrap());
    eprintln!("read-back CER: styled {styled}, school {school}");
    assert!(styled <= school + 0.05, "styled {styled}, school {school}");
}

#[test]
fn the_same_text_as_a_real_sample_is_compared_with_it() {
    let profile = synthetic_profile();
    let f = fit(&profile);
    // A held-out line of the same writer, with its letters.
    let text = "le jardin de la maison est beau";
    let (ink, letters) = synthetic_line(text, 900);
    let preview = same_text(&f, &ink, Some(&letters), text, 3, Some(&profile), None).unwrap();
    assert!(preview["ink"]["strokes"].as_array().unwrap().len() > 1);
    let c = &preview["comparison"];
    assert!(c["unavailable"].is_null(), "{c}");
    assert_eq!(
        c["letters"],
        text.chars().filter(|c| !c.is_whitespace()).count(),
        "{c}"
    );
    assert!(c["dtw"].as_f64().unwrap() < 0.15, "{c}");
    let measure = |name: &str| {
        let m = c["measures"]
            .as_array()
            .unwrap()
            .iter()
            .find(|m| m["name"] == name)
            .unwrap();
        (
            m["real"].as_f64().unwrap(),
            m["generated"].as_f64().unwrap(),
        )
    };
    let (real, generated) = measure("slant_deg");
    assert!((real - generated).abs() < 3.0, "slant {real} / {generated}");
    let (real, generated) = measure("letter_width");
    assert!(
        (real / generated - 1.0).abs() < 0.2,
        "letter width {real} / {generated}"
    );
    // Without the sample's alignment, or over several lines: no comparison.
    let c = &same_text(&f, &ink, None, text, 3, Some(&profile), None).unwrap()["comparison"];
    assert!(c["unavailable"].is_string(), "{c}");
    let two = "le jardin\nla maison";
    let c =
        &same_text(&f, &ink, Some(&letters), two, 3, Some(&profile), None).unwrap()["comparison"];
    assert!(c["unavailable"].is_string(), "{c}");
}

/// One row of the multi-scale comparison.
fn ms<'a>(c: &'a serde_json::Value, name: &str) -> &'a serde_json::Value {
    c["multiscale"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["name"] == name)
        .unwrap_or_else(|| panic!("no {name}: {c}"))
}

#[test]
fn the_comparison_shows_every_scale_with_defaults_labelled() {
    use inkcommons_graphometry::layout::{write_page, LayoutStyle};
    let profile = synthetic_profile();
    let f = fit(&profile);
    // One line: line-scale rows on both sides, page rows generated only.
    let text = "le jardin de la maison est beau";
    let (ink, letters) = synthetic_line(text, 900);
    let c =
        &same_text(&f, &ink, Some(&letters), text, 3, Some(&profile), None).unwrap()["comparison"];
    assert_eq!(c["multiscale"].as_array().unwrap().len(), 10, "{c}");
    for name in [
        "baseline_angle_deg",
        "baseline_bow",
        "word_gap",
        "word_offset_sd",
        "size_along_line",
    ] {
        let r = ms(c, name);
        assert!(r["real"].is_f64() && r["generated"].is_f64(), "{r}");
    }
    // The profile has single lines only: no page measure, the spacing is the default.
    let spacing = ms(c, "line_spacing");
    assert!(spacing["real"].is_null(), "{spacing}");
    assert_eq!(spacing["default"], true);
    assert_eq!(spacing["profile"], DEFAULT_LINE_SPACING);
    assert_eq!(ms(c, "baseline_bow")["default"], false);
    assert_eq!(ms(c, "left_margin")["default"], false);
    // A three-line sample laid out five x-heights apart, drifting right.
    let texts = [
        "le chat boit du lait",
        "une petite maison",
        "il fait beau ce matin",
    ];
    let parts: Vec<_> = texts
        .iter()
        .enumerate()
        .map(|(k, t)| {
            let (ink, letters) = synthetic_line(t, 910 + k as u64);
            (ink, letters, t.to_string())
        })
        .collect();
    let drawn = LayoutStyle {
        line_spacing: 5.0,
        margin_drift: 0.6,
        ..LayoutStyle::default()
    };
    let (page, page_letters, page_text) = write_page(&parts, &drawn, 4);
    let c = &same_text(
        &f,
        &page,
        Some(&page_letters),
        &page_text,
        3,
        Some(&profile),
        None,
    )
    .unwrap()["comparison"];
    assert!(c["unavailable"].is_string(), "{c}");
    let spacing = ms(c, "line_spacing");
    let (real, generated) = (
        spacing["real"].as_f64().unwrap(),
        spacing["generated"].as_f64().unwrap(),
    );
    assert!((real - 5.0).abs() < 0.2, "{spacing}");
    assert!((generated - DEFAULT_LINE_SPACING).abs() < 0.2, "{spacing}");
    let drift = ms(c, "margin_drift");
    assert!(
        (drift["real"].as_f64().unwrap() - 0.6).abs() < 0.1,
        "{drift}"
    );
    assert_eq!(drift["default"], true);
}

#[test]
fn the_preview_layout_comes_from_the_profile_or_is_labelled_default() {
    let f = neutral();
    let text = prose(200);
    // No profile: every layout value is the neutral default.
    let plain = generate_with(&f, &text, 3, LINE_WIDTH, None, None).unwrap();
    let layout = plain["layout"].as_object().unwrap();
    assert!(layout.values().all(|v| v["default"] == true), "{layout:?}");
    assert_eq!(layout["line_spacing"]["value"], DEFAULT_LINE_SPACING);
    // A synthetic profile with a measured line spacing of six x-heights.
    let mut profile = synthetic_profile();
    profile["layout"]["line"]["spacing"] = serde_json::json!({
        "kind": "continuous", "unit": "x_height", "n": 30, "n_of": "line_pairs", "status": "ok",
        "within": { "mean": 6.0, "sd": 0.0, "median": 6.0 } });
    let wide = generate_with(&f, &text, 3, LINE_WIDTH, Some(&profile), None).unwrap();
    let spacing = &wide["layout"]["line_spacing"];
    assert_eq!(spacing["value"], 6.0);
    assert_eq!(spacing["default"], false);
    assert_eq!(
        wide["layout"]["baseline_bow"]["default"],
        profile["layout"]["line"]["baseline_bow"]["status"] != "ok"
    );
    let height = |p: &serde_json::Value| {
        let rows = stroke_rows(p);
        rows.iter().map(|r| r.1).fold(f64::NEG_INFINITY, f64::max)
            - rows.iter().map(|r| r.0).fold(f64::INFINITY, f64::min)
    };
    assert!(
        height(&wide) > 1.3 * height(&plain),
        "{} vs {}",
        height(&wide),
        height(&plain)
    );
}
