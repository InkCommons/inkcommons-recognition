//! `inkrec math-symbols`: isolated symbol features from a synthetic maths
//! corpus (`inksynth math`), one file pair per split.
use crate::{sha256, CliResult as Result};
use inkcommons_math::{Symbol, Version};
use inkcommons_recognizer::symbol::{symbol_features, SYMBOL_FEATURES, SYMBOL_FEATURES_VERSION};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs;
use std::io::{BufWriter, Write};
use std::path::{Component, Path};

const SPLITS: [&str; 3] = ["train", "valid", "test"];

/// Write `<split>.f32` (little-endian rows of `SYMBOL_FEATURES` values),
/// `<split>.tsv` (`label<TAB>page<TAB>line<TAB>symbol` per row) and a
/// manifest into the new directory `out`.
pub fn prepare(root: &Path, out: &Path) -> Result<()> {
    let source = fs::read(root.join("manifest.json"))?;
    let manifest: Value = serde_json::from_slice(&source)?;
    if manifest["version"] != 1 || manifest["kind"] != "math" {
        return Err("expected an inksynth math manifest".into());
    }
    let version = corpus_vocabulary(&manifest)?;
    let labels: BTreeMap<&str, usize> = version
        .symbols()
        .enumerate()
        .map(|(i, s)| (s.latex(), i))
        .collect();
    fs::create_dir(out)?;
    let (mut counts, mut hashes, mut indexes) = (BTreeMap::new(), BTreeMap::new(), BTreeMap::new());
    let mut classes = vec![[0usize; 3]; labels.len()];
    for (s, split) in SPLITS.iter().enumerate() {
        let Ok(index) = fs::read_to_string(root.join(split).join("index.jsonl")) else {
            continue;
        };
        indexes.insert(*split, sha256(index.as_bytes()));
        let features = out.join(format!("{split}.f32"));
        let rows = out.join(format!("{split}.tsv"));
        let mut f = BufWriter::new(fs::File::create(&features)?);
        let mut r = BufWriter::new(fs::File::create(&rows)?);
        let mut count = 0;
        for line in index.lines() {
            let row: Value = serde_json::from_str(line)?;
            let path = row["path"].as_str().ok_or("index row without a path")?;
            let id = row["id"].as_u64().ok_or("index row without an id")?;
            if !Path::new(path).starts_with(split)
                || !Path::new(path)
                    .components()
                    .all(|c| matches!(c, Component::Normal(_)))
            {
                return Err(format!("{path}: outside its split").into());
            }
            let (doc, annotation) =
                inkcommons_inkml::math::read(&fs::read_to_string(root.join(path))?)?;
            let annotation = annotation.ok_or_else(|| format!("{path}: no maths annotation"))?;
            for (l, region) in annotation.regions.iter().enumerate() {
                let truth = region
                    .truth
                    .as_ref()
                    .ok_or_else(|| format!("{path}: no truth"))?;
                for (k, symbol) in truth.symbols.iter().enumerate() {
                    let strokes: Vec<u32> = symbol
                        .ink
                        .iter()
                        .map(|range| region.strokes[range.stroke as usize])
                        .collect();
                    let values = symbol_features(&doc.ink, &strokes)
                        .map_err(|e| format!("{path}: line {l} symbol {k}: {e}"))?;
                    let class = *labels
                        .get(symbol.label.as_str())
                        .ok_or_else(|| format!("{path}: unknown label {}", symbol.label))?;
                    classes[class][s] += 1;
                    for v in values {
                        f.write_all(&v.to_le_bytes())?;
                    }
                    writeln!(r, "{}\t{id}\t{l}\t{k}", symbol.label)?;
                    count += 1;
                }
            }
        }
        f.flush()?;
        r.flush()?;
        drop((f, r));
        counts.insert(*split, count);
        hashes.insert(format!("{split}.f32"), sha256(&fs::read(features)?));
        hashes.insert(format!("{split}.tsv"), sha256(&fs::read(rows)?));
    }
    if counts.is_empty() {
        return Err("no split index in the corpus".into());
    }
    let per_class: BTreeMap<&str, [usize; 3]> = labels
        .iter()
        .map(|(&label, &i)| (label, classes[i]))
        .collect();
    let run = json!({
        "inkrec": env!("CARGO_PKG_VERSION"), "features": "inkcommons-symbol",
        "features_version": SYMBOL_FEATURES_VERSION, "values": SYMBOL_FEATURES,
        "vocabulary": version.name(),
        "classes": version.symbols().map(Symbol::latex).collect::<Vec<_>>(),
        "corpus": root, "manifest_sha256": sha256(&source), "engine_commit": manifest["engine_commit"],
        "grammar": manifest["grammar"], "indexes": indexes, "counts": counts,
        "class_counts": per_class, "sha256": hashes,
    });
    fs::write(out.join("manifest.json"), serde_json::to_vec_pretty(&run)?)?;
    Ok(())
}

/// The vocabulary a corpus manifest declares; corpora written before
/// vocabulary v2 (ADR 0039) without the field are v1.
pub fn corpus_vocabulary(manifest: &Value) -> Result<Version> {
    match manifest.get("vocabulary").and_then(Value::as_str) {
        None => Ok(Version::V1),
        Some(name) => Version::from_name(name)
            .ok_or_else(|| format!("unknown maths vocabulary {name}").into()),
    }
}
