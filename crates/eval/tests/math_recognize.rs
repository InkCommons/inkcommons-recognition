use inkcommons_math::{lg, Symbol};
use inkcommons_recognizer::math::{
    MathAnnotation, MathRegion, MathRelation, MathTruth, MathTruthSymbol, Relation,
};
use inkcommons_recognizer::stroke_graph::{pair_labels, CONTEXT_FEATURES, PAIR_FEATURES};
use inkcommons_recognizer::{Ink, InkRange, Point, Stroke};
use std::fs;
use std::path::Path;
use std::process::Command;

/// A one-layer `symbol-mlp-v1` file with zero weights.
fn zero_model(dir: &Path, name: &str, outputs: usize, inputs: usize, labels: &[String]) {
    let data = vec![0u8; 4 * (outputs * inputs + outputs)];
    let header = format!(
        r#"{{"__metadata__":{{"architecture":"symbol-mlp-v1","activation":"relu","layers":"1","inputs":"{inputs}","classes":"{outputs}","features":"inkcommons-stroke-graph","features_version":"1","kind":"{name}"}},"0.weight":{{"dtype":"F32","shape":[{outputs},{inputs}],"data_offsets":[0,{w}]}},"0.bias":{{"dtype":"F32","shape":[{outputs}],"data_offsets":[{w},{t}]}}}}"#,
        w = 4 * outputs * inputs,
        t = data.len()
    );
    let mut bytes = (header.len() as u64).to_le_bytes().to_vec();
    bytes.extend(header.as_bytes());
    bytes.extend(data);
    fs::create_dir_all(dir).unwrap();
    fs::write(dir.join(format!("{name}.safetensors")), bytes).unwrap();
    let text: String = labels.iter().map(|l| format!("{l}\n")).collect();
    fs::write(dir.join(format!("{name}.alphabet.txt")), text).unwrap();
}

#[test]
fn every_line_gets_a_reference_and_a_hypothesis() {
    let stroke = |points: &[(f32, f32)]| Stroke {
        points: points.iter().map(|&(x, y)| Point::new(x, y)).collect(),
    };
    let ink = Ink {
        strokes: vec![
            stroke(&[(0., 0.), (1., 1.)]),
            stroke(&[(1., 0.), (0., 1.)]),
            stroke(&[(1.2, -0.5), (1.5, -0.5), (1.2, -0.1), (1.5, -0.1)]),
        ],
    };
    let range = |stroke: u32| InkRange {
        stroke,
        start: 0,
        end: ink.strokes[stroke as usize].points.len() as u32,
    };
    let annotation = MathAnnotation {
        regions: vec![MathRegion {
            strokes: vec![0, 1, 2],
            truth: Some(MathTruth {
                symbols: vec![
                    MathTruthSymbol {
                        label: "x".into(),
                        ink: vec![range(0), range(1)],
                    },
                    MathTruthSymbol {
                        label: "2".into(),
                        ink: vec![range(2)],
                    },
                ],
                relations: vec![MathRelation {
                    parent: 0,
                    child: 1,
                    relation: Relation::Sup,
                }],
                latex: "x ^ { 2 }".into(),
            }),
            result: None,
        }],
    };
    let base = Path::new("../../data/generated");
    let dir = base.join(format!("test-math-recognize-{}", std::process::id()));
    fs::create_dir_all(dir.join("corpus/test/00000")).unwrap();
    fs::write(
        dir.join("corpus/manifest.json"),
        r#"{"version": 1, "kind": "math"}"#,
    )
    .unwrap();
    fs::write(
        dir.join("corpus/test/00000/00000003.inkml"),
        inkcommons_inkml::math::write(&ink, &annotation, &[]).unwrap(),
    )
    .unwrap();
    fs::write(
        dir.join("corpus/test/index.jsonl"),
        "{\"id\": 3, \"path\": \"test/00000/00000003.inkml\"}\n",
    )
    .unwrap();
    let classes: Vec<String> = Symbol::all().map(|s| s.latex().to_string()).collect();
    let labels = pair_labels();
    zero_model(
        &dir.join("pairs"),
        "pairs",
        labels.len(),
        PAIR_FEATURES,
        &labels,
    );
    zero_model(
        &dir.join("context"),
        "context",
        classes.len(),
        CONTEXT_FEATURES,
        &classes,
    );
    let output = Command::new(env!("CARGO_BIN_EXE_inkrec"))
        .arg("math-recognize")
        .args([dir.join("pairs"), dir.join("context"), dir.join("corpus")])
        .arg("test")
        .arg(dir.join("out"))
        .args(["--candidates", "3"])
        .output()
        .unwrap();
    let read = |sub: &str| fs::read_to_string(dir.join("out").join(sub).join("00000003-0.lg"));
    let (reference, hypothesis) = (read("references"), read("hypotheses"));
    let run = fs::read_to_string(dir.join("out/run.json"));
    // A two-seed ensemble (here the same model twice), fused, with the
    // structure penalty; fusion needs two seeds.
    let joined = |name: &str| {
        let d = dir.join(name).to_string_lossy().into_owned();
        format!("{d},{d}")
    };
    let fused = Command::new(env!("CARGO_BIN_EXE_inkrec"))
        .arg("math-recognize")
        .args([joined("pairs"), joined("context")])
        .arg(dir.join("corpus"))
        .arg("test")
        .arg(dir.join("fused"))
        .args([
            "--candidates",
            "3",
            "--fuse-nbest",
            "--structure",
            "0.5",
            "--syntax",
            "0",
        ])
        .output()
        .unwrap();
    let fused_run = fs::read_to_string(dir.join("fused/run.json"));
    let alone = Command::new(env!("CARGO_BIN_EXE_inkrec"))
        .arg("math-recognize")
        .args([dir.join("pairs"), dir.join("context"), dir.join("corpus")])
        .arg("test")
        .arg(dir.join("alone"))
        .arg("--fuse-nbest")
        .output()
        .unwrap();
    fs::remove_dir_all(&dir).unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        fused.status.success(),
        "{}",
        String::from_utf8_lossy(&fused.stderr)
    );
    let fused_run = fused_run.unwrap();
    assert!(fused_run.contains("\"members\": 2"));
    assert!(fused_run.contains("\"fuse_nbest\": true"));
    assert!(fused_run.contains("\"structure_penalty\": 0.5"));
    assert!(fused_run.contains("\"references_with_violations\": 0"));
    assert!(fused_run.contains("\"syntax_penalty\": 0.0"));
    assert!(fused_run.contains("\"references_with_syntax_violations\": 0"));
    assert!(!alone.status.success());
    let reference = lg::read(&reference.unwrap()).unwrap();
    assert_eq!(reference.canonical_latex().unwrap(), "x ^ { 2 }");
    // Uniform models: no merge, so three single-stroke symbols.
    let hypothesis = lg::read(&hypothesis.unwrap()).unwrap();
    assert_eq!(hypothesis.symbols.len(), 3);
    hypothesis.validate().unwrap();
    let run = run.unwrap();
    assert!(run.contains("\"lines\": 1"));
    assert!(run.contains("\"candidates\": 3"));
    assert!(run.contains("\"members\": 1"));
    assert!(!run.contains("\"pairs_sha256\": ["));
    assert!(run.contains("\"top_k_exact\": ["));
}

