//! Detexify training data: isolated symbols from the PostgreSQL dump
//! (`detexify.sql`, decompressed) and `symbols.json`. Only samples whose
//! Detexify symbol maps to vocabulary v1 are converted. See
//! docs/datasets/loaders.md.
use crate::output::partition;
use crate::{hash, Inputs, Result};
use inkcommons_math::{GraphSymbol, LabelGraph, Symbol};
use inkcommons_recognizer::math::{
    MathAnnotation, MathRegion, MathTruth, MathTruthSymbol, MATH_VOCABULARY,
};
use inkcommons_recognizer::{Ink, InkRange, Point, Stroke};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::Path;

const SHARD: usize = 250;
const SPLITS: [&str; 3] = ["train", "valid", "test"];

/// Detexify symbol id, its LaTeX command in `symbols.json`, and the
/// vocabulary v1 label. Variants are mapped by glyph: the engine draws
/// `\epsilon` as ε (`\varepsilon`) and `\phi` as φ (`\varphi`), so the
/// lunate ϵ and the closed ϕ are left out. `\leqslant` and `\geqslant` are
/// accepted written forms of `\leq` and `\geq`. `\surd` is left out: a
/// radical sign needs a radicand in a label graph.
pub const MAPPING: &[(&str, &str, &str)] = &[
    ("latex2e-OT1-_alpha", "\\alpha", "\\alpha"),
    ("latex2e-OT1-_beta", "\\beta", "\\beta"),
    ("latex2e-OT1-_gamma", "\\gamma", "\\gamma"),
    ("latex2e-OT1-_delta", "\\delta", "\\delta"),
    ("latex2e-OT1-_varepsilon", "\\varepsilon", "\\epsilon"),
    ("latex2e-OT1-_theta", "\\theta", "\\theta"),
    ("latex2e-OT1-_lambda", "\\lambda", "\\lambda"),
    ("latex2e-OT1-_mu", "\\mu", "\\mu"),
    ("latex2e-OT1-_pi", "\\pi", "\\pi"),
    ("latex2e-OT1-_rho", "\\rho", "\\rho"),
    ("latex2e-OT1-_sigma", "\\sigma", "\\sigma"),
    ("latex2e-OT1-_tau", "\\tau", "\\tau"),
    ("latex2e-OT1-_varphi", "\\varphi", "\\phi"),
    ("latex2e-OT1-_omega", "\\omega", "\\omega"),
    ("latex2e-OT1-_Delta", "\\Delta", "\\Delta"),
    ("latex2e-OT1-_Sigma", "\\Sigma", "\\Sigma"),
    ("latex2e-OT1-_Pi", "\\Pi", "\\Pi"),
    ("latex2e-OT1-_Omega", "\\Omega", "\\Omega"),
    ("latex2e-OT1-_pm", "\\pm", "\\pm"),
    ("latex2e-OT1-_times", "\\times", "\\times"),
    ("latex2e-OT1-_div", "\\div", "\\div"),
    ("latex2e-OT1-_cdot", "\\cdot", "\\cdot"),
    ("latex2e-OT1-/", "/", "/"),
    ("latex2e-OT1-_prime", "\\prime", "'"),
    ("amssymb-OT1-_neq", "\\neq", "\\neq"),
    ("latex2e-OT1-_textless", "\\textless", "<"),
    ("latex2e-OT1-_textgreater", "\\textgreater", ">"),
    ("amssymb-OT1-_leq", "\\leq", "\\leq"),
    ("amssymb-OT1-_leqslant", "\\leqslant", "\\leq"),
    ("amssymb-OT1-_geq", "\\geq", "\\geq"),
    ("amssymb-OT1-_geqslant", "\\geqslant", "\\geq"),
    ("latex2e-OT1-_approx", "\\approx", "\\approx"),
    ("latex2e-OT1-_rightarrow", "\\rightarrow", "\\to"),
    ("latex2e-OT1-[", "[", "["),
    ("latex2e-OT1-]", "]", "]"),
    ("latex2e-OT1-_{", "\\{", "\\{"),
    ("latex2e-OT1-_}", "\\}", "\\}"),
    ("latex2e-OT1-_textbraceleft", "\\textbraceleft", "\\{"),
    ("latex2e-OT1-_textbraceright", "\\textbraceright", "\\}"),
    ("latex2e-OT1-|", "|", "|"),
    ("latex2e-OT1-_mid", "\\mid", "|"),
    ("latex2e-OT1-_textbar", "\\textbar", "|"),
    ("latex2e-OT1-_sum", "\\sum", "\\sum"),
    ("latex2e-OT1-_prod", "\\prod", "\\prod"),
    ("latex2e-OT1-_int", "\\int", "\\int"),
    ("latex2e-OT1-_infty", "\\infty", "\\infty"),
];

