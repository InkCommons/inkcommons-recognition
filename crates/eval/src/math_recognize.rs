//! `inkrec math-recognize`: run the maths recogniser on every line of one
//! split of a maths corpus and write reference and hypothesis `.lg` files
//! for `inkrec score-math`.
use crate::{sha256, CliResult as Result};
use inkcommons_math::{lg, Edge, GraphSymbol, LabelGraph, Symbol};
use inkcommons_recognizer::math_parse::{best_graph, recognize};
use inkcommons_recognizer::symbol_mlp::{StrokeModel, SymbolMlp};
use inkcommons_recognizer::{Ink, Model};
use serde_json::{json, Value};
use std::fs;
use std::path::{Component, Path};
use std::time::Instant;

fn load(dir: &Path, name: &str) -> Result<SymbolMlp> {
    let weights = fs::read(dir.join(format!("{name}.safetensors")))?;
    let alphabet = fs::read(dir.join(format!("{name}.alphabet.txt")))?;
    Ok(SymbolMlp::from_bytes(&weights, &alphabet)?)
}

/// Write `references/`, `hypotheses/` and `run.json` into the new directory
/// `out`. Files are named `<page>-<line>.lg`.
pub fn run(pairs: &Path, context: &Path, root: &Path, split: &str, out: &Path) -> Result<()> {
    if !matches!(split, "train" | "valid" | "test") {
        return Err("split must be train, valid or test".into());
    }
    let model = StrokeModel::new(load(pairs, "pairs")?, load(context, "context")?)?;
    let id = Model {
        id: "inkcommons-math-stroke-model".into(),
        version: "m8.9-local".into(),
    };
    let index = fs::read_to_string(root.join(split).join("index.jsonl"))?;
    fs::create_dir(out)?;
    fs::create_dir(out.join("references"))?;
    fs::create_dir(out.join("hypotheses"))?;
    let (mut lines, mut seconds, mut slowest) = (0usize, 0f64, 0f64);
    for row in index.lines() {
        let row: Value = serde_json::from_str(row)?;
        let path = row["path"].as_str().ok_or("index row without a path")?;
        let page = row["id"].as_u64().ok_or("index row without an id")?;
        if !Path::new(path)
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
        {
            return Err(format!("{path}: unexpected path").into());
        }
        let (doc, annotation) =
            inkcommons_inkml::math::read(&fs::read_to_string(root.join(path))?)?;
        let annotation = annotation.ok_or_else(|| format!("{path}: no maths annotation"))?;
        for (l, region) in annotation.regions.iter().enumerate() {
            let truth = region
                .truth
                .as_ref()
                .ok_or_else(|| format!("{path}: no truth"))?;
            let reference = LabelGraph {
                symbols: truth
                    .symbols
                    .iter()
                    .map(|s| {
                        Ok(GraphSymbol {
                            symbol: Symbol::from_latex(&s.label)
                                .ok_or_else(|| format!("{path}: unknown label {}", s.label))?,
                            strokes: s.ink.iter().map(|r| r.stroke).collect(),
                            source: None,
                        })
                    })
                    .collect::<Result<_>>()?,
                edges: truth
                    .relations
                    .iter()
                    .map(|r| Edge {
                        parent: r.parent as usize,
                        child: r.child as usize,
                        relation: r.relation,
                    })
                    .collect(),
            };
            let started = Instant::now();
            let result = recognize(&model, &doc.ink, &region.strokes, &id)
                .map_err(|e| format!("{path}: line {l}: {e}"))?;
            let elapsed = started.elapsed().as_secs_f64();
            seconds += elapsed;
            slowest = slowest.max(elapsed);
            // The result must hold for the region's own ink.
            let ink = Ink {
                strokes: region
                    .strokes
                    .iter()
                    .map(|&s| doc.ink.strokes[s as usize].clone())
                    .collect(),
            };
            result
                .validate_for(&ink)
                .map_err(|e| format!("{path}: line {l}: invalid result: {e}"))?;
            let hypothesis = best_graph(&result).ok_or("no candidate")?;
            let name = format!("{page:08}-{l}.lg");
            fs::write(out.join("references").join(&name), lg::write(&reference))?;
            fs::write(out.join("hypotheses").join(&name), lg::write(&hypothesis))?;
            lines += 1;
        }
    }
    let digest = |dir: &Path, name: &str| -> Result<String> {
        Ok(sha256(&fs::read(dir.join(format!("{name}.safetensors")))?))
    };
    let run = json!({
        "inkrec": env!("CARGO_PKG_VERSION"), "corpus": root, "split": split,
        "index_sha256": sha256(index.as_bytes()), "pairs_sha256": digest(pairs, "pairs")?,
        "context_sha256": digest(context, "context")?, "lines": lines,
        "seconds": seconds, "slowest_seconds": slowest,
    });
    fs::write(out.join("run.json"), serde_json::to_vec_pretty(&run)?)?;
    println!(
        "{lines} lines in {seconds:.1} s (slowest {:.1} ms)",
        slowest * 1000.
    );
    Ok(())
}
