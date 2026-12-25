//! Emit an in-memory Node fixture and independent native Rust answers.
use inkcommons_recognizer::decode::{BeamOptions, LanguageModel, OutputType, SymbolLm};
use inkcommons_recognizer::marks::MarkOrder;
use inkcommons_recognizer::{
    Augment, CtcRecognizer, Ink, Options, Point, Recognizer, Stroke, TTA_POOL,
};
use serde_json::json;
use sha2::{Digest, Sha256};

fn main() {
    let alphabet = "é\n<blank>\na\n";
    let mut header = json!({"__metadata__": {
        "architecture":"bilstm-ctc-v1", "layers":"1", "hidden":"2", "classes":"3", "inputs":"3",
        "features_version":"1", "step":"0.5", "baseline":"0", "slant":"0",
        "alphabet_sha256":hex::encode(Sha256::digest(alphabet)),
        "id":"test/random", "version":"1", "languages":"fr,en", "training_commit":"untrained"
    }});
    let mut seed = 7u32;
    let mut data = Vec::new();
    let mut tensor = |name: &str, shape: &[usize]| {
        let start = data.len();
        for _ in 0..shape.iter().product::<usize>() {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            data.extend(((seed >> 24) as f32 / 128.0 - 1.0).to_le_bytes());
        }
        header[name] = json!({"dtype":"F32","shape":shape,"data_offsets":[start, data.len()]});
    };
    for dir in ["forward", "backward"] {
        tensor(&format!("0.{dir}.Wi"), &[8, 3]);
        tensor(&format!("0.{dir}.Wh"), &[8, 2]);
        tensor(&format!("0.{dir}.bias"), &[8]);
    }
    tensor("head.weight", &[3, 4]);
    tensor("head.bias", &[3]);
    let mut bytes = serde_json::to_vec(&header).unwrap();
    bytes.resize(bytes.len().next_multiple_of(8), b' ');
    let weights = [(bytes.len() as u64).to_le_bytes().to_vec(), bytes, data].concat();

    let model = CtcRecognizer::from_bytes(&weights, alphabet.as_bytes()).unwrap();
    let xml =
        r#"<ink><traceGroup><trace>0 0, 0 1, 1 1</trace><trace>1 0</trace></traceGroup></ink>"#;
    let ink = inkcommons_inkml::read(xml).unwrap().ink;
    let options = Options::default();
    let beam = model.recognize(&ink, &options).unwrap();
    let greedy = model.recognize_greedy(&ink, &options).unwrap();
    let unigrams = "inkcommons-char-lm-v1\t-10\n-1\ta\n-1\té\n";
    let lm = format!("{unigrams}-10\taé\n0\téa\n");
    let language = LanguageModel::from_bytes(lm.as_bytes()).unwrap();
    let decode = |beam| model.recognize_with_beam(&ink, &options, beam).unwrap();
    let tuned = decode(BeamOptions {
        width: 4,
        lm: Some(&language),
        lm_weight: 0.35,
        word_bonus: 1.5,
        char_bonus: 1.0,
        ..Default::default()
    });
    // Load only the unigrams to independently check the Wasm suffix limit.
    let unigram = LanguageModel::from_bytes(unigrams.as_bytes()).unwrap();
    let custom = decode(BeamOptions {
        width: 2,
        lm: Some(&unigram),
        lm_weight: 0.65,
        word_bonus: -0.5,
        char_bonus: -0.25,
        ..Default::default()
    });
    // School order: two bodies, then two accents over the first one, one
    // over the whole-word body. Read in every mark order natively.
    let body = |x0: f32, x1: f32| -> Vec<[f32; 2]> {
        (0..=((x1 - x0) / 0.25) as usize)
            .map(|k| [x0 + 0.25 * k as f32, if k % 2 == 0 { 1.0 } else { 0.0 }])
            .collect()
    };
    let accent = |x: f32| vec![[x + 0.1, -0.5], [x, -0.3], [x - 0.1, -0.2]];
    let late = vec![body(0.0, 1.0), body(1.3, 4.0), accent(0.2), accent(2.0)];
    let late_ink = Ink {
        strokes: late
            .iter()
            .map(|s| Stroke {
                points: s.iter().map(|&[x, y]| Point::new(x, y)).collect(),
            })
            .collect(),
    };
    let read = |mode| {
        let options = Options {
            mark_order: mode,
            ..Default::default()
        };
        model.recognize(&late_ink, &options).unwrap()
    };
    let marks = json!({
        "strokes": late, "off": read(MarkOrder::Off),
        "default": read(MarkOrder::Strokes), "split": read(MarkOrder::Split)
    });
    // Output types decode without an LM. Types without words ignore it.
    let mut outputs = serde_json::Map::new();
    for output_type in OutputType::ALL {
        let options = Options {
            output_type,
            ..Default::default()
        };
        let greedy = model.recognize_greedy(&ink, &options).unwrap();
        let read = json!({"beam": model.recognize(&ink, &options).unwrap(), "greedy": greedy});
        outputs.insert(output_type.name().into(), read);
    }
    // The maths LM (ADR 0032): inline-math and alphanumeric use it with the
    // M2.7g defaults, every scalar scored by its own n-grams.
    let math_lm = "inkcommons-char-lm-v1\t-8\n-0.5\ta\n-3\taa\n";
    let maths = LanguageModel::from_bytes(math_lm.as_bytes()).unwrap();
    let mut math = serde_json::Map::new();
    for output_type in [OutputType::InlineMath, OutputType::Alphanumeric] {
        let options = Options {
            output_type,
            ..Default::default()
        };
        let beam = BeamOptions {
            symbol_lm: Some(SymbolLm {
                lm: &maths,
                order: 5,
                weight: 0.35,
                word_bonus: 0.0,
                char_bonus: 0.5,
                numeric_class: false,
            }),
            ..Default::default()
        };
        let read = model.recognize_with_beam(&ink, &options, beam).unwrap();
        math.insert(output_type.name().into(), json!(read));
    }
    // Test-time augmentation through the evaluation kit's call (`inkrec
    // batch --tta 5|3`, ADR 0053), without and with the LM.
    let mut tta = serde_json::Map::new();
    for spec in ["3", "5"] {
        let list = Augment::parse_list(spec).unwrap();
        let options = Options {
            max_candidates: 3,
            ..Default::default()
        };
        let read = |ink: &Ink, beam| {
            model
                .recognize_augmented(ink, &options, beam, &list, TTA_POOL)
                .unwrap()
        };
        let tuned = BeamOptions {
            width: 4,
            lm: Some(&language),
            lm_order: 4,
            lm_weight: 0.35,
            word_bonus: 1.5,
            char_bonus: 1.0,
            ..Default::default()
        };
        let reads = json!({
            "plain": read(&ink, BeamOptions::default()),
            "marks": read(&late_ink, BeamOptions::default()),
            "tuned": read(&late_ink, tuned),
        });
        tta.insert(spec.into(), reads);
    }
    // Debug runs (ADR 0029): the plain beam, the preview LM settings and
    // the school-order line, whose marks move.
    let traced = |ink: &Ink, options: &Options, beam| {
        let (result, debug) = model.recognize_debug(ink, options, beam).unwrap();
        json!({"result": result, "debug": debug})
    };
    let debug = json!({
        "plain": traced(&ink, &options, BeamOptions::default()),
        "tuned": traced(&ink, &options, BeamOptions {
            width: 4,
            lm: Some(&language),
            lm_order: 4,
            lm_weight: 0.35,
            word_bonus: 1.5,
            char_bonus: 1.0,
            ..Default::default()
        }),
        "marks": traced(&late_ink, &options, BeamOptions::default()),
    });
    println!(
        "{}",
        json!({
            "weights": weights, "alphabet": alphabet, "xml": xml, "beam": beam, "greedy": greedy,
            "lm": lm, "tuned": tuned, "custom": custom, "marks": marks, "outputs": outputs,
            "mathLm": math_lm, "math": math,
            "debug": debug, "tta": tta
        })
    );
}
