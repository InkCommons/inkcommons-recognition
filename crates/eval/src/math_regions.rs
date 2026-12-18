//! `inkrec math-regions`: score the maths regions of page analysis against
//! the formula lines of a synthetic maths corpus split, then read each
//! matched region with the maths recogniser. Strokes outside every truth
//! region are text (prose lines of mixed and text pages).
//!
//! A proposed region matches a truth formula when the IoU of their stroke
//! sets is at least 0.5. Both sides are disjoint, so matches are one to one.
//! A formula is read exactly when the graph read from its matched region,
//! with page ordinals, equals the reference: a missing or extra stroke is
//! an error.
use crate::{sha256, CliResult as Result};
use inkcommons_eval::math::compare;
use inkcommons_math::{Edge, GraphSymbol, LabelGraph, Symbol};
use inkcommons_recognizer::math::MathTruth;
use inkcommons_recognizer::math_parse::{best_graph, recognize_n};
use inkcommons_recognizer::page::{analyze_page, PageOptions};
use inkcommons_recognizer::symbol_mlp::{StrokeModel, SymbolMlp};
use inkcommons_recognizer::Model;
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Component, Path};
use std::time::Instant;

fn load(dir: &Path, name: &str) -> Result<SymbolMlp> {
    let weights = fs::read(dir.join(format!("{name}.safetensors")))?;
    let alphabet = fs::read(dir.join(format!("{name}.alphabet.txt")))?;
    Ok(SymbolMlp::from_bytes(&weights, &alphabet)?)
}

