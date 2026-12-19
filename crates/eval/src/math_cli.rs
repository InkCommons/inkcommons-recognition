//! `inkrec score-math`: label graph metrics over directories of `.lg` files.
//! References without strokes are compared by layout (symLG). Each summary
//! also gives separator-insensitive rows (`separator_*`): a `,` between two
//! digits is read as `.` in both graphs (`decimals::fold_graph`), so
//! `0,25` against `0.25` shows apart from other errors.

use inkcommons_eval::decimals::fold_graph;
use inkcommons_eval::math::{compare, compare_layout, ratio, Summary};
use inkcommons_math::{lg, LabelGraph};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// `.lg` files of a directory by file stem.
fn graphs(dir: &Path) -> Result<BTreeMap<String, LabelGraph>, String> {
    let mut out = BTreeMap::new();
    let entries = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for entry in entries {
        let path = entry.map_err(|e| format!("{}: {e}", dir.display()))?.path();
        if path.extension().and_then(|e| e.to_str()) != Some("lg") {
            continue;
        }
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let graph = lg::read(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        let id = path
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or("bad file name")?;
        out.insert(id.to_string(), graph);
    }
    Ok(out)
}

pub fn run(reference_dir: &Path, hypothesis_dir: &Path, per_file: bool) -> Result<(), String> {
    run_with(reference_dir, hypothesis_dir, per_file, &[])
}

/// As [`run`], with one more summary column per named subset of file stems
/// (for example the formulas written without the handwritten model shown).
pub fn run_with(
    reference_dir: &Path,
    hypothesis_dir: &Path,
    per_file: bool,
    subsets: &[(&str, &BTreeSet<String>)],
) -> Result<(), String> {
    let references = graphs(reference_dir)?;
    if references.is_empty() {
        return Err(format!("{}: no .lg files", reference_dir.display()));
    }
    let hypotheses = graphs(hypothesis_dir)?;
    let extra = hypotheses
        .keys()
        .filter(|id| !references.contains_key(*id))
        .count();
    if extra > 0 {
        eprintln!("score-math: {extra} hypotheses have no reference and are ignored");
    }
    // References without strokes, such as written prompts, are compared by
    // layout (symLG). A set is one or the other.
    let layout = references
        .values()
        .all(|g| g.symbols.iter().all(|s| s.strokes.is_empty()));
    if !layout
        && references
            .values()
            .any(|g| g.symbols.iter().all(|s| s.strokes.is_empty()))
    {
        return Err("references mix layout-only graphs and graphs with strokes".into());
    }
    let unit = if layout { "symbols" } else { "strokes" };
    let empty = LabelGraph::default();
    let columns = 1 + subsets.len();
    let mut summaries = vec![Summary::default(); columns];
    let mut folded = vec![Summary::default(); columns];
    if per_file {
        println!("id\tmissing\t{unit}\tdelta_c\tdelta_s\tdelta_r\tdelta_b\tdelta_bn\tdelta_e\tstructure\tlabel_errors");
    }
    for (id, reference) in &references {
        let hypothesis = hypotheses.get(id);
        let hypothesis_graph = hypothesis.unwrap_or(&empty);
        let score = |r: &LabelGraph, h: &LabelGraph| {
            if layout {
                compare_layout(r, h)
            } else {
                compare(r, h)
            }
            .map_err(|e| format!("{id}: {e}"))
        };
        let c = score(reference, hypothesis_graph)?;
        let f = score(&fold_graph(reference), &fold_graph(hypothesis_graph))?;
        if per_file {
            let p = &c.primitives;
            println!(
                "{id}\t{}\t{}\t{}\t{}\t{}\t{}\t{:.4}\t{:.4}\t{}\t{}",
                u8::from(hypothesis.is_none()),
                p.n,
                p.classes,
                p.segmentation,
                p.relations,
                p.total(),
                p.total_rate(),
                p.weighted_rate(),
                u8::from(c.objects.structure()),
                c.objects
                    .label_errors()
                    .map_or("-".into(), |e| e.to_string()),
            );
        }
        let missing = hypothesis.is_none();
        let member = std::iter::once(true).chain(subsets.iter().map(|(_, ids)| ids.contains(id)));
        for (k, member) in member.enumerate() {
            if member {
                summaries[k].add(&c, missing);
                folded[k].add(&f, missing);
            }
        }
    }
    if per_file {
        println!();
    }
    let names: Vec<&str> = subsets.iter().map(|(name, _)| *name).collect();
    print_summary(&summaries, &folded, &names, layout);
    Ok(())
}

fn mean(sum: f64, count: usize) -> f64 {
    if count == 0 {
        0.
    } else {
        sum / count as f64
    }
}

/// The rows of one summary column, and its separator-insensitive rows.
fn rows(s: &Summary, f: &Summary, layout: bool) -> Vec<(&'static str, String)> {
    let o = &s.objects;
    let p = &s.primitives;
    let mut rows = vec![
        ("expressions", s.expressions.to_string()),
        ("missing", s.missing.to_string()),
        ("expression_rate", format!("{:.4}", s.rate(s.within[0]))),
        ("within_1_error", format!("{:.4}", s.rate(s.within[1]))),
        ("within_2_errors", format!("{:.4}", s.rate(s.within[2]))),
        ("structure_rate", format!("{:.4}", s.rate(s.structure))),
        (
            "symbol_segments_recall",
            format!("{:.4}", ratio(o.segments, o.reference_symbols)),
        ),
        (
            "symbol_segments_precision",
            format!("{:.4}", ratio(o.segments, o.hypothesis_symbols)),
        ),
        (
            "symbol_classes_recall",
            format!("{:.4}", ratio(o.segments_and_classes, o.reference_symbols)),
        ),
        (
            "symbol_classes_precision",
            format!("{:.4}", ratio(o.segments_and_classes, o.hypothesis_symbols)),
        ),
        (
            "relations_recall",
            format!("{:.4}", ratio(o.relations, o.reference_relations)),
        ),
        (
            "relations_precision",
            format!("{:.4}", ratio(o.relations, o.hypothesis_relations)),
        ),
        (
            "relation_classes_recall",
            format!(
                "{:.4}",
                ratio(o.relations_and_classes, o.reference_relations)
            ),
        ),
        (
            "relation_classes_precision",
            format!(
                "{:.4}",
                ratio(o.relations_and_classes, o.hypothesis_relations)
            ),
        ),
        (if layout { "symbols" } else { "strokes" }, p.n.to_string()),
        ("delta_c", p.classes.to_string()),
        ("delta_s", p.segmentation.to_string()),
        ("delta_r", p.relations.to_string()),
        ("delta_l", p.edges().to_string()),
        ("delta_b", p.total().to_string()),
        (
            "mean_delta_bn",
            format!("{:.4}", mean(s.total_rate_sum, s.expressions)),
        ),
        (
            "mean_delta_e",
            format!("{:.4}", mean(s.weighted_rate_sum, s.expressions)),
        ),
    ];
    rows.extend([
        (
            "separator_expression_rate",
            format!("{:.4}", f.rate(f.within[0])),
        ),
        (
            "separator_within_1_error",
            format!("{:.4}", f.rate(f.within[1])),
        ),
        (
            "separator_within_2_errors",
            format!("{:.4}", f.rate(f.within[2])),
        ),
        ("separator_delta_c", f.primitives.classes.to_string()),
    ]);
    rows
}

/// One `metric` column, `value` for every reference, then one per subset.
fn print_summary(all: &[Summary], folded: &[Summary], subsets: &[&str], layout: bool) {
    let columns: Vec<_> = all
        .iter()
        .zip(folded)
        .map(|(s, f)| rows(s, f, layout))
        .collect();
    let header: Vec<&str> = std::iter::once("value")
        .chain(subsets.iter().copied())
        .collect();
    println!("metric\t{}", header.join("\t"));
    if layout {
        println!("comparison\t{}", vec!["layout"; header.len()].join("\t"));
    }
    for (i, (name, _)) in columns[0].iter().enumerate() {
        let values: Vec<&str> = columns.iter().map(|c| c[i].1.as_str()).collect();
        println!("{name}\t{}", values.join("\t"));
    }
}
