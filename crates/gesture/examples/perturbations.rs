//! Write the controlled perturbations of tests/gesture.rs as InkML profile
//! v1 documents, for host parity tests (InkCommons.jl):
//!
//!     cargo run -p inkcommons-gesture --example perturbations -- OUT_DIR
//!
//! Each document is the seeded line of a hand (seed 7) after one edit of its
//! pen points, with sample times reset to the sample index, as the tests'
//! `sample` helper does. Compare one with the `gesture` example:
//! `gesture OUT_DIR/t-reversed-bar.inkml ecole truth`.
// Every edit shares one signature; some of them shorten the points.
#![allow(clippy::ptr_arg)]
use inkcommons_cursive::{export_inkml, layout_french_hand, FrenchHand, FrenchStyle, PenPoint};
use std::{env, fs, path::Path};

const SEED: u64 = 7;

type Edit = fn(&mut Vec<PenPoint>);

fn last_lift(p: &[PenPoint]) -> usize {
    p.iter().rposition(|q| q.pen_down == 0).unwrap()
}

fn unchanged(_: &mut Vec<PenPoint>) {}

fn scaled(p: &mut Vec<PenPoint>) {
    for q in p {
        q.x = 100. + 24. * q.x;
        q.y = -7. + 24. * q.y;
    }
}

fn reversed_bar(p: &mut Vec<PenPoint>) {
    let i = last_lift(p);
    p[i..].reverse();
    p[i].pen_down = 0;
    p.last_mut().unwrap().pen_down = 1;
}

fn swapped_dot(p: &mut Vec<PenPoint>) {
    let i = last_lift(p);
    p.rotate_left(i);
}

fn split_stroke(p: &mut Vec<PenPoint>) {
    let i = p.len() / 2;
    p[i].pen_down = 0;
}

fn missing_dot(p: &mut Vec<PenPoint>) {
    p.truncate(last_lift(p));
}

fn continuous_bar(p: &mut Vec<PenPoint>) {
    let i = last_lift(p);
    p[i].pen_down = 1;
}

fn distant_bar(p: &mut Vec<PenPoint>) {
    let i = last_lift(p);
    for q in &mut p[i..] {
        q.y += 2.;
    }
}

fn short_ascender(p: &mut Vec<PenPoint>) {
    for q in p.iter_mut().filter(|q| q.letter == 1) {
        q.y *= 0.5;
    }
}

fn sheared(p: &mut Vec<PenPoint>) {
    for q in p {
        q.x -= 0.3 * q.y;
    }
}

fn distorted(p: &mut Vec<PenPoint>) {
    for q in p.iter_mut().filter(|q| q.letter == 0 && q.y < -0.5) {
        q.x += 0.5;
    }
}

/// Name, text, hand and edit of every document.
const CASES: &[(&str, &str, FrenchHand, Edit)] = &[
    (
        "ecole-scaled",
        "Ici e\u{301}té, Hello world!",
        FrenchHand::Ecole,
        scaled,
    ),
    (
        "traditionnelle-scaled",
        "Ici e\u{301}té, Hello world!",
        FrenchHand::Traditionnelle,
        scaled,
    ),
    ("connected-lit", "lit", FrenchHand::Connected, unchanged),
    ("t-reversed-bar", "t", FrenchHand::Ecole, reversed_bar),
    ("i-swapped-dot", "i", FrenchHand::Ecole, swapped_dot),
    ("l-split-stroke", "l", FrenchHand::Ecole, split_stroke),
    ("i-missing-dot", "i", FrenchHand::Ecole, missing_dot),
    ("t-continuous-bar", "t", FrenchHand::Ecole, continuous_bar),
    ("t-distant-bar", "t", FrenchHand::Ecole, distant_bar),
    ("al-short-ascender", "al", FrenchHand::Ecole, short_ascender),
    ("lit-sheared", "lit", FrenchHand::Ecole, sheared),
    ("lee-distorted", "lee", FrenchHand::Ecole, distorted),
];

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = env::args().nth(1).ok_or("usage: perturbations OUT_DIR")?;
    fs::create_dir_all(&dir)?;
    for &(name, text, hand, edit) in CASES {
        let mut points = layout_french_hand(text, SEED, &hand.pen(), &FrenchStyle::default(), hand)
            .map_err(|e| format!("{name}: {e:?}"))?;
        edit(&mut points);
        for (i, p) in points.iter_mut().enumerate() {
            p.time_ms = i as f64;
        }
        let xml = export_inkml(text, &points, hand.name(), SEED, "fr")
            .map_err(|e| format!("{name}: {e:?}"))?;
        let path = Path::new(&dir).join(format!("{name}.inkml"));
        fs::write(&path, xml)?;
        println!("{}", path.display());
    }
    Ok(())
}