/// The reference graph of a truth region, with page ordinals.
fn reference(truth: &MathTruth, strokes: &[u32]) -> Result<LabelGraph> {
    Ok(LabelGraph {
        symbols: truth
            .symbols
            .iter()
            .map(|s| {
                Ok(GraphSymbol {
                    symbol: Symbol::from_latex(&s.label)
                        .ok_or_else(|| format!("unknown label {}", s.label))?,
                    strokes: s.ink.iter().map(|r| strokes[r.stroke as usize]).collect(),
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
    })
}

#[derive(Default)]
struct Counts {
    pages: usize,
    formulas: usize,
    regions: usize,
    matched: usize,
    exact_regions: usize,
    read: usize,
    read_truth: usize,
    formula_strokes: usize,
    formula_strokes_in_regions: usize,
    text_strokes: usize,
    text_strokes_in_regions: usize,
    /// Regions with more text strokes than formula strokes.
    false_regions: usize,
    pages_with_false_regions: usize,
    region_seconds: f64,
}

fn rate(part: usize, whole: usize) -> f64 {
    if whole == 0 {
        0.
    } else {
        part as f64 / whole as f64
    }
}

/// Print one JSON summary and write it to `out` when given. With `truth`,
/// also read every truth line, for the ceiling of the expression rate.
pub fn run(
    pairs: &Path,
    context: &Path,
    root: &Path,
    split: &str,
    truth_lines: bool,
    out: Option<&Path>,
    misses: Option<&Path>,
) -> Result<()> {
    let mut missed = String::new();
    if !matches!(split, "train" | "valid" | "test") {
        return Err("split must be train, valid or test".into());
    }
    let model = StrokeModel::new(load(pairs, "pairs")?, load(context, "context")?)?;
    let id = Model {
        id: "inkcommons-math-stroke-model".into(),
        version: "m8.9-local".into(),
    };
    let index = fs::read_to_string(root.join(split).join("index.jsonl"))?;
    let mut c = Counts::default();
    for row in index.lines() {
        let row: Value = serde_json::from_str(row)?;
        let path = row["path"].as_str().ok_or("index row without a path")?;
        if !Path::new(path)
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
        {
            return Err(format!("{path}: unexpected path").into());
        }
        let (doc, annotation) =
            inkcommons_inkml::math::read(&fs::read_to_string(root.join(path))?)?;
        let truths = annotation
            .ok_or_else(|| format!("{path}: no maths annotation"))?
            .regions;
        let ink = &doc.ink;
        let started = Instant::now();
        let layout = analyze_page(ink, PageOptions::default())?;
        c.region_seconds += started.elapsed().as_secs_f64();
        let mut formula_of = vec![None; ink.strokes.len()];
        for (t, region) in truths.iter().enumerate() {
            for &s in &region.strokes {
                formula_of[s as usize] = Some(t);
            }
        }
        c.pages += 1;
        c.formulas += truths.len();
        c.regions += layout.math.len();
        let text = formula_of.iter().filter(|f| f.is_none()).count();
        c.text_strokes += text;
        c.formula_strokes += ink.strokes.len() - text;
        let mut page_false = false;
        let proposed: Vec<BTreeSet<u32>> = layout
            .math
            .iter()
            .map(|r| r.iter().copied().collect())
            .collect();
        for region in &proposed {
            let in_text = region
                .iter()
                .filter(|&&s| formula_of[s as usize].is_none())
                .count();
            c.text_strokes_in_regions += in_text;
            c.formula_strokes_in_regions += region.len() - in_text;
            if 2 * in_text > region.len() {
                c.false_regions += 1;
                page_false = true;
            }
        }
        c.pages_with_false_regions += usize::from(page_false);
        for (t, truth) in truths.iter().enumerate() {
            let graph = reference(
                truth
                    .truth
                    .as_ref()
                    .ok_or_else(|| format!("{path}: no truth"))?,
                &truth.strokes,
            )
            .map_err(|e| format!("{path}: line {t}: {e}"))?;
            let set: BTreeSet<u32> = truth.strokes.iter().copied().collect();
            let found = proposed.iter().find(|r| {
                let common = r.intersection(&set).count();
                2 * common >= r.len() + set.len() - common
            });
            let read = |strokes: &[u32]| -> Result<bool> {
                let result = recognize_n(&model, ink, strokes, &id, 1)?;
                let mut hypothesis = best_graph(&result).ok_or("no candidate")?;
                for symbol in &mut hypothesis.symbols {
                    for s in &mut symbol.strokes {
                        *s = strokes[*s as usize];
                    }
                }
                Ok(compare(&graph, &hypothesis)?.objects.label_errors() == Some(0))
            };
            if truth_lines {
                c.read_truth += usize::from(read(&truth.strokes)?);
            }
            if found != Some(&set) {
                // Labels of the truth strokes outside the region, and the
                // count of region strokes outside the formula.
                let region = found.cloned().unwrap_or_default();
                let t_truth = truth.truth.as_ref().expect("checked above");
                let labels: Vec<&str> = t_truth
                    .symbols
                    .iter()
                    .filter(|s| {
                        s.ink
                            .iter()
                            .any(|r| !region.contains(&truth.strokes[r.stroke as usize]))
                    })
                    .map(|s| s.label.as_str())
                    .collect();
                missed += &format!(
                    "{path}\t{t}\t{}\t{}\t{}\t{}\t{:?}\n",
                    t_truth.latex,
                    found.is_some(),
                    labels.join(" "),
                    region.difference(&set).count(),
                    set.difference(&region).collect::<Vec<_>>()
                );
            }
            let Some(region) = found else { continue };
            c.matched += 1;
            c.exact_regions += usize::from(*region == set);
            let strokes: Vec<u32> = region.iter().copied().collect();
            c.read += usize::from(read(&strokes).map_err(|e| format!("{path}: line {t}: {e}"))?);
        }
    }
    let digest = |dir: &Path, name: &str| -> Result<String> {
        Ok(sha256(&fs::read(dir.join(format!("{name}.safetensors")))?))
    };
    let summary = json!({
        "inkrec": env!("CARGO_PKG_VERSION"), "corpus": root, "split": split,
        "index_sha256": sha256(index.as_bytes()), "pairs_sha256": digest(pairs, "pairs")?,
        "context_sha256": digest(context, "context")?,
        "pages": c.pages, "formulas": c.formulas, "regions": c.regions,
        "matched": c.matched, "exact_regions": c.exact_regions,
        "recall": rate(c.matched, c.formulas), "precision": rate(c.matched, c.regions),
        "exact_region_recall": rate(c.exact_regions, c.formulas),
        "expression_rate": rate(c.read, c.formulas),
        "truth_line_expression_rate": truth_lines.then(|| rate(c.read_truth, c.formulas)),
        "formula_strokes": c.formula_strokes,
        "formula_stroke_recall": rate(c.formula_strokes_in_regions, c.formula_strokes),
        "text_strokes": c.text_strokes,
        "text_strokes_in_maths": rate(c.text_strokes_in_regions, c.text_strokes),
        "false_regions": c.false_regions,
        "false_regions_per_page": rate(c.false_regions, c.pages),
        "pages_with_false_regions": c.pages_with_false_regions,
        "analysis_ms_per_page": 1000. * c.region_seconds / c.pages.max(1) as f64,
    });
    let text = serde_json::to_string_pretty(&summary)?;
    println!("{text}");
    if let Some(misses) = misses {
        fs::write(misses, missed)?;
    }
    if let Some(out) = out {
        fs::write(out, text + "\n")?;
    }
    Ok(())
}
