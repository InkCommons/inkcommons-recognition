use inkcommons_recognizer::decode::{Alphabet, BeamOptions, Decoder, LanguageModel, Lexicon};
use inkcommons_recognizer::preprocess::{preprocess, FeatureConfig};
use inkcommons_recognizer::{Ink, InkRange, Model, Point, Recognition, SpanKind, Stroke};
use std::collections::BTreeMap;

const IMPOSSIBLE: f32 = f32::NEG_INFINITY;

fn model() -> Model {
    Model {
        id: "test/ctc".into(),
        version: "1".into(),
    }
}

fn stroke(len: usize) -> Stroke {
    Stroke {
        points: (0..len).map(|p| Point::new(p as f32, 0.)).collect(),
    }
}

fn beam(alphabet: &str, logp: &[f32], options: BeamOptions<'_>) -> Recognition {
    let alphabet = Alphabet::from_bytes(alphabet.as_bytes()).unwrap();
    let frames = logp.len() / alphabet.classes().len();
    let ink = Ink {
        strokes: vec![stroke(frames)],
    };
    let map: Vec<_> = (0..frames as u32).map(|p| [0, p]).collect();
    let decoder = Decoder {
        alphabet: &alphabet,
        language: "und",
        model: &model(),
    };
    let result = decoder.beam_search(logp, &map, &ink, options).unwrap();
    result.validate_for(&ink).unwrap();
    result
}

fn forced(alphabet: &Alphabet, path: &str) -> Vec<f32> {
    path.chars()
        .flat_map(|c| {
            let label = (c != '_').then_some(c);
            assert!(alphabet.classes().contains(&label));
            alphabet
                .classes()
                .iter()
                .map(move |&x| if x == label { 0. } else { IMPOSSIBLE })
        })
        .collect()
}

#[test]
fn repeated_scalars_map_to_original_strokes_after_resampling() {
    let alphabet = Alphabet::from_bytes("é\r\n<blank>\r\n𝓐\r\n".as_bytes()).unwrap();
    assert_eq!(alphabet.blank(), 1);
    let decoder = Decoder {
        alphabet: &alphabet,
        language: "fr-FR",
        model: &model(),
    };
    let ink = Ink {
        strokes: vec![stroke(2), stroke(0), stroke(2)],
    };
    let saved = ink.clone();
    let map = preprocess(
        &ink,
        FeatureConfig {
            step: 0.25,
            ..Default::default()
        },
    )
    .unwrap()
    .index_map;
    let logp = forced(&alphabet, "éé_éééé𝓐𝓐_");
    let greedy = decoder.greedy(&logp, &map, &ink).unwrap();
    let beam = decoder
        .beam_search(&logp, &map, &ink, BeamOptions::default())
        .unwrap();
    assert_eq!(greedy, beam);
    assert_eq!(ink, saved);
    beam.validate_for(&ink).unwrap();
    assert_eq!(beam.language, "fr-FR");
    assert_eq!(beam.model, model());
    assert!(!beam.partial);
    let best = beam.best().unwrap();
    assert_eq!(best.text, "éé𝓐");
    assert_eq!(best.score, 1.);
    assert_eq!(best.spans.len(), 3);
    for (i, span) in best.spans.iter().enumerate() {
        assert_eq!(span.kind, SpanKind::Character);
        assert_eq!(span.chars, i as u32..i as u32 + 1);
    }
    let range = |stroke, start, end| InkRange { stroke, start, end };
    assert_eq!(best.spans[0].ink, [range(0, 0, 1)]);
    assert_eq!(best.spans[1].ink, [range(0, 1, 2), range(2, 0, 1)]);
    assert_eq!(best.spans[2].ink, [range(2, 0, 2)]);
}