/// A written prompt: the region has no truth, the index gives the LaTeX, and
/// `--score` prints the layout (symLG) metrics.
#[test]
fn written_prompts_are_scored_by_layout() {
    let stroke = |points: &[(f32, f32)]| Stroke {
        points: points.iter().map(|&(x, y)| Point::new(x, y)).collect(),
    };
    let ink = Ink {
        strokes: vec![
            stroke(&[(0., 0.), (1., 1.)]),
            stroke(&[(1., 0.), (0., 1.)]),
            stroke(&[(1.2, -0.5), (1.5, -0.5), (1.2, -0.1), (1.5, -0.1)]),
        ],
    };
    let annotation = MathAnnotation {
        regions: vec![MathRegion {
            strokes: vec![0, 1, 2],
            truth: None,
            result: None,
        }],
    };
    let base = Path::new("../../data/generated");
    let dir = base.join(format!("test-math-layout-{}", std::process::id()));
    fs::create_dir_all(dir.join("corpus/test")).unwrap();
    fs::write(
        dir.join("corpus/test/00000001.inkml"),
        inkcommons_inkml::math::write(&ink, &annotation, &[]).unwrap(),
    )
    .unwrap();
    fs::write(
        dir.join("corpus/test/index.jsonl"),
        // Lists 1 and 3 share the test split; --list 3 reads only the second row.
        "{\"id\": 2, \"path\": \"test/00000001.inkml\", \"prompt\": \"m01\", \"latex\": [\"x\"]}\n\
         {\"id\": 1, \"path\": \"test/00000001.inkml\", \"prompt\": \"t01\", \"latex\": [\"x ^ { 2 }\"]}\n",
    )
    .unwrap();
    let classes: Vec<String> = Symbol::all().map(|s| s.latex().to_string()).collect();
    let labels = pair_labels();
    zero_model(
        &dir.join("pairs"),
        "pairs",
        labels.len(),
        PAIR_FEATURES,
        &labels,
    );
    zero_model(
        &dir.join("context"),
        "context",
        classes.len(),
        CONTEXT_FEATURES,
        &classes,
    );
    let output = Command::new(env!("CARGO_BIN_EXE_inkrec"))
        .arg("math-recognize")
        .args([dir.join("pairs"), dir.join("context"), dir.join("corpus")])
        .arg("test")
        .arg(dir.join("out"))
        .args(["--score", "--candidates", "2", "--list", "3"])
        .output()
        .unwrap();
    let reference = fs::read_to_string(dir.join("out/references/00000001-0.lg"));
    let skipped = dir.join("out/references/00000002-0.lg").exists();
    let run = fs::read_to_string(dir.join("out/run.json"));
    fs::remove_dir_all(&dir).unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(!skipped, "the list 1 row is not read");
    assert!(run.unwrap().contains("\"list\": 3"));
    let reference = lg::read(&reference.unwrap()).unwrap();
    assert_eq!(reference.canonical_latex().unwrap(), "x ^ { 2 }");
    assert!(reference.symbols.iter().all(|s| s.strokes.is_empty()));
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(
        stdout.contains("metric\tvalue\ncomparison\tlayout\nexpressions\t1\n"),
        "{stdout}"
    );
    // Three single-stroke symbols on one baseline cannot match x ^ { 2 }.
    assert!(stdout.contains("expression_rate\t0.0000\n"), "{stdout}");
    assert!(stdout.contains("symbols\t"), "{stdout}");
}

