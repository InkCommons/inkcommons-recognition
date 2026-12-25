//! The C functions against direct Rust calls, with seeded untrained models
//! written to a temporary directory.
use inkcommons::*;
use inkcommons_math::Symbol;
use inkcommons_recognizer::decode::{BeamOptions, LanguageModel};
use inkcommons_recognizer::math_parse::Rescoring;
use inkcommons_recognizer::math_prior::LatexPrior;
use inkcommons_recognizer::page::{
    analyze_page, recognize_math_region_rescored, recognize_math_system, PageOptions,
};
use inkcommons_recognizer::stroke_graph::{pair_labels, CONTEXT_FEATURES, PAIR_FEATURES};
use inkcommons_recognizer::symbol_mlp::{StrokeModel, SymbolMlp, SYMBOL_MLP_ARCHITECTURE};
use inkcommons_recognizer::{
    Augment, CtcRecognizer, Ink, Model, Options, Point, Stroke, Tta, TTA_POOL,
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};

fn xorshift(seed: &mut u32) -> u32 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 17;
    *seed ^= *seed << 5;
    *seed
}

fn safetensors(header: Value, data: Vec<u8>) -> Vec<u8> {
    let mut bytes = serde_json::to_vec(&header).unwrap();
    bytes.resize(bytes.len().next_multiple_of(8), b' ');
    [(bytes.len() as u64).to_le_bytes().to_vec(), bytes, data].concat()
}

const ALPHABET: &str = "é\n<blank>\na\n";

