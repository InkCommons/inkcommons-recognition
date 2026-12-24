// SPDX-FileCopyrightText: 2026 InkCommons contributors
// SPDX-License-Identifier: MIT

//! Identifiability round trip on synthetic ink only (ADR 0043, section 5a).
//!
//! For each synthetic writer, draw engine parameters, write two independent
//! sets of random lines with the pinned Cursive engine, measure every line
//! with `inkcommons_graphometry::style` and write one TSV row per line. The
//! analysis (calibration and recovery error) is
//! `ml/scripts/graphometry_roundtrip.jl`.
//!
//! ```sh
//! cargo run --release -p inkcommons-graphometry --example roundtrip -- OUT_DIR [WRITERS] [SEED]
//! ```
//!
//! No real ink is read. Output: `OUT_DIR/lines.tsv` and `OUT_DIR/manifest.json`.
use inkcommons_cursive::{
    layout_school_with_options, CursiveOptions, FrenchHand, FrenchStyle, SchoolProportions,
};
use inkcommons_graphometry::style::{measure_line, AlignedLine, STYLE_VERSION};
use inkcommons_recognizer::{Ink, Point, Stroke};
use std::fmt::Write as _;

/// Pinned engine revision, as in the workspace manifest.
const CURSIVE_REVISION: &str = "70245e9b2f72606c13245925eecc9f82ece55368";
const LINES_PER_SET: usize = 8;
const WORDS_PER_LINE: usize = 5;

/// Common French words written for this study (no external text source),
/// covering body letters, ascenders, descenders and round letters.
const WORDS: &[&str] = &[
    "le",
    "la",
    "les",
    "une",
    "deux",
    "trois",
    "maison",
    "jardin",
    "école",
    "table",
    "livre",
    "cahier",
    "plume",
    "encre",
    "lettre",
    "mot",
    "phrase",
    "ligne",
    "page",
    "bonjour",
    "merci",
    "ami",
    "amie",
    "chat",
    "chien",
    "oiseau",
    "arbre",
    "fleur",
    "rose",
    "soleil",
    "lune",
    "ciel",
    "nuage",
    "pluie",
    "neige",
    "vent",
    "mer",
    "rivière",
    "pont",
    "route",
    "chemin",
    "village",
    "ville",
    "place",
    "marché",
    "pain",
    "lait",
    "sucre",
    "café",
    "thé",
    "pomme",
    "poire",
    "orange",
    "raisin",
    "fromage",
    "beurre",
    "soupe",
    "repas",
    "matin",
    "soir",
    "nuit",
    "jour",
    "heure",
    "temps",
    "année",
    "hiver",
    "printemps",
    "été",
    "automne",
    "rouge",
    "bleu",
    "vert",
    "jaune",
    "noir",
    "blanc",
    "grand",
    "petit",
    "long",
    "court",
    "haut",
    "bas",
    "doux",
    "fort",
    "calme",
    "joli",
    "belle",
    "beau",
    "bon",
    "bonne",
    "vrai",
    "jeu",
    "joue",
    "chante",
    "danse",
    "marche",
    "court",
    "écrit",
    "lit",
    "dort",
    "mange",
    "boit",
    "pense",
    "regarde",
    "écoute",
    "parle",
    "travail",
    "classe",
    "élève",
    "maître",
    "question",
    "réponse",
    "nombre",
    "calcul",
    "carré",
    "cercle",
    "droite",
    "gauche",
    "dessin",
    "image",
    "couleur",
    "musique",
    "voyage",
    "bateau",
    "train",
    "avion",
    "vélo",
    "voiture",
    "gare",
    "quai",
    "quatre",
    "cinq",
    "six",
    "sept",
    "huit",
    "neuf",
    "dix",
    "cent",
    "mille",
    "kilo",
    "kayak",
    "hublot",
    "bulle",
    "balle",
    "bloc",
    "habit",
    "hibou",
    "colline",
    "collège",
    "goutte",
    "gamme",
    "gorge",
    "page",
    "quand",
    "pourquoi",
    "jamais",
    "toujours",
    "souvent",
    "aussi",
    "avec",
    "sans",
    "pour",
    "dans",
    "sous",
];

/// SplitMix64: reproducible draws without a runtime dependency.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
    fn range(&mut self, [lo, hi]: [f64; 2]) -> f64 {
        lo + self.unit() * (hi - lo)
    }
    fn pick<'a>(&mut self, items: &[&'a str]) -> &'a str {
        items[(self.next() % items.len() as u64) as usize]
    }
}

/// Parameters of one synthetic writer, in engine units, and their ranges.
const RANGES: [(&str, [f64; 2]); 10] = [
    ("slant", [-0.1, 0.45]),
    ("width", [0.75, 1.35]),
    ("size", [0.6, 1.8]),
    ("word_spacing", [0.3, 1.1]),
    ("speed", [0.6, 1.8]),
    ("variation", [0.0, 1.4]),
    ("upper_height", [2.0, 3.2]),
    ("lower_depth", [1.0, 2.2]),
    ("lift_rate", [0.0, 1.0]),
    ("upper_loops", [0.0, 1.0]),
];

