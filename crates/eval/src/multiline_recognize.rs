//! `inkrec multiline-recognize`: segment the samples of a converted
//! multi-line capture corpus (`inkcorpus convert --format multiline-capture`)
//! into lines with `lines::segment_lines`, and with a model read each line
//! on its own, as the multi-line reader does.
//!
//! ```text
//! inkrec multiline-recognize corpus out [--split valid|test] [--allow-test]
//!     [--model model.safetensors] [--beam WIDTH] [--lm LANG FILE WEIGHT WORD_BONUS CHAR_BONUS]...
//!     [--score]
//! ```
//!
//! The split defaults to `valid` (the dev prompts). `test` is read once, on
//! the maintainer's signal, and needs `--allow-test`.
//!
//! The output directory gets:
//! - `refs.tsv`: the split's references, `id<TAB>prompt<TAB>truth` (escaped);
//! - `lines.tsv`: per sample, the lines expected (`free` for a free prompt),
//!   the lines found, and the strokes on the right line when the sample has
//!   `strokeLines` (`-` otherwise);
//! - `segmentation.jsonl`: per sample, the strokes and box of each line found;
//! - `hyps.tsv` (with `--model`): `id<TAB>reading`, the lines' best readings
//!   joined by `\n`, escaped as `inkrec score-lines` reads them;
//! - `run.json`: inputs, their hashes and the options.
//!
//! `--score` prints the `inkrec score-lines` summary (with a model) or the
//! line counts alone (without), and `line_assignment` when any sample has
//! stroke-to-line truth.
use crate::{sha256, CliResult as Result};
use inkcommons_eval::multiline_prompts::{escape, repository};
use inkcommons_eval::multiline_score::{assignment, score, Summary};
use inkcommons_recognizer::decode::{BeamOptions, LanguageModel};
use inkcommons_recognizer::lines::{recognize_lines, segment_lines, Line};
use inkcommons_recognizer::{CtcRecognizer, Options};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fmt::Write;
use std::fs;
use std::path::{Component, Path};

struct Lm {
    model: LanguageModel,
    file: String,
    sha256: String,
    weights: (f32, f32, f32),
}