/// The random bilstm-ctc-v1 model of the WebAssembly smoke test.
fn ctc_weights() -> Vec<u8> {
    let mut header = json!({"__metadata__": {
        "architecture":"bilstm-ctc-v1", "layers":"1", "hidden":"2", "classes":"3", "inputs":"3",
        "features_version":"1", "step":"0.5", "baseline":"0", "slant":"0",
        "alphabet_sha256":hex::encode(Sha256::digest(ALPHABET)),
        "id":"test/random", "version":"1", "languages":"fr,en", "training_commit":"untrained"
    }});
    let mut seed = 7u32;
    let mut data = Vec::new();
    let mut tensor = |name: &str, shape: &[usize]| {
        let start = data.len();
        for _ in 0..shape.iter().product::<usize>() {
            data.extend(((xorshift(&mut seed) >> 24) as f32 / 128.0 - 1.0).to_le_bytes());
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
    safetensors(header, data)
}

/// A two-layer symbol-mlp-v1 file, as in the maths smoke test.
fn mlp(seed: &mut u32, inputs: usize, classes: usize, kind: &str) -> Vec<u8> {
    let hidden = 8;
    let mut data = Vec::new();
    let mut header = json!({"__metadata__": {
        "architecture": SYMBOL_MLP_ARCHITECTURE, "activation": "relu", "layers": "2",
        "inputs": inputs.to_string(), "classes": classes.to_string(),
        "features": "inkcommons-stroke-graph", "features_version": "1", "kind": kind,
    }});
    for (layer, rows, cols) in [(0, hidden, inputs), (1, classes, hidden)] {
        for (name, len, shape) in [
            ("weight", rows * cols, vec![rows, cols]),
            ("bias", rows, vec![rows]),
        ] {
            let start = data.len();
            for _ in 0..len {
                data.extend(((xorshift(seed) >> 24) as f32 / 256. - 0.5).to_le_bytes());
            }
            header[format!("{layer}.{name}")] =
                json!({"dtype": "F32", "shape": shape, "data_offsets": [start, data.len()]});
        }
    }
    let header = serde_json::to_vec(&header).unwrap();
    [(header.len() as u64).to_le_bytes().to_vec(), header, data].concat()
}

const LM: &str = "inkcommons-char-lm-v1\t-10\n-1\ta\n-1\té\n-10\taé\n0\téa\n";
const PRIOR: [&str; 3] = ["x ^ { 2 } + 1", "x + 1 = 2", "\\frac { 1 } { 2 }"];

struct Files {
    dir: PathBuf,
}

impl Drop for Files {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl Files {
    fn new(name: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("inkcommons-capi-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let write = |file: &str, bytes: &[u8]| std::fs::write(dir.join(file), bytes).unwrap();
        write("model.safetensors", &ctc_weights());
        write("model.alphabet.txt", ALPHABET.as_bytes());
        write("fr.lm", LM.as_bytes());
        let mut seed = 7u32;
        let labels = pair_labels();
        let pairs_alphabet: String = labels.iter().map(|l| format!("{l}\n")).collect();
        let context_alphabet: String = Symbol::all().map(|s| format!("{}\n", s.latex())).collect();
        write(
            "pairs.safetensors",
            &mlp(&mut seed, PAIR_FEATURES, labels.len(), "pairs"),
        );
        write("pairs.alphabet.txt", pairs_alphabet.as_bytes());
        let context = mlp(
            &mut seed,
            CONTEXT_FEATURES,
            Symbol::all().count(),
            "context",
        );
        write("context.safetensors", &context);
        write("context.alphabet.txt", context_alphabet.as_bytes());
        write("prior.tsv", LatexPrior::build(PRIOR).to_text().as_bytes());
        Self { dir }
    }

    fn path(&self, file: &str) -> String {
        self.dir.join(file).to_str().unwrap().to_owned()
    }

    fn load_request(&self) -> Value {
        json!({
            "version": 1,
            "text": {"weights": self.path("model.safetensors"), "lm": {"fr": self.path("fr.lm")}},
            "math": {
                "pairs": self.path("pairs.safetensors"),
                "pairsAlphabet": self.path("pairs.alphabet.txt"),
                "context": self.path("context.safetensors"),
                "contextAlphabet": self.path("context.alphabet.txt"),
                "id": "test/random", "modelVersion": "1",
                "prior": self.path("prior.tsv"), "priorWeight": 4.0,
            },
        })
    }

    fn read(&self, file: &str) -> Vec<u8> {
        std::fs::read(self.dir.join(file)).unwrap()
    }

    fn stroke_model(&self) -> StrokeModel {
        let mlp = |w: &str, a: &str| SymbolMlp::from_bytes(&self.read(w), &self.read(a)).unwrap();
        StrokeModel::new(
            mlp("pairs.safetensors", "pairs.alphabet.txt"),
            mlp("context.safetensors", "context.alphabet.txt"),
        )
        .unwrap()
    }
}

type Call = unsafe extern "C" fn(
    *const InkcommonsEngine,
    *const u8,
    usize,
    *mut *mut u8,
    *mut usize,
) -> i32;

/// Status and parsed reply, with the reply released.
fn reply_of(f: impl FnOnce(*mut *mut u8, *mut usize) -> i32) -> (i32, Value) {
    let (mut ptr, mut len) = (null_mut(), 0usize);
    let code = f(&mut ptr, &mut len);
    assert!(!ptr.is_null());
    // SAFETY: the library wrote a reply of this length.
    let value = serde_json::from_slice(unsafe { std::slice::from_raw_parts(ptr, len) }).unwrap();
    // SAFETY: released once, unmodified.
    unsafe { inkcommons_reply_free(ptr, len) };
    (code, value)
}

fn invoke(f: Call, engine: *const InkcommonsEngine, request: &Value) -> (i32, Value) {
    let bytes = serde_json::to_vec(request).unwrap();
    // SAFETY: valid request bytes and output pointers.
    reply_of(|p, n| unsafe { f(engine, bytes.as_ptr(), bytes.len(), p, n) })
}

fn load(request: &Value) -> (i32, Value, *mut InkcommonsEngine) {
    let bytes = serde_json::to_vec(request).unwrap();
    let mut engine = null_mut();
    // SAFETY: valid request bytes and output pointers.
    let (code, value) = reply_of(|p, n| unsafe {
        inkcommons_engine_load(bytes.as_ptr(), bytes.len(), &mut engine, p, n)
    });
    (code, value, engine)
}

fn stroke(xy: &[[f32; 2]]) -> Stroke {
    Stroke {
        points: xy.iter().map(|&[x, y]| Point::new(x, y)).collect(),
    }
}

/// Flat channels of `ink`, without time or pressure.
fn flat(ink: &Ink) -> Value {
    let mut offsets = vec![0];
    let (mut x, mut y) = (Vec::new(), Vec::new());
    for s in &ink.strokes {
        for p in &s.points {
            x.push(p.x);
            y.push(p.y);
        }
        offsets.push(x.len());
    }
    json!({"flat": {"x": x, "y": y, "offsets": offsets}})
}

fn formula() -> Ink {
    // x^2 + 1: a cross, a small 2 up right, a plus and a one.
    Ink {
        strokes: [
            vec![[0., 0.], [5., 6.]],
            vec![[5., 0.], [0., 6.]],
            vec![[6., -4.], [8., -5.], [7., -2.], [9., -2.]],
            vec![[12., 3.], [17., 3.]],
            vec![[14.5, 0.5], [14.5, 5.5]],
            vec![[21., 0.], [21., 6.]],
        ]
        .iter()
        .map(|s| stroke(s))
        .collect(),
    }
}

fn word() -> Ink {
    Ink {
        strokes: vec![stroke(&[[0., 0.], [0., 1.], [1., 1.]]), stroke(&[[1., 0.]])],
    }
}

#[test]
fn reports_the_abi_version() {
    assert_eq!(inkcommons_abi_version(), ABI_VERSION);
    assert_eq!(ABI_VERSION, 1);
}

#[test]
fn text_and_math_equal_direct_rust_calls() {
    let files = Files::new("parity");
    let (code, summary, engine) = load(&files.load_request());
    assert_eq!(code, OK, "{summary}");
    assert_eq!(summary["text"]["languages"], json!(["fr"]));
    assert_eq!(summary["math"]["prior"], json!(true));

    let model = CtcRecognizer::from_bytes(
        &files.read("model.safetensors"),
        &files.read("model.alphabet.txt"),
    )
    .unwrap();
    let lm = LanguageModel::from_bytes(LM.as_bytes()).unwrap();
    let options = Options {
        languages: vec!["fr".into()],
        max_candidates: 4,
        ..Default::default()
    };
    let beam = BeamOptions {
        width: 4,
        lm: Some(&lm),
        lm_order: 4,
        lm_weight: 0.35,
        word_bonus: 1.5,
        char_bonus: 1.0,
        ..Default::default()
    };
    let ink = word();
    let expected =
        serde_json::to_value(model.recognize_with_beam(&ink, &options, beam).unwrap()).unwrap();
    let request = json!({"version": 1, "ink": flat(&ink), "language": "fr", "maxCandidates": 4});
    let (code, text) = invoke(inkcommons_recognize_text, engine, &request);
    assert_eq!(code, OK, "{text}");
    assert_eq!(text, expected);
    // The same ink as InkML gives the same reading.
    let xml = r#"<ink><trace>0 0, 0 1, 1 1</trace><trace>1 0</trace></ink>"#;
    let request =
        json!({"version": 1, "ink": {"inkml": xml}, "language": "fr", "maxCandidates": 4});
    assert_eq!(
        invoke(inkcommons_recognize_text, engine, &request).1,
        expected
    );
    // Test-time augmentation (ADR 0051): the evaluation kit's call.
    for (variants, list) in [(3, &Tta::SHEARS[..]), (5, &Augment::DEFAULT[..])] {
        let tta = serde_json::to_value(
            model
                .recognize_augmented(&ink, &options, beam, list, TTA_POOL)
                .unwrap(),
        )
        .unwrap();
        let request = json!({"version": 1, "ink": flat(&ink), "language": "fr", "maxCandidates": 4,
                             "tta": {"variants": variants}});
        assert_eq!(
            invoke(inkcommons_recognize_text, engine, &request),
            (OK, tta)
        );
    }
    let request = json!({"version": 1, "ink": flat(&ink), "language": "fr", "maxCandidates": 4,
                         "tta": {"variants": 1}});
    assert_eq!(
        invoke(inkcommons_recognize_text, engine, &request),
        (OK, expected)
    );

    let stroke_model = files.stroke_model();
    let prior = LatexPrior::build(PRIOR);
    let id = Model {
        id: "test/random".into(),
        version: "1".into(),
    };
    let ink = formula();
    let all: Vec<u32> = (0..ink.strokes.len() as u32).collect();
    let read = |rescoring: Option<&Rescoring>| {
        serde_json::to_value(
            recognize_math_region_rescored(&stroke_model, &ink, &all, &id, 5, rescoring).unwrap(),
        )
        .unwrap()
    };
    let rescoring = Rescoring {
        prior: &prior,
        weight: 4.,
    };
    let request = json!({"version": 1, "ink": flat(&ink), "maxCandidates": 5});
    let (code, math) = invoke(inkcommons_recognize_math, engine, &request);
    assert_eq!(code, OK, "{math}");
    assert_eq!(math, read(Some(&rescoring)));
    let request = json!({"version": 1, "ink": flat(&ink), "maxCandidates": 5, "prior": false});
    assert_eq!(
        invoke(inkcommons_recognize_math, engine, &request).1,
        read(None)
    );
    // Systems (ADR 0050): without a brace, the same formula reading.
    let request = json!({"version": 1, "ink": flat(&ink), "maxCandidates": 5, "systems": true});
    assert_eq!(
        invoke(inkcommons_recognize_math, engine, &request).1,
        read(Some(&rescoring))
    );
    // With a brace, the reply of the Rust system reader, or one formula.
    let mut braced = formula();
    let path = |p: &[(f32, f32)]| Stroke {
        points: p.iter().map(|&(x, y)| Point::new(x, y)).collect(),
    };
    braced.strokes = vec![path(&[
        (15., 0.),
        (7., 10.),
        (7., 56.),
        (0., 75.),
        (7., 94.),
        (7., 140.),
        (15., 150.),
    ])];
    for y in [20., 95.] {
        for x in [24., 48., 72., 96.] {
            braced.strokes.push(path(&[(x, y), (x, y + 30.)]));
        }
    }
    let all: Vec<u32> = (0..braced.strokes.len() as u32).collect();
    let expected = match recognize_math_system(&stroke_model, &braced, &id, Some(&rescoring)) {
        Some(system) => serde_json::to_value(system).unwrap(),
        None => serde_json::to_value(
            recognize_math_region_rescored(&stroke_model, &braced, &all, &id, 5, Some(&rescoring))
                .unwrap(),
        )
        .unwrap(),
    };
    let request = json!({"version": 1, "ink": flat(&braced), "systems": true});
    assert_eq!(
        invoke(inkcommons_recognize_math, engine, &request).1,
        expected
    );

    let layout = serde_json::to_value(analyze_page(&ink, PageOptions::default()).unwrap()).unwrap();
    let request = json!({"version": 1, "ink": flat(&ink)});
    assert_eq!(
        invoke(inkcommons_analyze_page, null(), &request),
        (OK, layout)
    );
    // SAFETY: released once.
    unsafe { inkcommons_engine_free(engine) };
}

#[test]
fn errors_are_json_replies_with_a_status() {
    let files = Files::new("errors");
    let (code, _, engine) = load(&files.load_request());
    assert_eq!(code, OK);
    let ink = flat(&word());
    let cases = [
        (json!({"version": 2, "ink": ink}), UNSUPPORTED_VERSION),
        (json!({"ink": ink}), INVALID_REQUEST),
        (
            json!({"version": 1, "ink": ink, "unknown": 1}),
            INVALID_REQUEST,
        ),
        (
            json!({"version": 1, "ink": ink, "beamWidth": 1}),
            INVALID_REQUEST,
        ),
        (
            json!({"version": 1, "ink": ink, "tta": {"variants": 4}}),
            INVALID_REQUEST,
        ),
        (
            json!({"version": 1, "ink": ink, "tta": {"variants": 3, "pool": 8}}),
            INVALID_REQUEST,
        ),
        (
            json!({"version": 1, "ink": {"flat": {"x": [0.0], "y": [], "offsets": [0, 1]}}}),
            FAILED,
        ),
    ];
    for (request, status) in cases {
        let (code, reply) = invoke(inkcommons_recognize_text, engine, &request);
        assert_eq!(code, status, "{request}: {reply}");
        assert!(reply["error"].is_string());
    }
    let request = json!({"version": 1, "ink": ink, "maxCandidates": 17});
    assert_eq!(
        invoke(inkcommons_recognize_math, engine, &request).0,
        INVALID_REQUEST
    );
    let request = json!({"version": 1, "ink": ink});
    assert_eq!(
        invoke(inkcommons_recognize_text, null(), &request).0,
        INVALID_REQUEST
    );

    // Not UTF-8, null request and null outputs.
    let (mut ptr, mut len) = (null_mut(), 0usize);
    // SAFETY: valid output pointers.
    let (code, reply) =
        reply_of(|p, n| unsafe { inkcommons_recognize_text(engine, [0xff].as_ptr(), 1, p, n) });
    assert_eq!((code, reply["error"].is_string()), (INVALID_ARGUMENT, true));
    // SAFETY: null request, valid outputs.
    let (code, _) = reply_of(|p, n| unsafe { inkcommons_recognize_text(engine, null(), 0, p, n) });
    assert_eq!(code, INVALID_ARGUMENT);
    // SAFETY: null outputs are refused before any write.
    let code =
        unsafe { inkcommons_recognize_text(engine, b"{}".as_ptr(), 2, null_mut(), &mut len) };
    assert_eq!(code, INVALID_ARGUMENT);
    // SAFETY: as above.
    let code =
        unsafe { inkcommons_recognize_text(engine, b"{}".as_ptr(), 2, &mut ptr, null_mut()) };
    assert_eq!(code, INVALID_ARGUMENT);
    assert!(ptr.is_null());
    // SAFETY: released once; null is accepted.
    unsafe {
        inkcommons_engine_free(engine);
        inkcommons_engine_free(null_mut());
        inkcommons_reply_free(null_mut(), 0);
    }
}

#[test]
fn load_errors_leave_no_engine() {
    let files = Files::new("load");
    let mut missing = files.load_request();
    missing["text"]["weights"] = json!(Path::new(&files.path("absent.safetensors")));
    let mut unpaired = files.load_request();
    unpaired["math"]
        .as_object_mut()
        .unwrap()
        .remove("priorWeight");
    for (request, status) in [
        (json!({"version": 1}), INVALID_REQUEST),
        (json!({"version": 0, "text": null}), UNSUPPORTED_VERSION),
        (missing, FAILED),
        (unpaired, INVALID_REQUEST),
    ] {
        let (code, reply, engine) = load(&request);
        assert_eq!(code, status, "{reply}");
        assert!(engine.is_null());
    }
    // A text-only engine refuses maths requests.
    let mut text_only = files.load_request();
    text_only.as_object_mut().unwrap().remove("math");
    let (code, summary, engine) = load(&text_only);
    assert_eq!((code, summary["math"].clone()), (OK, Value::Null));
    let request = json!({"version": 1, "ink": flat(&formula())});
    assert_eq!(
        invoke(inkcommons_recognize_math, engine, &request).0,
        INVALID_REQUEST
    );
    // SAFETY: released once.
    unsafe { inkcommons_engine_free(engine) };
}

#[test]
fn gesture_alignment_equals_direct_rust_calls() {
    use inkcommons_cursive::{export_inkml, layout_french_hand, FrenchStyle};
    use inkcommons_gesture::{compare_text, FrenchHand, Settings};
    let files = Files::new("gesture");
    let mut request = files.load_request();
    request.as_object_mut().unwrap().remove("math");
    let (code, summary, engine) = load(&request);
    assert_eq!(code, OK, "{summary}");
    let model = CtcRecognizer::from_bytes(
        &files.read("model.safetensors"),
        &files.read("model.alphabet.txt"),
    )
    .unwrap();
    let hand = FrenchHand::Ecole;
    let points = layout_french_hand("aé", 7, &hand.pen(), &FrenchStyle::default(), hand).unwrap();
    let xml = export_inkml("aé", &points, hand.name(), 7, "fr").unwrap();
    let ink = inkcommons_inkml::read(&xml).unwrap().ink;
    let expected = serde_json::to_value(
        compare_text(&ink, "aé", &model, hand, 7, &Settings::default()).unwrap(),
    )
    .unwrap();
    let request =
        json!({"version": 1, "ink": {"inkml": xml}, "text": "aé", "hand": "ecole", "seed": 7});
    let (code, report) = invoke(inkcommons_compare_gesture, engine, &request);
    assert_eq!(code, OK, "{report}");
    assert_eq!(report, expected);
    // Text alignment needs the text model.
    let (code, reply) = invoke(inkcommons_compare_gesture, null(), &request);
    assert_eq!(code, INVALID_REQUEST, "{reply}");
    assert!(reply["error"].as_str().unwrap().contains("text model"));
    // SAFETY: released once.
    unsafe { inkcommons_engine_free(engine) };
}

#[test]
fn style_profile_equals_the_direct_build() {
    use inkcommons_cursive::{export_inkml, layout_french_hand, FrenchHand, FrenchStyle};
    use inkcommons_graphometry::align::{align, Thresholds};
    use inkcommons_graphometry::profile::{build, InputCounts, Options, Role, Sample, SampleMeta};
    let files = Files::new("style");
    let mut request = files.load_request();
    request.as_object_mut().unwrap().remove("math");
    let (code, summary, engine) = load(&request);
    assert_eq!(code, OK, "{summary}");
    let model = CtcRecognizer::from_bytes(
        &files.read("model.safetensors"),
        &files.read("model.alphabet.txt"),
    )
    .unwrap();
    let hand = FrenchHand::Ecole;
    let texts = ["aé", "éa a", "a é"];
    let mut docs = Vec::new();
    let mut inks = Vec::new();
    for (i, text) in texts.iter().enumerate() {
        let p =
            layout_french_hand(text, i as u64, &hand.pen(), &FrenchStyle::default(), hand).unwrap();
        let xml = export_inkml(text, &p, hand.name(), i as u64, "fr").unwrap();
        inks.push(inkcommons_inkml::read(&xml).unwrap().ink);
        docs.push(xml);
    }
    let letters: Vec<_> = inks
        .iter()
        .zip(texts)
        .map(|(ink, t)| {
            align(&model, ink, t, Thresholds::default())
                .ok()
                .map(|a| a.letters)
        })
        .collect();
    let samples: Vec<Sample<'_>> = (0..texts.len())
        .map(|i| Sample {
            ink: &inks[i],
            text: Some(texts[i]),
            letters: letters[i].as_deref(),
            role: Role::Training,
            meta: SampleMeta {
                language: Some("fr".into()),
                ..SampleMeta::default()
            },
        })
        .collect();
    let counts = InputCounts {
        files: 3,
        forced_alignment: letters.iter().any(Option::is_some),
        ..InputCounts::default()
    };
    let opts = Options {
        created: "2026-12".into(),
        ..Options::default()
    };
    let expected = build(&samples, &counts, &opts);
    let request = json!({
        "version": 1, "created": "2026-12",
        "samples": docs.iter().zip(texts).map(|(xml, t)| json!({"ink": {"inkml": xml}, "text": t, "language": "fr"})).collect::<Vec<_>>(),
    });
    let (code, reply) = invoke(inkcommons_style_profile, engine, &request);
    assert_eq!(code, OK, "{reply}");
    assert_eq!(reply["profile"], expected);
    assert_eq!(reply["profile"]["privacy"]["classification"], "personal");
    let aligned: u64 = reply["alignment"]
        .as_object()
        .unwrap()
        .values()
        .map(|v| v.as_u64().unwrap())
        .sum();
    assert_eq!(aligned, 3);
    // A profile needs the text model; refusals carry a status.
    assert_eq!(
        invoke(inkcommons_style_profile, null(), &request).0,
        INVALID_REQUEST
    );
    for (key, value) in [("created", json!("26-12")), ("samples", json!([]))] {
        let mut bad = request.clone();
        bad[key] = value;
        assert_eq!(
            invoke(inkcommons_style_profile, engine, &bad).0,
            INVALID_REQUEST
        );
    }
    // SAFETY: released once.
    unsafe { inkcommons_engine_free(engine) };
}