/// Notice for the converted corpus, a Derivative Database under the ODbL.
pub const NOTICE: &str = "\
This corpus is converted from the Detexify training data
(https://github.com/kirel/detexify-data), made available under the Open
Database License 1.0 (ODbL): https://opendatacommons.org/licenses/odbl/1-0/.
It is a Derivative Database and stays under the ODbL 1.0. The conversion
method is `inkcorpus convert --format detexify` in
https://github.com/InkCommons/inkcommons-recognition (crates/corpora).
Only strokes and symbol labels are kept.
";

/// Undo the escapes of the PostgreSQL COPY text format. `\N` is NULL.
fn unescape(field: &str) -> Result<Option<String>> {
    if field == "\\N" {
        return Ok(None);
    }
    let mut out = String::with_capacity(field.len());
    let mut chars = field.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        out.push(match chars.next() {
            Some('\\') => '\\',
            Some('t') => '\t',
            Some('n') => '\n',
            Some('r') => '\r',
            Some('b') => '\u{8}',
            Some('f') => '\u{c}',
            Some('v') => '\u{b}',
            _ => return Err("unsupported escape in the COPY data".into()),
        });
    }
    Ok(Some(out))
}

/// A row `(id, key, strokes)` of the `samples` table. NULL is `None`.
type Row = (u64, Option<String>, Option<String>);

/// Rows of the `samples` table, in dump order.
fn rows(dump: &str) -> Result<Vec<Row>> {
    let mut lines = dump.lines();
    lines
        .by_ref()
        .find(|l| l.starts_with("COPY samples (id, key, strokes) FROM stdin;"))
        .ok_or("no COPY block for the samples table")?;
    let mut rows = Vec::new();
    for line in lines.by_ref() {
        if line == "\\." {
            return Ok(rows);
        }
        let fields: Vec<&str> = line.split('\t').collect();
        let [id, key, strokes] = fields[..] else {
            return Err("expected three fields per sample".into());
        };
        let id = id.parse().map_err(|_| "invalid sample id")?;
        rows.push((id, unescape(key)?, unescape(strokes)?));
    }
    Err("unterminated COPY block".into())
}

/// Strokes as `[[[x, y, t], ...], ...]`, time in milliseconds since the
/// epoch. Times become relative to the first point. Empty ink is `None`.
fn ink(strokes: &str) -> Result<Option<Ink>> {
    let strokes: Vec<Vec<[f64; 3]>> =
        serde_json::from_str(strokes).map_err(|_| "expected [[[x, y, t], ...], ...] strokes")?;
    if strokes.is_empty() || strokes.iter().any(Vec::is_empty) {
        return Ok(None);
    }
    let origin = strokes[0][0][2];
    let strokes = strokes
        .iter()
        .map(|s| Stroke {
            points: s
                .iter()
                .map(|&[x, y, t]| Point {
                    x: x as f32,
                    y: y as f32,
                    t: Some((t - origin) as f32),
                    pressure: None,
                })
                .collect(),
        })
        .collect();
    Ok(Some(Ink { strokes }))
}

/// One maths region that holds every stroke, owned by one reference symbol.
fn annotation(ink: &Ink, symbol: Symbol) -> Result<MathAnnotation> {
    let graph = LabelGraph {
        symbols: vec![GraphSymbol {
            symbol,
            strokes: Vec::new(),
            source: None,
        }],
        edges: Vec::new(),
    };
    let ranges = ink
        .strokes
        .iter()
        .enumerate()
        .map(|(i, s)| InkRange {
            stroke: i as u32,
            start: 0,
            end: s.points.len() as u32,
        })
        .collect();
    Ok(MathAnnotation {
        regions: vec![MathRegion {
            strokes: (0..ink.strokes.len() as u32).collect(),
            truth: Some(MathTruth {
                symbols: vec![MathTruthSymbol {
                    label: symbol.latex().into(),
                    ink: ranges,
                }],
                relations: Vec::new(),
                latex: graph.canonical_latex()?,
            }),
            result: None,
        }],
    })
}

/// Convert into the new directory `out`. Returns the number of samples.
pub fn convert(inputs: &mut Inputs, out: &Path, source: Value) -> Result<usize> {
    let symbols: Vec<Value> = serde_json::from_str(&inputs.read("symbols.json")?)?;
    let commands: BTreeMap<&str, &str> = symbols
        .iter()
        .filter_map(|s| Some((s["id"].as_str()?, s["command"].as_str()?)))
        .collect();
    let mapping: BTreeMap<&str, (&str, Symbol)> = MAPPING
        .iter()
        .map(|&(key, command, label)| {
            let symbol = Symbol::from_latex(label).ok_or("mapping outside vocabulary v1")?;
            Ok((key, (command, symbol)))
        })
        .collect::<Result<_>>()?;
    let dump = inputs.read("detexify.sql")?;
    fs::create_dir_all(out.parent().ok_or("expected new output directory")?)?;
    fs::create_dir(out)?;
    // Only the directory reserved above is removed on failure.
    let result = write(inputs, out, source, &dump, &commands, &mapping);
    if result.is_err() {
        fs::remove_dir_all(out)?;
    }
    result
}

