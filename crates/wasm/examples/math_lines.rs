//! Select fixed maths test lines for js/math-bench.mjs and compute native
//! references. Takes the first ten lines of the split, in index order, with
//! each symbol count range. Prints one JSON object per line.
use inkcommons_recognizer::page::{recognize_math_region, region_ink};
use inkcommons_recognizer::symbol_mlp::{StrokeModel, SymbolMlp};
use inkcommons_recognizer::Model;
use serde_json::{json, Value};
use std::{env, fs, path::Path};

const GROUPS: [(usize, usize); 3] = [(3, 5), (9, 11), (18, 22)];
const PER_GROUP: usize = 10;

fn load(dir: &Path, name: &str) -> Result<SymbolMlp, Box<dyn std::error::Error>> {
    Ok(SymbolMlp::from_bytes(
        &fs::read(dir.join(format!("{name}.safetensors")))?,
        &fs::read(dir.join(format!("{name}.alphabet.txt")))?,
    )?)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = env::args().collect();
    let [_, pairs, context, corpus, split] = args.as_slice() else {
        return Err("usage: math_lines PAIRS_DIR CONTEXT_DIR CORPUS SPLIT".into());
    };
    let model = StrokeModel::new(
        load(Path::new(pairs), "pairs")?,
        load(Path::new(context), "context")?,
    )?;
    let id = Model {
        id: "inkcommons-math-stroke-model".into(),
        version: "m8.8-local".into(),
    };
    let corpus = Path::new(corpus);
    let mut counts = [0usize; GROUPS.len()];
    for row in fs::read_to_string(corpus.join(split).join("index.jsonl"))?.lines() {
        if counts.iter().all(|&c| c == PER_GROUP) {
            break;
        }
        let row: Value = serde_json::from_str(row)?;
        let path = row["path"].as_str().ok_or("missing path")?;
        let (doc, annotation) =
            inkcommons_inkml::math::read(&fs::read_to_string(corpus.join(path))?)?;
        for (line, region) in annotation
            .ok_or("no maths annotation")?
            .regions
            .iter()
            .enumerate()
        {
            let truth = region.truth.as_ref().ok_or("no truth")?;
            let symbols = truth.symbols.len();
            let Some(group) = GROUPS
                .iter()
                .position(|&(lo, hi)| (lo..=hi).contains(&symbols))
            else {
                continue;
            };
            if counts[group] == PER_GROUP {
                continue;
            }
            counts[group] += 1;
            let ink = region_ink(&doc.ink, &region.strokes);
            let strokes: Vec<Vec<[f32; 2]>> = ink
                .strokes
                .iter()
                .map(|s| s.points.iter().map(|p| [p.x, p.y]).collect())
                .collect();
            let all: Vec<u32> = (0..strokes.len() as u32).collect();
            let read = |n| recognize_math_region(&model, &ink, &all, &id, n);
            println!(
                "{}",
                json!({
                    "path": path, "line": line, "writer": row["writer"], "symbols": symbols,
                    "group": format!("{}-{}", GROUPS[group].0, GROUPS[group].1),
                    "strokes": strokes, "points": ink.point_count(), "latex": truth.latex,
                    "one": read(1)?, "five": read(5)?,
                })
            );
        }
    }
    if counts.iter().any(|&c| c != PER_GROUP) {
        return Err(format!("not enough lines per group: {counts:?}").into());
    }
    Ok(())
}