fn line_ink(points: &[inkcommons_cursive::PenPoint], size: f64) -> (Ink, Vec<Vec<u32>>) {
    let (mut ink, mut letters) = (Ink::default(), Vec::new());
    for p in points {
        if p.pen_down == 0 || ink.strokes.is_empty() {
            ink.strokes.push(Stroke { points: Vec::new() });
            letters.push(Vec::new());
        }
        ink.strokes.last_mut().unwrap().points.push(Point {
            x: (p.x * size) as f32,
            y: (p.y * size) as f32,
            t: Some(p.time_ms as f32),
            pressure: None,
        });
        letters.last_mut().unwrap().push(p.letter);
    }
    (ink, letters)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let out = std::path::PathBuf::from(
        args.get(1)
            .expect("usage: roundtrip OUT_DIR [WRITERS] [SEED]"),
    );
    let writers: usize = args.get(2).map_or(400, |a| a.parse().expect("WRITERS"));
    let seed: u64 = args.get(3).map_or(43, |a| a.parse().expect("SEED"));
    std::fs::create_dir_all(&out).expect("create OUT_DIR");

    let base = FrenchHand::Traditionnelle
        .school_features()
        .expect("school hand");
    let mut rows = String::new();
    let names: Vec<&str> = RANGES.iter().map(|r| r.0).collect();
    let mut header_done = false;
    let mut failures = 0usize;
    let mut rng = Rng(seed);
    for writer in 0..writers {
        let mut p = [0.0; 10];
        for (value, (_, range)) in p.iter_mut().zip(RANGES) {
            *value = rng.range(range);
        }
        let upper_loops = p[9] < 0.5;
        p[9] = f64::from(u8::from(upper_loops));
        for set in ["a", "b"] {
            for line in 0..LINES_PER_SET {
                let text: Vec<&str> = (0..WORDS_PER_LINE).map(|_| rng.pick(WORDS)).collect();
                let text = text.join(" ");
                let lift = rng.unit() < p[8];
                let features = inkcommons_cursive::SchoolFeatures {
                    upper_loops,
                    lift_before_rounds: lift,
                    proportions: Some(SchoolProportions {
                        upper_height: p[6],
                        lower_depth: p[7],
                        t_height: 2.0,
                        d_height: p[6],
                    }),
                    ..base
                };
                let recommended = features.pen();
                let pen = CursiveOptions {
                    slant: p[0],
                    width: p[1],
                    word_spacing: p[3],
                    speed: p[4],
                    variation: p[5],
                    ..recommended
                };
                let layout_seed = rng.next();
                let Ok(points) = layout_school_with_options(
                    &text,
                    layout_seed,
                    &pen,
                    &FrenchStyle::default(),
                    &features,
                ) else {
                    failures += 1;
                    continue;
                };
                let (ink, letters) = line_ink(&points, p[2]);
                let style = measure_line(&AlignedLine {
                    ink: &ink,
                    letters: &letters,
                    text: &text,
                })
                .expect("aligned synthetic line");
                if !header_done {
                    rows.push_str("writer\tset\tline\tlifted");
                    for n in &names {
                        write!(rows, "\tp_{n}").unwrap();
                    }
                    for (n, _) in style.fields() {
                        write!(rows, "\tm_{n}").unwrap();
                    }
                    rows.push('\n');
                    header_done = true;
                }
                write!(rows, "{writer}\t{set}\t{line}\t{}", u8::from(lift)).unwrap();
                for v in p {
                    write!(rows, "\t{v}").unwrap();
                }
                for (_, v) in style.fields() {
                    match v {
                        Some(v) => write!(rows, "\t{v}").unwrap(),
                        None => rows.push_str("\tNA"),
                    }
                }
                rows.push('\n');
            }
        }
    }
    std::fs::write(out.join("lines.tsv"), &rows).expect("write lines.tsv");
    let ranges: Vec<String> = RANGES
        .iter()
        .map(|(n, [lo, hi])| format!("\"{n}\": [{lo}, {hi}]"))
        .collect();
    let manifest = format!(
        "{{\n  \"study\": \"graphometry identifiability round trip (ADR 0043, 5a)\",\n  \"data\": \"synthetic only, no real ink\",\n  \"engine\": \"inkcommons-cursive\",\n  \"engine_revision\": \"{CURSIVE_REVISION}\",\n  \"hand\": \"traditionnelle school features, proportions and loops overridden\",\n  \"style_definitions_version\": {STYLE_VERSION},\n  \"graphometry_version\": \"{}\",\n  \"writers\": {writers},\n  \"sets_per_writer\": 2,\n  \"lines_per_set\": {LINES_PER_SET},\n  \"words_per_line\": {WORDS_PER_LINE},\n  \"vocabulary_size\": {},\n  \"seed\": {seed},\n  \"layout_failures\": {failures},\n  \"ranges\": {{ {} }},\n  \"notes\": \"upper_loops is drawn as Bernoulli(0.5); lift_rate is the per-line probability of lift_before_rounds; size scales coordinates after layout\"\n}}\n",
        env!("CARGO_PKG_VERSION"),
        WORDS.len(),
        ranges.join(", ")
    );
    std::fs::write(out.join("manifest.json"), manifest).expect("write manifest.json");
    eprintln!(
        "{} lines for {writers} writers, {failures} layout failures",
        rows.lines().count().saturating_sub(1)
    );
}