fn write(
    inputs: &Inputs,
    out: &Path,
    source: Value,
    dump: &str,
    commands: &BTreeMap<&str, &str>,
    mapping: &BTreeMap<&str, (&str, Symbol)>,
) -> Result<usize> {
    let mut indexes: Vec<Option<BufWriter<File>>> = SPLITS.iter().map(|_| None).collect();
    let mut counts = [0usize; 3];
    let mut classes: BTreeMap<&str, [usize; 3]> = BTreeMap::new();
    let mut unmapped: BTreeMap<String, usize> = BTreeMap::new();
    let mut empty = 0;
    for (id, key, strokes) in rows(dump)? {
        let key = key.ok_or("sample without a key")?;
        let Some(&(command, symbol)) = mapping.get(key.as_str()) else {
            *unmapped.entry(key).or_default() += 1;
            continue;
        };
        if commands.get(key.as_str()) != Some(&command) {
            return Err(format!("{key}: symbols.json does not list it as {command}").into());
        }
        let strokes = strokes.ok_or("sample without strokes")?;
        let Some(ink) = ink(&strokes).map_err(|e| format!("sample {id}: {e}"))? else {
            empty += 1;
            continue;
        };
        // Identical ink always lands in the same split.
        let split = SPLITS
            .iter()
            .position(|&s| s == partition(&hash(&strokes)))
            .unwrap();
        let name = SPLITS[split];
        if indexes[split].is_none() {
            fs::create_dir(out.join(name))?;
            indexes[split] = Some(BufWriter::new(File::create(
                out.join(name).join("index.jsonl"),
            )?));
        }
        let shard = format!("{name}/{:05}", counts[split] / SHARD);
        if counts[split] % SHARD == 0 {
            fs::create_dir(out.join(&shard))?;
        }
        let path = format!("{shard}/{id:08}.inkml");
        let label = symbol.latex();
        let provenance = json!({"dataset": source["id"], "format": "detexify", "sample": id,
                                "key": key, "y_axis": "down", "time": "ms since the first point"});
        let xml = inkcommons_inkml::math::write(
            &ink,
            &annotation(&ink, symbol)?,
            &[("source", &provenance.to_string())],
        )?;
        fs::write(out.join(&path), xml)?;
        let row = json!({"path": path, "id": id, "label": label, "key": key,
                         "strokes": ink.strokes.len(), "points": ink.point_count()});
        writeln!(indexes[split].as_mut().unwrap(), "{row}")?;
        counts[split] += 1;
        classes.entry(label).or_default()[split] += 1;
    }
    let samples: usize = counts.iter().sum();
    if samples == 0 {
        return Err("no sample maps to vocabulary v1".into());
    }
    for index in indexes.iter_mut().flatten() {
        index.flush()?;
    }
    let manifest = json!({
        "version": 1, "kind": "math", "converter": "inkcorpus", "format": "detexify",
        "generator": env!("CARGO_PKG_VERSION"), "vocabulary": MATH_VOCABULARY,
        "annotation": inkcommons_inkml::math::TYPE, "sources": [source],
        "inputs_sha256": inputs.fingerprint()?, "samples": samples,
        "counts": SPLITS.iter().zip(counts).filter(|(_, n)| *n > 0)
            .map(|(s, n)| (s.to_string(), n)).collect::<BTreeMap<_, _>>(),
        "class_counts": classes, "skipped": {"empty": empty, "unmapped": unmapped},
        "mapping": MAPPING,
        "split_algorithm": "SHA-256 of seed:SHA-256(strokes JSON text), first u64 big-endian mod 10, 8/1/1 train/valid/test. Per sample: Detexify has no writer IDs, so writers can cross splits",
        "config": {"shard_size": SHARD, "split_seed": crate::output::SEED},
    });
    if source["synthetic"] != true {
        fs::write(out.join("NOTICE"), NOTICE)?;
    }
    fs::write(
        out.join("manifest.json"),
        serde_json::to_vec_pretty(&manifest)?,
    )?;
    Ok(samples)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_mapped_label_is_a_lone_symbol_with_canonical_latex() {
        let empty = Ink {
            strokes: vec![Stroke {
                points: vec![Point::new(0.0, 0.0)],
            }],
        };
        for &(_, _, label) in MAPPING {
            let symbol = Symbol::from_latex(label).unwrap();
            let annotation = annotation(&empty, symbol).unwrap();
            annotation.validate_for(&empty).unwrap();
        }
    }

    #[test]
    fn copy_escapes_and_null() {
        assert_eq!(unescape("a\\\\b\\tc").unwrap().unwrap(), "a\\b\tc");
        assert_eq!(unescape("\\N").unwrap(), None);
        assert!(unescape("\\x41").is_err());
    }

    #[test]
    fn times_start_at_the_first_point() {
        let two = ink("[[[1,2,1000],[3,4,1016]],[[5,6.5,1100]]]")
            .unwrap()
            .unwrap();
        assert_eq!(two.strokes.len(), 2);
        assert_eq!(two.strokes[0].points[1].t, Some(16.0));
        assert_eq!(two.strokes[1].points[0].y, 6.5);
        assert!(ink("[]").unwrap().is_none());
        assert!(ink("[[]]").unwrap().is_none());
        assert!(ink("[[[1,2]]]").is_err());
    }
}
