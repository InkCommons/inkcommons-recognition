// SPDX-FileCopyrightText: 2026 InkCommons contributors
// SPDX-License-Identifier: MIT

//! Mean letter shapes on synthetic cursive: a letter joined to its
//! neighbours gives the same mean as the letter written alone, and arches
//! survive the averaging.
use inkcommons_cursive::{layout_school_with_options, CursiveOptions, FrenchHand, FrenchStyle};
use inkcommons_graphometry::engine::ink_of;
use inkcommons_graphometry::fidelity::dtw;
use inkcommons_graphometry::profile::{build, InputCounts, Options, Role, Sample, SampleMeta};
use inkcommons_recognizer::Ink;
use serde_json::Value;

type P = (f64, f64);

/// Engine x-height at the test scale (body 0.42 engine units, scale 30).
const XH: f64 = 0.42 * 30.0;

/// Engine lines with their letter indices. `jitter` moves every boundary
/// between two letters of a stroke along the stroke by up to that many
/// x-heights of arc length, as a noisy alignment does.
fn lines(texts: &[&str], seeds: u64, jitter: f64) -> Vec<(String, Ink, Vec<Vec<u32>>)> {
    let features = FrenchHand::Traditionnelle.school_features().unwrap();
    let pen = CursiveOptions {
        variation: 0.4,
        ..features.pen()
    };
    let mut out = Vec::new();
    let mut state = 17u64;
    let mut uniform = move || {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (state >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0
    };
    for (i, text) in texts.iter().enumerate() {
        for seed in 0..seeds {
            let points = layout_school_with_options(
                text,
                100 * i as u64 + seed,
                &pen,
                &FrenchStyle::default(),
                &features,
            )
            .unwrap();
            let (ink, mut letters) = ink_of(&points, 30.0);
            for (stroke, l) in ink.strokes.iter().zip(letters.iter_mut()) {
                let mut arc = vec![0.0];
                for w in stroke.points.windows(2) {
                    let d = f64::from(w[1].x - w[0].x).hypot(f64::from(w[1].y - w[0].y));
                    arc.push(arc.last().unwrap() + d);
                }
                let original = l.clone();
                for k in 1..original.len() {
                    if original[k] == original[k - 1] {
                        continue;
                    }
                    let target = arc[k] + uniform() * jitter * XH;
                    let at = arc.partition_point(|&a| a < target).clamp(1, l.len() - 1);
                    if at < k {
                        (at..k).for_each(|j| l[j] = original[k]);
                    } else {
                        (k..at).for_each(|j| l[j] = original[k - 1]);
                    }
                }
            }
            out.push((text.to_string(), ink, letters));
        }
    }
    out
}

fn profile(lines: &[(String, Ink, Vec<Vec<u32>>)]) -> Value {
    let samples: Vec<Sample> = lines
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

/// Mean first stroke of the most frequent allograph of `c`.
fn mean(profile: &Value, c: char) -> Vec<P> {
    let allographs = profile["letters"][c.to_string()]["allographs"]
        .as_object()
        .unwrap_or_else(|| {
            panic!(
                "no allograph for {c}: {}",
                profile["letters"][c.to_string()]
            )
        });
    let best = allographs
        .values()
        .filter(|a| a["status"] == "ok")
        .max_by(|a, b| {
            a["frequency"]
                .as_f64()
                .unwrap()
                .total_cmp(&b["frequency"].as_f64().unwrap())
        })
        .unwrap();
    best["strokes"][0]["shape"]["mean"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| (p[0].as_f64().unwrap(), p[1].as_f64().unwrap()))
        .collect()
}

/// Arches of a path (y up, x-heights): times it climbs above 0.65 after
/// being below 0.35 or at the start, with the peak height of each.
fn arches(path: &[P]) -> Vec<f64> {
    let mut peaks = Vec::new();
    let mut low = true;
    for p in path {
        if low && p.1 > 0.65 {
            peaks.push(p.1);
            low = false;
        } else if !low && p.1 > *peaks.last().unwrap() {
            *peaks.last_mut().unwrap() = p.1;
        } else if p.1 < 0.35 {
            low = true;
        }
    }
    peaks
}

const JOINED: [&str; 6] = [
    "une nana mange une mine",
    "le moine nomme un ami",
    "minimum nul en main",
    "nous menons une mule",
    "un renne mine le sommet",
    "manie ennui ninon",
];
const ALONE: [&str; 2] = ["n m n m u e", "m n u e n m"];

#[test]
fn joined_letters_give_the_mean_of_the_isolated_letter_under_alignment_noise() {
    let alone = profile(&lines(&ALONE, 12, 0.0));
    let clean = profile(&lines(&JOINED, 3, 0.0));
    for jitter in [0.0, 0.3, 0.6, 0.9] {
        let joined = profile(&lines(&JOINED, 3, jitter));
        for c in ['n', 'm', 'u', 'e'] {
            let to_alone = dtw(&mean(&alone, c), &mean(&joined, c));
            let to_clean = dtw(&mean(&clean, c), &mean(&joined, c));
            eprintln!("{c} jitter {jitter}: DTW to alone {to_alone:.3}, to clean {to_clean:.3}");
            // A joined letter starts at the previous letter's valley, a
            // letter alone at its own lead-in: close, not identical.
            assert!(
                to_alone < 0.13,
                "{c} jitter {jitter}: DTW to alone {to_alone:.3}"
            );
            // Boundary noise of the alignment does not move the mean.
            assert!(
                to_clean < 0.035,
                "{c} jitter {jitter}: DTW to clean {to_clean:.3}"
            );
        }
    }
}

#[test]
fn mean_n_and_m_keep_their_arches_at_the_x_height() {
    for (texts, seeds) in [(&JOINED[..], 3), (&ALONE[..], 12)] {
        let p = profile(&lines(texts, seeds, 0.6));
        for (c, count) in [('n', 2), ('m', 3)] {
            let peaks = arches(&mean(&p, c));
            eprintln!("{c}: arches {peaks:.2?}");
            assert_eq!(peaks.len(), count, "{c}: arches {peaks:?}");
            for h in peaks {
                assert!((h - 1.0).abs() < 0.2, "{c}: arch peak {h:.2} x-heights");
            }
        }
    }
}

/// Height of a point in x-heights above the engine baseline.
fn height(p: &inkcommons_recognizer::Point) -> f64 {
    -f64::from(p.y) / XH
}

/// Give the stem of every `letter` to its neighbour in the same stroke, as
/// an alignment that cuts too early (`to_next`: a d cut after its bowl) or
/// too late (the l's stem counted with the letter before) does.
fn give_stems(lines: &mut [(String, Ink, Vec<Vec<u32>>)], letter: char, to_next: bool) {
    for (text, ink, letters) in lines.iter_mut() {
        let chars: Vec<char> = text.chars().collect();
        for (stroke, l) in ink.strokes.iter().zip(letters.iter_mut()) {
            let n = l.len();
            for k in 0..n {
                if chars[l[k] as usize] != letter {
                    continue;
                }
                let me = l[k];
                let first = k == 0 || l[k - 1] != me;
                if !first {
                    continue;
                }
                let end = (k..n).find(|&j| l[j] != me).unwrap_or(n);
                if to_next && end < n {
                    // From the start of the stem (the first point above the
                    // body) on, the points go to the next letter.
                    if let Some(at) = (k..end).find(|&j| height(&stroke.points[j]) > 1.1) {
                        let next = l[end];
                        (at..end).for_each(|j| l[j] = next);
                    }
                } else if !to_next && k > 0 {
                    // Up to the end of the stem, the points go to the letter before.
                    if let Some(at) = (k..end).rev().find(|&j| height(&stroke.points[j]) > 1.1) {
                        let prev = l[k - 1];
                        (k..=at).for_each(|j| l[j] = prev);
                    }
                }
            }
        }
    }
}

const STEMS: [&str; 6] = [
    "le dindon garde une salade",
    "du pain de seigle au melon",
    "il dit adieu au soldat",
    "un bidon plein de cidre",
    "le malade demande du lait",
    "la ville aide le pays",
];

fn top(path: &[P]) -> f64 {
    path.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max)
}

#[test]
fn a_stem_given_to_a_neighbour_comes_back_to_its_letter() {
    let clean = profile(&lines(&STEMS, 3, 0.0));
    for (letter, to_next) in [('d', true), ('l', false)] {
        let mut broken = lines(&STEMS, 3, 0.3);
        give_stems(&mut broken, letter, to_next);
        let p = profile(&broken);
        let (want, got) = (mean(&clean, letter), mean(&p, letter));
        let d = dtw(&want, &got);
        eprintln!(
            "{letter}: top {:.2} (clean {:.2}), DTW to clean {d:.3}",
            top(&got),
            top(&want)
        );
        assert!(
            top(&got) > 0.9 * top(&want),
            "{letter}: top {:.2}",
            top(&got)
        );
        // The l's entry is cut a little up from the previous join.
        assert!(d < 0.08, "{letter}: DTW to clean {d:.3}");
    }
}

/// Lines where i and u follow descenders and ascenders.
const AFTER_LOOPS: [&str; 6] = [
    "une pipe pique la jupe",
    "le gui du pays qui fuit",
    "une figue juste cuite",
    "il y a du riz au pigeon",
    "le guide lui dit oui",
    "jupiter suit le quai",
];

#[test]
fn i_and_u_peak_at_the_x_height_after_any_letter() {
    for jitter in [0.0, 0.6] {
        let p = profile(&lines(&AFTER_LOOPS, 3, jitter));
        for c in ['i', 'u'] {
            let peaks = arches(&mean(&p, c));
            eprintln!("{c} jitter {jitter}: peaks {peaks:.2?}");
            assert!(!peaks.is_empty(), "{c}: no peak");
            for h in peaks {
                assert!(
                    (h - 1.0).abs() < 0.1,
                    "{c} jitter {jitter}: peak {h:.2} x-heights"
                );
            }
        }
    }
}

#[test]
fn descender_letters_keep_their_loops_and_bowls() {
    let clean = profile(&lines(&AFTER_LOOPS, 3, 0.0));
    let noisy = profile(&lines(&AFTER_LOOPS, 3, 0.6));
    for c in ['p', 'g', 'q', 'j'] {
        let (want, got) = (mean(&clean, c), mean(&noisy, c));
        let low = |v: &[P]| v.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
        let d = dtw(&want, &got);
        eprintln!(
            "{c}: bottom {:.2} (clean {:.2}), top {:.2} (clean {:.2}), DTW {d:.3}",
            low(&got),
            low(&want),
            top(&got),
            top(&want)
        );
        assert!(
            (low(&got) - low(&want)).abs() < 0.15,
            "{c}: bottom {:.2}",
            low(&got)
        );
        assert!(
            (top(&got) - top(&want)).abs() < 0.1,
            "{c}: top {:.2}",
            top(&got)
        );
        assert!(d < 0.05, "{c}: DTW to clean {d:.3}");
    }
}

#[test]
fn templates_of_school_letters_give_way_to_the_school_glyph() {
    use inkcommons_graphometry::engine::{fit, letters};
    let texts: Vec<&str> = STEMS
        .iter()
        .chain(&AFTER_LOOPS)
        .chain(&JOINED)
        .copied()
        .collect();
    let p = profile(&lines(&texts, 2, 0.3));
    let templates = letters(&p);
    // The writer writes the school letters: the fit draws most of them with
    // the engine's own glyphs.
    let f = fit(&p);
    let kept: Vec<char> = f.style.letters.keys().copied().collect();
    eprintln!("{} templates, kept {kept:?}", templates.len());
    assert!(templates.len() >= 15, "{} templates", templates.len());
    assert!(kept.len() * 2 < templates.len(), "kept {kept:?}");
}