#[test]
fn width_one_matches_greedy_for_all_short_matrices() {
    // Exhaust the product of deterministic, ambiguous and tied frame rows.
    let alphabet = Alphabet::from_bytes(b"a\n<blank>\nb").unwrap();
    let decoder = Decoder {
        alphabet: &alphabet,
        language: "en",
        model: &model(),
    };
    let ink = Ink {
        strokes: vec![stroke(4)],
    };
    let map = [[0, 0], [0, 1], [0, 2], [0, 3]];
    let rows = [
        [1., 0., 0.],
        [0., 1., 0.],
        [0., 0., 1.],
        [0.5, 0.5, 0.],
        [0.3, 0.3, 0.4],
        [0.4, 0.35, 0.25],
    ];
    let options = BeamOptions {
        width: 1,
        ..Default::default()
    };
    for len in 0..=4 {
        for mut code in 0..rows.len().pow(len) {
            let mut logp = Vec::new();
            let mut expected = String::new();
            let mut previous = None;
            for _ in 0..len {
                let i = code % rows.len();
                code /= rows.len();
                logp.extend(rows[i].map(f32::ln));
                let label = [Some('a'), None, Some('b'), Some('a'), Some('b'), Some('a')][i];
                if label != previous {
                    expected.extend(label);
                }
                previous = label;
            }
            let map = &map[..len as usize];
            let greedy = decoder.greedy(&logp, map, &ink).unwrap();
            assert_eq!(greedy.best().map_or("", |c| &c.text), expected);
            assert_eq!(
                decoder.beam_search(&logp, map, &ink, options).unwrap(),
                greedy
            );
        }
    }
}

#[test]
fn full_beam_matches_all_paths_and_their_best_alignments() {
    let rows = [
        [0.51, 0.28, 0.21],
        [0.43, 0.35, 0.22],
        [0.29, 0.16, 0.55],
        [0.13, 0.36, 0.51],
    ];
    let mut totals = BTreeMap::new();
    let mut best = BTreeMap::new();
    for mut code in 0..3_usize.pow(rows.len() as u32) {
        let mut path = Vec::new();
        let mut text = String::new();
        let mut prob = 1.;
        for row in rows {
            let class = code % 3;
            code /= 3;
            if class != 0 && path.last() != Some(&class) {
                text.push(['_', 'a', 'b'][class]);
            }
            path.push(class);
            prob *= row[class];
        }
        *totals.entry(text.clone()).or_insert(0.) += prob;
        let entry = best.entry(text).or_insert((0., vec![]));
        if prob > entry.0 {
            *entry = (prob, path);
        }
    }
    let norm = 1. - totals.remove("").unwrap();
    let logp: Vec<_> = rows.into_iter().flatten().map(f32::ln).collect();
    let options = BeamOptions {
        width: 100,
        max_candidates: 100,
        ..Default::default()
    };
    let result = beam("<blank>\na\nb", &logp, options);
    let alphabet = Alphabet::from_bytes(b"<blank>\na\nb").unwrap();
    let ink = Ink {
        strokes: vec![stroke(rows.len())],
    };
    let map = [[0, 0], [0, 1], [0, 2], [0, 3]];
    for c in result.candidates {
        let expected = totals.remove(&c.text).unwrap() / norm;
        assert!((c.score - f64::from(expected)).abs() < 1e-6);
        let mut path = vec![0; rows.len()];
        for (span, ch) in c.spans.iter().zip(c.text.chars()) {
            let r = span.ink[0];
            path[r.start as usize..r.end as usize].fill(if ch == 'a' { 1 } else { 2 });
        }
        assert_eq!(path, best[&c.text].1, "{}", c.text);
        // Check the standalone forced path against the same exhaustive oracle.
        let aligned = alphabet.force_align(&logp, &map, &ink, &c.text).unwrap();
        path.fill(0);
        for (run, ch) in aligned.frames.into_iter().zip(c.text.chars()) {
            path[run].fill(if ch == 'a' { 1 } else { 2 });
        }
        assert_eq!(path, best[&c.text].1, "{}", c.text);
    }
    assert!(totals.is_empty());
}

#[test]
fn full_forward_sum_can_reverse_pruned_ranking_before_top_n() {
    // Blank drops out at frame one. Without its paths a beats b, 0.2844 vs 0.2835.
    let logp = [0.29, 0.36, 0.35, 0.60, 0.19, 0.21].map(f32::ln);
    for n in 1..=2 {
        let options = BeamOptions {
            width: 2,
            max_candidates: n,
            ..Default::default()
        };
        let result = beam("<blank>\na\nb", &logp, options);
        assert_eq!(result.candidates.len(), n);
        assert_eq!(result.best().unwrap().text, "b");
        let expected = if n == 1 {
            1.
        } else {
            0.3444 / (0.3444 + 0.3395)
        };
        assert!((result.best().unwrap().score - expected).abs() < 1e-6);
    }
}

#[test]
fn no_reading_for_empty_or_blank_winners() {
    for logp in [&[][..], &[0., IMPOSSIBLE], &[0.99_f32.ln(), 0.01_f32.ln()]] {
        assert!(beam("<blank>\na", logp, BeamOptions::default())
            .candidates
            .is_empty());
    }
}

