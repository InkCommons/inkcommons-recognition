//! Output types: class masks, word resources and numeric LM scoring.
use inkcommons_recognizer::decode::{
    Alphabet, BeamOptions, Decoder, LanguageModel, Lexicon, OutputType, NUMERIC_LOG_PROB,
};
use inkcommons_recognizer::{Ink, Model, Point, Recognition, Stroke};

const ALPHABET: &str = "l\n1\no\n0\n+\n<blank>\n";

fn decode(logp: &[f32], options: BeamOptions<'_>) -> Recognition {
    let alphabet = Alphabet::from_bytes(ALPHABET.as_bytes()).unwrap();
    let frames = logp.len() / alphabet.classes().len();
    let ink = Ink {
        strokes: vec![Stroke {
            points: (0..frames).map(|p| Point::new(p as f32, 0.)).collect(),
        }],
    };
    let map: Vec<_> = (0..frames as u32).map(|p| [0, p]).collect();
    let model = Model {
        id: "test/output".into(),
        version: "1".into(),
    };
    let decoder = Decoder {
        alphabet: &alphabet,
        language: "fr",
        model: &model,
    };
    let result = decoder.beam_search(logp, &map, &ink, options).unwrap();
    result.validate_for(&ink).unwrap();
    result
}

fn best(result: &Recognition) -> &str {
    result.best().map_or("", |c| c.text.as_str())
}

/// Two frames where a letter is slightly more likely than the digit that
/// looks like it: l or 1, then o or 0. Columns follow [ALPHABET].
fn ambiguous(letter: f32) -> Vec<f32> {
    let digit = 1. - letter;
    [
        [letter, digit, 0., 0., 0., 0.],
        [0., 0., letter, digit, 0., 0.],
    ]
    .concat()
    .into_iter()
    .map(f32::ln)
    .collect()
}

fn greedy(output_type: OutputType) -> BeamOptions<'static> {
    BeamOptions {
        width: 1,
        output_type,
        ..Default::default()
    }
}

#[test]
fn masks_apply_to_greedy_and_beam_with_spans() {
    let logp = ambiguous(0.6);
    for width in [1, 16] {
        let options = |output_type| BeamOptions {
            width,
            output_type,
            ..Default::default()
        };
        assert_eq!(best(&decode(&logp, options(OutputType::Auto))), "lo");
        assert_eq!(best(&decode(&logp, options(OutputType::Text))), "lo");
        let number = decode(&logp, options(OutputType::Number));
        assert_eq!(best(&number), "10");
        let spans = &number.best().unwrap().spans;
        assert_eq!(spans.len(), 2);
        assert_eq!((spans[0].ink[0].start, spans[1].ink[0].start), (0, 1));
        assert_eq!(
            best(&decode(&logp, options(OutputType::Alphanumeric))),
            "lo"
        );
        assert_eq!(best(&decode(&logp, options(OutputType::InlineMath))), "lo");
    }
    // Scores are normalised over the returned candidates as before.
    let number = decode(
        &logp,
        BeamOptions {
            output_type: OutputType::Number,
            ..Default::default()
        },
    );
    assert_eq!(number.candidates.len(), 1);
    assert_eq!(number.best().unwrap().score, 1.);
}

#[test]
fn auto_is_unchanged_by_default() {
    let logp = ambiguous(0.6);
    assert_eq!(
        decode(&logp, BeamOptions::default()),
        decode(
            &logp,
            BeamOptions {
                output_type: OutputType::Auto,
                ..Default::default()
            }
        )
    );
    assert_eq!(
        decode(&logp, greedy(OutputType::Auto)),
        decode(
            &logp,
            BeamOptions {
                width: 1,
                ..Default::default()
            }
        )
    );
}

#[test]
fn masked_classes_are_never_emitted() {
    // Only + has mass besides the blank: Number may not read it alone.
    let logp: Vec<f32> = [0., 0., 0., 0., 0.9, 0.1].map(f32::ln).to_vec();
    assert_eq!(best(&decode(&logp, greedy(OutputType::Auto))), "+");
    assert_eq!(best(&decode(&logp, greedy(OutputType::Number))), "+");
    assert!(decode(&logp, greedy(OutputType::Text))
        .candidates
        .is_empty());
    assert!(decode(&logp, greedy(OutputType::Alphanumeric))
        .candidates
        .is_empty());
    let alphabet = Alphabet::from_bytes(ALPHABET.as_bytes()).unwrap();
    assert_eq!(
        alphabet.allowed(OutputType::Text),
        [true, false, true, false, false, true]
    );
    assert_eq!(
        alphabet.allowed(OutputType::Number),
        [false, true, false, true, true, true]
    );
}

#[test]
fn types_without_words_ignore_the_lexicon_and_lm() {
    let lexicon = Lexicon::new(["lo"]).unwrap();
    let lm = LanguageModel::from_bytes(b"inkcommons-char-lm-v1\t-20\n-0.1\tl\n-0.1\to\n").unwrap();
    // The model prefers the digits, the word resources prefer the letters.
    let logp = ambiguous(0.4);
    let words = BeamOptions {
        lexicon: Some(&lexicon),
        lm: Some(&lm),
        ..Default::default()
    };
    assert_eq!(best(&decode(&logp, words)), "lo");
    for output_type in [OutputType::Number, OutputType::InlineMath] {
        let options = BeamOptions {
            output_type,
            ..words
        };
        assert_eq!(best(&decode(&logp, options)), "10");
    }
    // Text keeps the resources and masks the digits.
    let text = BeamOptions {
        output_type: OutputType::Text,
        ..words
    };
    assert_eq!(best(&decode(&logp, text)), "lo");
}

