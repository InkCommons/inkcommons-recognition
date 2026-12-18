//! Select the first pages of a maths corpus split for js/math-pages.mjs and
//! compute native page readings (M5.2 regions, one candidate). Prints one
//! JSON object per page: its strokes, the truth formula strokes and LaTeX,
//! and the native `recognize_math_page` result.
use inkcommons_recognizer::page::{recognize_math_page, PageOptions};
use inkcommons_recognizer::symbol_mlp::{StrokeModel, SymbolMlp};
use inkcommons_recognizer::Model;
use serde_json::{json, Value};
use std::{env, fs, path::Path};

fn load(dir: &Path, name: &str) -> Result<SymbolMlp, Box<dyn std::error::Error>> {
    Ok(SymbolMlp::from_bytes(
        &fs::read(dir.join(format!("{name}.safetensors")))?,
        &fs::read(dir.join(format!("{name}.alphabet.txt")))?,
    )?)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = env::args().collect();
    let [_, pairs, context, corpus, split, pages] = args.as_slice() else {
        return Err("usage: math_pages PAIRS_DIR CONTEXT_DIR CORPUS SPLIT PAGES".into());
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
    let index = fs::read_to_string(corpus.join(split).join("index.jsonl"))?;
    for row in index.lines().take(pages.parse()?) {
        let row: Value = serde_json::from_str(row)?;
        let path = row["path"].as_str().ok_or("missing path")?;
        let (doc, annotation) =
            inkcommons_inkml::math::read(&fs::read_to_string(corpus.join(path))?)?;
        let truth: Vec<Value> = annotation
            .ok_or("no maths annotation")?
            .regions
            .iter()
            .map(|r| json!({"strokes": r.strokes, "latex": r.truth.as_ref().map(|t| &t.latex)}))
            .collect();
        let strokes: Vec<Vec<[f32; 2]>> = doc
            .ink
            .strokes
            .iter()
            .map(|s| s.points.iter().map(|p| [p.x, p.y]).collect())
            .collect();
        let one = recognize_math_page(&model, &doc.ink, PageOptions::default(), &id, 1)?;
        println!(
            "{}",
            json!({
                "path": path, "strokes": strokes, "points": doc.ink.point_count(),
                "truth": truth, "one": one,
            })
        );
    }
    Ok(())
}