#[test]
fn lexicon_checks_word_boundaries_and_accepts_unknown_words_only_with_escape() {
    let symbols = "<blank>\né\nt\n \nc\na\nx";
    let alphabet = Alphabet::from_bytes(symbols.as_bytes()).unwrap();
    let words = Lexicon::new(["été", "cat"]).unwrap();
    let strict = BeamOptions {
        lexicon: Some(&words),
        ..Default::default()
    };
    let relaxed = BeamOptions {
        unknown_word_penalty: Some(2.),
        ..strict
    };
    let decode = |path, opts| beam(symbols, &forced(&alphabet, path), opts);
    assert_eq!(decode("été cat", strict).best().unwrap().text, "été cat");
    for path in ["ét cat", "été ca", "xax cat"] {
        assert!(decode(path, strict).candidates.is_empty());
        assert_eq!(decode(path, relaxed).best().unwrap().text, path);
    }
    for path in [" cat", "cat ", "cat _ cat"] {
        assert!(decode(path, strict).candidates.is_empty());
    }
    // A higher-scoring non-word loses to a known word. Escape pays once per word.
    let mut logp = forced(&alphabet, "cat");
    logp[2 * 7 + 2] = 0.4_f32.ln();
    logp[2 * 7 + 6] = 0.6_f32.ln();
    assert_eq!(beam(symbols, &logp, strict).candidates.len(), 1);
    let result = beam(symbols, &logp, relaxed);
    assert_eq!(result.best().unwrap().text, "cat");
    assert!((result.best().unwrap().score - 0.4 / (0.4 + 0.6 * (-2_f64).exp())).abs() < 1e-6);
}

#[test]
fn lm_uses_longest_suffix_and_charges_once_per_collapsed_scalar() {
    let lm = LanguageModel::from_bytes(
        "inkcommons-char-lm-v1\t-10\n-4\té\n-0.1\te\n-0.2\tcé\n-2\tce\n".as_bytes(),
    )
    .unwrap();
    let options = BeamOptions {
        lm: Some(&lm),
        lm_weight: 0.5,
        ..Default::default()
    };
    let logp = [
        0.,
        IMPOSSIBLE,
        IMPOSSIBLE,
        IMPOSSIBLE,
        IMPOSSIBLE,
        IMPOSSIBLE,
        0.,
        IMPOSSIBLE,
        IMPOSSIBLE,
        0.4_f32.ln(),
        IMPOSSIBLE,
        0.6_f32.ln(),
    ];
    let symbols = "c\né\n<blank>\ne";
    let result = beam(symbols, &logp, options);
    assert_eq!(result.best().unwrap().text, "cé");
    let expected = 0.4 / (0.4 + 0.6 * (-0.9_f64).exp());
    assert!((result.best().unwrap().score - expected).abs() < 1e-6);
    let unigram = BeamOptions {
        lm_order: 1,
        ..options
    };
    assert_eq!(beam(symbols, &logp, unigram).best().unwrap().text, "ce");
    let off = BeamOptions {
        lm_weight: 0.,
        ..options
    };
    assert_eq!(beam(symbols, &logp, off).best().unwrap().text, "ce");
}

#[test]
fn character_bonus_rewards_collapsed_scalars_once() {
    // Both paths start with éé (one scalar). Only the longer reading
    // emits a second é after the blank.
    let rows = [1., 0., 1., 0., 0., 1., 0.4, 0.6, 0., 1.].map(f32::ln);
    let options = BeamOptions {
        char_bonus: 1.,
        ..Default::default()
    };
    let result = beam("é\n<blank>", &rows, options);
    assert_eq!(result.best().unwrap().text, "éé");
    assert_eq!(result.candidates[1].text, "é");
    assert!((result.best().unwrap().score - 0.4 / (0.4 + 0.6 / 1_f64.exp())).abs() < 1e-6);
}

#[test]
fn insertion_bonus_counts_words_instead_of_frames() {
    let logp = [
        0.,
        IMPOSSIBLE,
        IMPOSSIBLE,
        IMPOSSIBLE,
        IMPOSSIBLE,
        0.4_f32.ln(),
        IMPOSSIBLE,
        0.6_f32.ln(),
        IMPOSSIBLE,
        IMPOSSIBLE,
        0.,
        IMPOSSIBLE,
    ];
    let options = BeamOptions {
        word_bonus: 1.,
        ..Default::default()
    };
    let result = beam("a\n \nb\n<blank>", &logp, options);
    assert_eq!(result.best().unwrap().text, "a b");
    assert_eq!(result.candidates[1].text, "ab");
    assert!((result.best().unwrap().score - 0.4 / (0.4 + 0.6 / 1_f64.exp())).abs() < 1e-6);
}