pub fn run(corpus: &Path, out: &Path, flags: &[&str]) -> Result<()> {
    let mut split = "valid";
    let mut allow_test = false;
    let mut weights = None;
    let mut width = 1;
    let mut lms = BTreeMap::<String, Lm>::new();
    let mut print = false;
    let mut rest = flags;
    while let [flag, tail @ ..] = rest {
        rest = match (*flag, tail) {
            ("--split", [s, tail @ ..]) => {
                split = s;
                tail
            }
            ("--allow-test", tail) => {
                allow_test = true;
                tail
            }
            ("--model", [w, tail @ ..]) => {
                weights = Some(*w);
                tail
            }
            ("--beam", [w, tail @ ..]) => {
                width = w.parse()?;
                tail
            }
            ("--lm", [lang, file, weight, word, char, tail @ ..]) => {
                let bytes = fs::read(file)?;
                let lm = Lm {
                    model: LanguageModel::from_bytes(&bytes)?,
                    file: file.to_string(),
                    sha256: sha256(&bytes),
                    weights: (weight.parse()?, word.parse()?, char.parse()?),
                };
                if lms.insert(lang.to_string(), lm).is_some() {
                    return Err(format!("--lm {lang} given twice").into());
                }
                tail
            }
            ("--score", tail) => {
                print = true;
                tail
            }
            _ => return Err(format!("unexpected argument {flag}").into()),
        };
    }
    match split {
        "valid" => {}
        "test" if allow_test => {}
        "test" => {
            return Err(
                "the test split is read once, on the maintainer's signal: add --allow-test".into(),
            )
        }
        _ => return Err("expected --split valid or test".into()),
    }
    if width == 0 || (!lms.is_empty() && width < 2) {
        return Err("expected --beam WIDTH >= 2 with --lm".into());
    }
    if weights.is_none() && (width > 1 || !lms.is_empty()) {
        return Err("--beam and --lm need --model".into());
    }
    let manifest_bytes = fs::read(corpus.join("manifest.json"))?;
    let manifest: Value = serde_json::from_slice(&manifest_bytes)?;
    if manifest["version"] != 1 || manifest["kind"] != "multiline" {
        return Err(
            "expected a multi-line capture corpus (inkcorpus convert --format multiline-capture)"
                .into(),
        );
    }
    let index = fs::read_to_string(corpus.join(split).join("index.jsonl"))?;
    if manifest["index_sha256"][split] != sha256(index.as_bytes()).as_str() {
        return Err(format!("{split}/index.jsonl differs from the corpus manifest").into());
    }
    let model = match weights {
        Some(w) => {
            let bytes = fs::read(w)?;
            let alphabet = fs::read(Path::new(w).with_extension("alphabet.txt"))?;
            Some((
                CtcRecognizer::from_bytes(&bytes, &alphabet)?,
                sha256(&bytes),
                sha256(&alphabet),
            ))
        }
        None => None,
    };
    let prompts = repository();
    if let Some(parent) = out.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::create_dir(out)?;
    let (mut refs, mut hyps, mut segmentation) = (String::new(), String::new(), String::new());
    let mut per_sample = String::from("id\tprompt\texpected\tfound\tassigned\tstrokes\n");
    let mut summary = Summary::default();
    let (mut found_lines, mut counted, mut exact) = (0, 0, 0);
    let (mut expected_lines, mut samples) = (0, 0);
    for line in index.lines() {
        let row: Value = serde_json::from_str(line)?;
        let path = row["path"].as_str().ok_or("index row without path")?;
        let rel = Path::new(path);
        if !rel.starts_with(split) || !rel.components().all(|c| matches!(c, Component::Normal(_))) {
            return Err(format!("invalid index path {path}").into());
        }
        let id = rel
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or("index path")?
            .to_string();
        let prompt_id = row["prompt"].as_str().ok_or("index row without prompt")?;
        let prompt = prompts
            .get(prompt_id)
            .ok_or_else(|| format!("{id}: unknown prompt {prompt_id}"))?;
        let truth = prompt.truth();
        let doc = inkcommons_inkml::read(&fs::read_to_string(corpus.join(rel))?)?;
        if row["truth"] != truth.as_str() || doc.annotation("truth") != Some(truth.as_str()) {
            return Err(format!("{id}: the truth is not the text of prompt {prompt_id}").into());
        }
        let lang = prompt.language.as_str();
        let (lines, reading): (Vec<Line>, Option<String>) = match &model {
            None => (segment_lines(&doc.ink), None),
            Some((model, _, _)) => {
                let lm = lms.get(lang);
                let options = Options {
                    languages: vec![lang.into()],
                    max_candidates: 1,
                    ..Default::default()
                };
                // Exploration: INKREC_LEXICON=FILE:COST, an open lexicon with an
                // unknown-word penalty next to the LM.
                let lex_spec = std::env::var("INKREC_LEXICON").ok();
                let lexicon = match &lex_spec {
                    Some(s) => {
                        let (file, _) = s.rsplit_once(':').ok_or("FILE:COST")?;
                        Some(inkcommons_recognizer::decode::Lexicon::new(
                            fs::read_to_string(file)?.lines(),
                        )?)
                    }
                    None => None,
                };
                let mut beam = BeamOptions {
                    width,
                    max_candidates: 1,
                    lm: lm.map(|l| &l.model),
                    lm_order: if lm.is_some() { 4 } else { usize::MAX },
                    lm_weight: lm.map_or(1.0, |l| l.weights.0),
                    word_bonus: lm.map_or(0.0, |l| l.weights.1),
                    char_bonus: lm.map_or(0.0, |l| l.weights.2),
                    ..Default::default()
                };
                if let (Some(l), Some(s)) = (&lexicon, &lex_spec) {
                    beam.lexicon = Some(l);
                    beam.unknown_word_penalty = Some(s.rsplit_once(':').unwrap().1.parse()?);
                }
                // Exploration: INKREC_TTA="sx1.15,sx0.87,sh0.15,sh-0.15".
                let tta: Vec<(f32, f32)> = std::env::var("INKREC_TTA")
                    .unwrap_or_default()
                    .split(',')
                    .filter(|v| v.len() > 2)
                    .map(|v| {
                        let x: f32 = v[2..].parse().expect("tta value");
                        if v.starts_with("sx") {
                            (x, 0.)
                        } else {
                            (1., x)
                        }
                    })
                    .collect();
                let read = recognize_lines(&doc.ink, |line| {
                    if tta.is_empty() {
                        model.recognize_with_beam(line, &options, beam)
                    } else {
                        crate::batch::tta_read(model, line, &options, beam, &tta, 4)
                            .map_err(|e| inkcommons_recognizer::Error::Backend(e.to_string()))
                    }
                })?;
                let text = read.text();
                (read.lines, Some(text))
            }
        };
        samples += 1;
        let found: Vec<Vec<u32>> = lines.iter().map(|l| l.strokes.clone()).collect();
        let expected = prompt.expected_lines();
        if let Some(n) = expected {
            counted += 1;
            exact += usize::from(n == found.len());
            expected_lines += n;
            found_lines += found.len();
        }
        // Stroke-to-line truth, when the writer gave it (`strokeLines`).
        // A free prompt has no expected breaks: no assignment.
        let assigned = row
            .get("strokeLines")
            .filter(|_| !prompt.free)
            .and_then(|v| {
                let lines: Vec<Vec<u32>> = serde_json::from_value(v.clone()).ok()?;
                let mut truth = vec![0; doc.ink.strokes.len()];
                for (k, strokes) in lines.iter().enumerate() {
                    for &s in strokes {
                        *truth.get_mut(s as usize)? = k;
                    }
                }
                Some(assignment(&truth, &found))
            });
        if let Some(a) = assigned {
            summary.add_assignment(a);
        }
        writeln!(refs, "{id}\t{prompt_id}\t{}", escape(&truth))?;
        writeln!(
            per_sample,
            "{id}\t{prompt_id}\t{}\t{}\t{}\t{}",
            expected.map_or("free".into(), |n| n.to_string()),
            found.len(),
            assigned.map_or("-".into(), |(right, _)| right.to_string()),
            doc.ink.strokes.len()
        )?;
        let boxes: Vec<Value> = lines
            .iter()
            .map(|l| json!({"strokes": l.strokes, "box": l.bbox, "slope": l.slope}))
            .collect();
        writeln!(
            segmentation,
            "{}",
            json!({"id": id, "prompt": prompt_id, "expected": expected, "lines": boxes})
        )?;
        if let Some(text) = reading {
            writeln!(hyps, "{id}\t{}", escape(&text))?;
            summary.add(&score(&truth, prompt.free, &text));
        }
    }
    fs::write(out.join("refs.tsv"), &refs)?;
    fs::write(out.join("lines.tsv"), &per_sample)?;
    fs::write(out.join("segmentation.jsonl"), &segmentation)?;
    if model.is_some() {
        fs::write(out.join("hyps.tsv"), &hyps)?;
    }
    let run = json!({
        "inkrec": env!("CARGO_PKG_VERSION"),
        "corpus": corpus, "split": split, "samples": samples,
        "manifest_sha256": sha256(&manifest_bytes), "index_sha256": sha256(index.as_bytes()),
        "segmentation": "lines::segment_lines",
        "model": weights, "model_sha256": model.as_ref().map(|m| &m.1),
        "alphabet_sha256": model.as_ref().map(|m| &m.2),
        "decoder": if width > 1 { "beam" } else { "greedy" }, "beam": width,
        "lm": lms.iter().map(|(lang, l)| (lang.clone(), json!({
            "file": l.file, "sha256": l.sha256, "order": 4,
            "weight": l.weights.0, "word_bonus": l.weights.1, "char_bonus": l.weights.2,
        }))).collect::<BTreeMap<_, _>>(),
    });
    fs::write(
        out.join("run.json"),
        serde_json::to_string_pretty(&run)? + "\n",
    )?;
    if print {
        if model.is_some() {
            crate::print_lines_summary(&summary, 0);
        } else {
            println!("samples\t{samples}");
            println!(
                "line_count_exact\t{exact}\t{counted}\t{:.4}",
                exact as f64 / counted.max(1) as f64
            );
            println!("lines_found\t{found_lines}\t{expected_lines}");
            crate::print_assignment(&summary);
        }
    }
    Ok(())
}