/// Formulas written with `model_shown` recorded: `--score` adds a column for
/// those written without the handwritten model, and run.json counts them.
#[test]
fn formulas_written_without_the_model_shown_are_scored_apart() {
    let stroke = |points: &[(f32, f32)]| Stroke {
        points: points.iter().map(|&(x, y)| Point::new(x, y)).collect(),
    };
    let ink = Ink {
        strokes: vec![
            stroke(&[(0., 0.), (1., 1.)]),
            stroke(&[(1.4, 0.9), (1.5, 1.0)]),
            stroke(&[(2., 0.), (3., 1.)]),
        ],
    };
    let annotation = MathAnnotation {
        regions: vec![MathRegion {
            strokes: vec![0, 1, 2],
            truth: None,
            result: None,
        }],
    };
    let base = Path::new("../../data/generated");
    let dir = base.join(format!("test-math-shown-{}", std::process::id()));
    fs::create_dir_all(dir.join("corpus/test")).unwrap();
    fs::write(
        dir.join("corpus/test/00000001.inkml"),
        inkcommons_inkml::math::write(&ink, &annotation, &[]).unwrap(),
    )
    .unwrap();
    let classes: Vec<String> = Symbol::all().map(|s| s.latex().to_string()).collect();
    let labels = pair_labels();
    zero_model(
        &dir.join("pairs"),
        "pairs",
        labels.len(),
        PAIR_FEATURES,
        &labels,
    );
    zero_model(
        &dir.join("context"),
        "context",
        classes.len(),
        CONTEXT_FEATURES,
        &classes,
    );
    let recognize = |index: &str, out: &str| {
        fs::write(dir.join("corpus/test/index.jsonl"), index).unwrap();
        Command::new(env!("CARGO_BIN_EXE_inkrec"))
            .arg("math-recognize")
            .args([dir.join("pairs"), dir.join("context"), dir.join("corpus")])
            .arg("test")
            .arg(dir.join(out))
            .arg("--score")
            .output()
            .unwrap()
    };
    // The French form of a decimal is the reference as written.
    let output = recognize(
        "{\"id\": 1, \"path\": \"test/00000001.inkml\", \"prompt\": \"t17\", \"latex\": [\"0 , 2\"], \"lang\": \"fr\", \"model_shown\": false}\n\
         {\"id\": 2, \"path\": \"test/00000001.inkml\", \"prompt\": \"t17\", \"latex\": [\"0 . 2\"], \"lang\": \"en\", \"model_shown\": true}\n\
         {\"id\": 3, \"path\": \"test/00000001.inkml\", \"prompt\": \"t17\", \"latex\": [\"0 . 2\"]}\n",
        "out",
    );
    let bad = recognize(
        "{\"id\": 1, \"path\": \"test/00000001.inkml\", \"prompt\": \"t17\", \"latex\": [\"0 . 2\"], \"model_shown\": \"no\"}\n",
        "bad",
    );
    let reference = fs::read_to_string(dir.join("out/references/00000001-0.lg"));
    let run = fs::read_to_string(dir.join("out/run.json"));
    fs::remove_dir_all(&dir).unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let reference = lg::read(&reference.unwrap()).unwrap();
    assert_eq!(reference.canonical_latex().unwrap(), "0 , 2");
    let run: serde_json::Value = serde_json::from_str(&run.unwrap()).unwrap();
    assert_eq!(
        run["model_shown"],
        serde_json::json!({"absent": 1, "false": 1, "true": 1})
    );
    let stdout = String::from_utf8(output.stdout).unwrap();
    for row in [
        "metric\tvalue\tmodel_shown_false",
        "comparison\tlayout\tlayout",
        "expressions\t3\t1",
    ] {
        assert!(stdout.lines().any(|l| l == row), "{row}\n{stdout}");
    }
    assert!(stdout
        .lines()
        .any(|l| l.starts_with("separator_expression_rate\t")));
    assert!(!bad.status.success());
    assert!(String::from_utf8_lossy(&bad.stderr).contains("model_shown"));
}