#[test]
fn language_scoring_uses_fallback_and_preserves_spaces() {
    let lm = LanguageModel::from_bytes(b"inkcommons-char-lm-v1\t-1001\r\n-1000\t \r\n").unwrap();
    let options = BeamOptions {
        lm: Some(&lm),
        ..Default::default()
    };
    let logp = [0.5_f32.ln(), 0.5_f32.ln(), IMPOSSIBLE];
    let result = beam("z\n \n<blank>", &logp, options);
    let best = result.best().unwrap();
    assert_eq!(best.text, " ");
    assert!((best.score - 1. / (1. + (-1_f64).exp())).abs() < 1e-6);
}

#[test]
fn rejects_malformed_sidecars() {
    for alphabet in [
        "a",
        "<blank>\na\na",
        "<blank>\n<blank>",
        "<blank>\ne\u{301}",
        "<blank>\n\n",
    ] {
        assert!(Alphabet::from_bytes(alphabet.as_bytes()).is_err());
    }
    assert!(Alphabet::from_bytes(b"<blank>\n\xff").is_err());
    assert!(LanguageModel::from_bytes(b"other-version\t-3").is_err());
    for tail in [
        "NaN",
        "1",
        "-3\n-1\t",
        "-3\n-1\ta\n-2\ta",
        "-3\n-inf\ta",
        "-3\n0\ta\tb",
        "-3\n-1",
    ] {
        let file = format!("inkcommons-char-lm-v1\t{tail}");
        assert!(LanguageModel::from_bytes(file.as_bytes()).is_err());
    }
    assert!(Lexicon::new(["two words"]).is_err());
    assert!(Lexicon::new([""]).is_err());
}

#[test]
fn rejects_bad_matrix_map_metadata_and_options() {
    let alphabet = Alphabet::from_bytes(b"<blank>\na").unwrap();
    let ink = Ink {
        strokes: vec![stroke(2)],
    };
    let decoder = Decoder {
        alphabet: &alphabet,
        language: "en",
        model: &model(),
    };
    let map = [[0, 0]];
    for row in [
        [0., f32::NAN],
        [IMPOSSIBLE, IMPOSSIBLE],
        [1., 0.],
        [0., f32::INFINITY],
    ] {
        assert!(decoder.greedy(&row, &map, &ink).is_err());
    }
    assert!(decoder.greedy(&[0.], &map, &ink).is_err());
    let blank = [0., IMPOSSIBLE];
    for bad in [[0, 2], [1, 0], [0, u32::MAX]] {
        assert!(decoder.greedy(&blank, &[bad], &ink).is_err());
    }
    assert!(decoder
        .greedy(&blank.repeat(2), &[[0, 1], [0, 0]], &ink)
        .is_err());
    for opts in [
        BeamOptions {
            width: 0,
            ..Default::default()
        },
        BeamOptions {
            lm_order: 0,
            ..Default::default()
        },
        BeamOptions {
            lm_weight: f32::NAN,
            ..Default::default()
        },
        BeamOptions {
            word_bonus: f32::INFINITY,
            ..Default::default()
        },
        BeamOptions {
            char_bonus: f32::NAN,
            ..Default::default()
        },
        BeamOptions {
            unknown_word_penalty: Some(-1.),
            ..Default::default()
        },
    ] {
        assert!(decoder.beam_search(&blank, &map, &ink, opts).is_err());
    }
    let invalid = Decoder {
        language: "bad_tag",
        ..decoder
    };
    assert!(invalid.greedy(&blank, &map, &ink).is_err());
}

#[test]
fn prune_only_after_merging_paths_to_the_same_prefix() {
    // At frame two, b and ab beat each individual path to a. Together the
    // blank-a, a-blank and a-a paths win, so ab should leave the beam.
    let logp = [0.52, 0.48, 0., 0.24, 0.25, 0.51].map(f32::ln);
    let options = BeamOptions {
        width: 2,
        ..Default::default()
    };
    let result = beam("<blank>\na\nb", &logp, options);
    assert_eq!(result.candidates.len(), 2);
    assert_eq!(result.candidates[0].text, "a");
    assert_eq!(result.candidates[1].text, "b");
}