#[test]
fn the_lm_scores_digits_as_one_class_in_auto() {
    // A prose LM: digits fall back to a very low probability.
    let lm =
        LanguageModel::from_bytes(b"inkcommons-char-lm-v1\t-12\n-3\tl\n-3\to\n-0.5\tlo\n").unwrap();
    let options = BeamOptions {
        lm: Some(&lm),
        lm_weight: 1.,
        ..Default::default()
    };
    // The optical model prefers the digits. With the fallback (-12 each)
    // the LM would force "lo"; scored as a class the digits survive.
    let logp = ambiguous(0.3);
    let result = decode(&logp, options);
    assert_eq!(best(&result), "10");
    let (p, q) = (0.3_f64.ln(), 0.7_f64.ln());
    let digits = 2. * q + 2. * NUMERIC_LOG_PROB;
    // lo, l0 (a digit after a letter pays the LM fallback -12) and 1o (o
    // backs off past the number to its unigram -3).
    let others = [
        2. * p - 3. - 0.5,
        p + q - 3. - 12.,
        q + p + NUMERIC_LOG_PROB - 3.,
    ];
    let expected = 1. / (1. + others.iter().map(|s| (s - digits).exp()).sum::<f64>());
    assert!((result.best().unwrap().score - expected).abs() < 1e-6);
    // A clear letter reading still wins with the LM.
    assert_eq!(best(&decode(&ambiguous(0.6), options)), "lo");
}

#[test]
fn letters_after_a_number_back_off_past_it() {
    // Without the cut, "1o" would match the context "1" and score -0.1 for o.
    let lm =
        LanguageModel::from_bytes(b"inkcommons-char-lm-v1\t-12\n-3\to\n-0.1\t1o\n-1\tl\n").unwrap();
    let options = BeamOptions {
        lm: Some(&lm),
        lm_weight: 1.,
        ..Default::default()
    };
    // Frame 1 reads 1 for certain, frame 2 is o or 0 at equal odds.
    let logp: Vec<f32> = [[0., 1., 0., 0., 0., 0.], [0., 0., 0.5, 0.5, 0., 0.]]
        .concat()
        .into_iter()
        .map(f32::ln)
        .collect();
    let result = decode(&logp, options);
    // o pays -3 (no context), 0 pays the class score: the digit wins.
    assert_eq!(best(&result), "10");
    let expected = 1. / (1. + (-3. - NUMERIC_LOG_PROB).exp());
    assert!((result.best().unwrap().score - expected).abs() < 1e-6);
}

#[test]
fn a_digit_inside_a_word_keeps_the_lm_score() {
    // After the letter l, the LM decides between o and 0 as before: the
    // prose LM gives 0 its fallback, so the word stays a word.
    let lm = LanguageModel::from_bytes(b"inkcommons-char-lm-v1\t-12\n-1\tl\n-3\to\n").unwrap();
    let options = BeamOptions {
        lm: Some(&lm),
        lm_weight: 1.,
        ..Default::default()
    };
    let logp: Vec<f32> = [[1., 0., 0., 0., 0., 0.], [0., 0., 0.3, 0.7, 0., 0.]]
        .concat()
        .into_iter()
        .map(f32::ln)
        .collect();
    let result = decode(&logp, options);
    assert_eq!(best(&result), "lo");
    let expected = 1. / (1. + (0.7_f64.ln() - 12. - (0.3_f64.ln() - 3.)).exp());
    assert!((result.best().unwrap().score - expected).abs() < 1e-6);
    // The same digit at the start of a token is scored as a number.
    let logp: Vec<f32> = [0., 0., 0.3, 0.7, 0., 0.].map(f32::ln).to_vec();
    assert_eq!(best(&decode(&logp, options)), "0");
}

#[test]
fn the_numeric_log_prob_is_an_option() {
    let lm =
        LanguageModel::from_bytes(b"inkcommons-char-lm-v1\t-12\n-3\to\n-0.1\t1o\n-1\tl\n").unwrap();
    let options = |numeric_log_prob| BeamOptions {
        lm: Some(&lm),
        lm_weight: 1.,
        numeric_log_prob,
        ..Default::default()
    };
    assert_eq!(BeamOptions::default().numeric_log_prob, NUMERIC_LOG_PROB);
    // "10": 1 and 0 are each scored by the class value.
    for value in [NUMERIC_LOG_PROB, -1., -5.] {
        let score = options(value).language_score("10").unwrap();
        assert!((score - 2. * value).abs() < 1e-12, "{value}");
    }
    // Frame 2 is o or 0 at equal odds: o pays -3, 0 pays the class value.
    let logp: Vec<f32> = [[0., 1., 0., 0., 0., 0.], [0., 0., 0.5, 0.5, 0., 0.]]
        .concat()
        .into_iter()
        .map(f32::ln)
        .collect();
    assert_eq!(best(&decode(&logp, options(-2.))), "10");
    assert_eq!(best(&decode(&logp, options(-4.))), "1o");
    for invalid in [0.5, f64::NAN, f64::NEG_INFINITY] {
        assert!(options(invalid).validate().is_err());
    }
    assert!(options(0.).validate().is_ok());
}
