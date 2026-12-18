//! `inkrec score-math`: label graph metrics over directories of `.lg` files.
//! References without strokes are compared by layout (symLG).

use inkcommons_eval::math::{compare, compare_layout, ratio, Summary};
use inkcommons_math::{lg, LabelGraph};
use std::collections::BTreeMap;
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
    let mut summary = Summary::default();
    if per_file {
        println!("id\tmissing\t{unit}\tdelta_c\tdelta_s\tdelta_r\tdelta_b\tdelta_bn\tdelta_e\tstructure\tlabel_errors");
    }
    for (id, reference) in &references {
        let hypothesis = hypotheses.get(id);
        let hypothesis_graph = hypothesis.unwrap_or(&empty);
        let c = if layout {
            compare_layout(reference, hypothesis_graph)
        } else {
            compare(reference, hypothesis_graph)
        }
        .map_err(|e| format!("{id}: {e}"))?;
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
        summary.add(&c, hypothesis.is_none());
    }
    if per_file {
        println!();
    }
    print_summary(&summary, layout);
    Ok(())
}

fn print_summary(s: &Summary, layout: bool) {
    let o = &s.objects;
    let p = &s.primitives;
    let rows: [(&str, String); 22] = [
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
            format!("{:.4}", s.total_rate_sum / s.expressions as f64),
        ),
        (
            "mean_delta_e",
            format!("{:.4}", s.weighted_rate_sum / s.expressions as f64),
        ),
    ];
    println!("metric\tvalue");
    if layout {
        println!("comparison\tlayout");
    }
    for (name, value) in rows {
        println!("{name}\t{value}");
    }
}