#[test]
fn forced_alignment_optimizes_the_entire_target_and_keeps_nonblank_runs() {
    // Greedy emits just b. For ab, _abb_ (0.2268) beats abbb_ (0.1188).
    let alphabet = Alphabet::from_bytes(b"a\n<blank>\nb").unwrap();
    let scores = [
        [0.30, 0.70, 0.00],
        [0.45, 0.00, 0.55],
        [0.00, 0.10, 0.90],
        [0.00, 0.20, 0.80],
        [0.00, 1.00, 0.00],
    ]
    .as_flattened()
    .iter()
    .map(|p: &f32| p.ln())
    .collect::<Vec<_>>();
    let ink = Ink {
        strokes: vec![stroke(16)],
    };
    let map = [[0, 0], [0, 2], [0, 8], [0, 11], [0, 15]];
    let alignment = alphabet.force_align(&scores, &map, &ink, "ab").unwrap();
    assert_eq!(alignment.frames, [1..2, 2..4]);
    // Forced _abb_ against the frame-wise best a?b b b _: one frame differs.
    let confidence = alignment.confidence.as_ref().unwrap();
    let margin = ((0.45f64 / 0.55).ln() / 5.0) as f32;
    assert!(
        (confidence.frame_margin - margin).abs() < 1e-6,
        "{confidence:?}"
    );
    assert!((confidence.characters[0] - 0.45).abs() < 1e-6);
    assert!((confidence.characters[1] - 0.85).abs() < 1e-6);
    assert_eq!(
        alignment.spans[0].ink,
        [InkRange {
            stroke: 0,
            start: 0,
            end: 5
        }]
    );
    assert_eq!(
        alignment.spans[1].ink,
        [InkRange {
            stroke: 0,
            start: 5,
            end: 16
        }]
    );
}

#[test]
fn forced_repeats_spaces_and_marks_cover_the_original_traces() {
    let alphabet = Alphabet::from_bytes("é\n<blank>\n \n𝓐".as_bytes()).unwrap();
    let ink = Ink {
        strokes: vec![
            stroke(15),
            stroke(0),
            stroke(5),
            Stroke {
                points: vec![Point::new(9., 0.); 2],
            },
        ],
    };
    let saved = ink.clone();
    let map = [
        [0, 0],
        [0, 1],
        [0, 1],
        [0, 4],
        [0, 6],
        [0, 9],
        [0, 14],
        [2, 0],
        [2, 1],
        [2, 4],
        [3, 0],
    ];
    let scores = forced(&alphabet, "_éé__é _𝓐__");
    let text = "éé 𝓐";
    let alignment = alphabet.force_align(&scores, &map, &ink, text).unwrap();
    assert_eq!(alignment.frames, [1..3, 5..6, 6..7, 8..9]);
    let range = |stroke, start, end| InkRange { stroke, start, end };
    let spans = alignment.spans;
    assert_eq!(spans.len(), 4);
    assert_eq!(spans[0].ink, [range(0, 0, 5)]);
    assert_eq!(spans[1].ink, [range(0, 5, 15), range(3, 0, 2)]);
    assert_eq!(spans[2].ink, [range(0, 14, 15)]);
    assert_eq!(spans[3].ink, [range(2, 0, 5)]);
    for (i, span) in spans.iter().enumerate() {
        assert_eq!(span.kind, SpanKind::Character);
        assert_eq!(span.chars, i as u32..i as u32 + 1);
    }
    assert_eq!(ink, saved);
}

#[test]
fn forced_runs_can_cross_lifts_and_share_a_resampled_point() {
    let alphabet = Alphabet::from_bytes(b"a\nb\n<blank>\n ").unwrap();
    let ink = Ink {
        strokes: vec![stroke(3), stroke(4)],
    };
    let map = [[0, 2], [1, 0], [1, 0]];
    let scores = forced(&alphabet, "aab");
    let a = alphabet.force_align(&scores, &map, &ink, "ab").unwrap();
    let range = |stroke, start, end| InkRange { stroke, start, end };
    assert_eq!(a.frames, [0..2, 2..3]);
    assert_eq!(a.spans[0].ink, [range(0, 0, 3), range(1, 0, 1)]);
    assert_eq!(a.spans[1].ink, [range(1, 0, 4)]);
    let spaces = alphabet
        .force_align(&forced(&alphabet, " _ "), &map, &ink, "  ")
        .unwrap();
    assert_eq!(spaces.frames, [0..1, 2..3]);
    assert_eq!(spaces.spans[1].ink, [range(1, 0, 4)]);
}

#[test]
fn forced_alignment_rejects_bad_inputs_and_unreachable_final_states() {
    let alphabet = Alphabet::from_bytes(b"a\nb\n<blank>").unwrap();
    let ink = Ink {
        strokes: vec![stroke(3)],
    };
    let map = [[0, 0], [0, 1], [0, 2]];
    let valid = forced(&alphabet, "a_a");
    for text in ["", "c", "a ", "aba", "aaa"] {
        assert!(alphabet.force_align(&valid, &map, &ink, text).is_err());
    }
    // Enough frames for aa, but a blank is impossible at t=1.
    assert!(alphabet
        .force_align(&forced(&alphabet, "aaa"), &map, &ink, "aa")
        .is_err());
    assert!(alphabet
        .force_align(&valid[..6], &map[..2], &ink, "aa")
        .is_err());
    assert!(alphabet.force_align(&[], &[], &ink, "a").is_err());
    assert!(alphabet.force_align(&valid, &map[..2], &ink, "a").is_err());
    assert!(alphabet
        .force_align(&valid, &[[0, 0], [0, 2], [0, 1]], &ink, "aa")
        .is_err());
    assert!(alphabet
        .force_align(&valid, &[[0, 0], [0, 1], [0, 3]], &ink, "aa")
        .is_err());
    assert!(alphabet
        .force_align(&[f32::NAN; 9], &map, &ink, "aa")
        .is_err());
    let mut invalid = ink.clone();
    invalid.strokes[0].points[0].x = f32::NAN;
    assert!(alphabet.force_align(&valid, &map, &invalid, "aa").is_err());
    assert!(alphabet
        .force_align(
            &[0.; 3].repeat(6000),
            &[[0, 0]; 6000],
            &ink,
            &"ab".repeat(3000)
        )
        .is_err());
}

#[test]
fn n_best_scores_are_forced_ctc_scores_plus_language_terms() {
    let lm = LanguageModel::from_bytes(
        "inkcommons-char-lm-v1\t-3\n-0.5\ta\n-1\tb\n-0.2\tab\n-2\t \n".as_bytes(),
    )
    .unwrap();
    let alphabet = Alphabet::from_bytes("a\nb\n \n1\n<blank>\n".as_bytes()).unwrap();
    // A seeded pseudo-random 6-frame matrix, normalised per row. The digit
    // exercises the numeric class scoring of ADR 0026.
    let mut state = 12345_u64;
    let mut logp = Vec::new();
    for _ in 0..6 {
        let row: Vec<f32> = (0..5)
            .map(|_| {
                state = state
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                0.05 + (state >> 40) as f32 / (1u64 << 24) as f32
            })
            .collect();
        let sum: f32 = row.iter().sum();
        logp.extend(row.iter().map(|p| (p / sum).ln()));
    }
    let options = BeamOptions {
        width: 8,
        max_candidates: 8,
        lm: Some(&lm),
        lm_order: 2,
        lm_weight: 0.35,
        word_bonus: 1.5,
        char_bonus: 1.0,
        ..Default::default()
    };
    let n_best = alphabet.n_best(&logp, options).unwrap();
    assert!(n_best.len() > 3);
    assert!(n_best.windows(2).all(|w| w[0].1 >= w[1].1));
    for (text, score) in &n_best {
        let forced = alphabet.ctc_score(&logp, text).unwrap();
        let language = options.language_score(text).unwrap();
        assert!((forced + language - score).abs() < 1e-4, "{text}");
    }
    // Empty text is the all-blank path; too many labels are impossible.
    let blank: f64 = logp.chunks(5).map(|r| f64::from(r[4])).sum();
    assert!(n_best.iter().any(|(t, _)| t.contains('1')));
    assert!((alphabet.ctc_score(&logp, "").unwrap() - blank).abs() < 1e-9);
    assert_eq!(
        alphabet.ctc_score(&logp, "abababa").unwrap(),
        f64::NEG_INFINITY
    );
    assert!(alphabet.ctc_score(&logp, "z").is_err());
    assert!(alphabet.ctc_score(&logp[..6], "a").is_err());
    let lexicon = Lexicon::new(["ab"]).unwrap();
    let with_lexicon = BeamOptions {
        lexicon: Some(&lexicon),
        ..options
    };
    assert!(with_lexicon.language_score("ab").is_err());
}
