//! `inkrec math-pairs`: stroke pair and symbol-in-context features of a
//! maths corpus, with labels from its reference label graphs.
//!
//! A candidate pair `(a, b)`, `a` written first, is labelled `merge` when
//! both strokes belong to one symbol, `R` when the symbol of `a` is the
//! parent of the symbol of `b` by relation `R`, `-R` when it is the child,
//! and `none` otherwise.
use crate::{sha256, CliResult as Result};
use inkcommons_math::Symbol;
use inkcommons_recognizer::stroke_graph::{
    candidates, context_features, pair_features, pair_labels, region_scale, CONTEXT_FEATURES,
    PAIR_FEATURES, SPACE_NEIGHBOURS, STROKE_GRAPH_VERSION, TIME_NEIGHBOURS,
};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{BufWriter, Write};
use std::path::{Component, Path};

const SPLITS: [&str; 3] = ["train", "valid", "test"];

/// How much of the reference the candidate graph can express.
#[derive(Default)]
struct Coverage {
    /// Symbols of two strokes or more, and those whose strokes are joined
    /// by candidate pairs inside the symbol.
    multi: usize,
    connected: usize,
    /// Reference relations, and those with a candidate pair between a
    /// stroke of the parent and a stroke of the child.
    relations: usize,
    linked: usize,
    /// Reference relations without a candidate pair, by relation.
    missed: BTreeMap<&'static str, usize>,
}

/// Whether `members` form one component through `pairs`.
fn connected(members: &[u32], pairs: &BTreeSet<(u32, u32)>) -> bool {
    let mut seen = vec![members[0]];
    let mut grew = true;
    while grew {
        grew = false;
        for &m in members {
            if !seen.contains(&m) && seen.iter().any(|&s| pairs.contains(&(s.min(m), s.max(m)))) {
                seen.push(m);
                grew = true;
            }
        }
    }
    seen.len() == members.len()
}

struct Out {
    features: BufWriter<fs::File>,
    rows: BufWriter<fs::File>,
}

impl Out {
    fn new(dir: &Path, name: &str) -> Result<Out> {
        Ok(Out {
            features: BufWriter::new(fs::File::create(dir.join(format!("{name}.f32")))?),
            rows: BufWriter::new(fs::File::create(dir.join(format!("{name}.tsv")))?),
        })
    }
    fn push(&mut self, values: &[f32], row: std::fmt::Arguments) -> Result<()> {
        for v in values {
            self.features.write_all(&v.to_le_bytes())?;
        }
        self.rows.write_fmt(row)?;
        Ok(())
    }
    fn finish(mut self) -> Result<()> {
        self.features.flush()?;
        self.rows.flush()?;
        Ok(())
    }
}

/// Write, for each split, `<split>.pairs.f32` and `.tsv`
/// (`label<TAB>page<TAB>line<TAB>a<TAB>b`) and `<split>.context.f32` and
/// `.tsv` (`label<TAB>page<TAB>line<TAB>symbol`), and a manifest, into the
/// new directory `out`. The manifest's `dataset_sources` gives, per split,
/// the registered datasets behind its ink
/// ([`crate::math_train::dataset_sources`]), which training checks.
pub fn prepare(root: &Path, out: &Path) -> Result<()> {
    let source = fs::read(root.join("manifest.json"))?;
    let manifest: Value = serde_json::from_slice(&source)?;
    if manifest["version"] != 1 || manifest["kind"] != "math" {
        return Err("expected a maths corpus manifest".into());
    }
    let version = crate::symbols::corpus_vocabulary(&manifest)?;
    let labels = pair_labels();
    let index_of: BTreeMap<&str, usize> = labels
        .iter()
        .enumerate()
        .map(|(i, l)| (l.as_str(), i))
        .collect();
    fs::create_dir(out)?;
    let mut counts = BTreeMap::new();
    let mut hashes = BTreeMap::new();
    let mut indexes = BTreeMap::new();
    let mut pair_counts: BTreeMap<&str, [usize; 3]> = BTreeMap::new();
    let mut coverage = BTreeMap::new();
    let mut sources = BTreeMap::new();
    for (s, split) in SPLITS.iter().enumerate() {
        let Ok(index) = fs::read_to_string(root.join(split).join("index.jsonl")) else {
            continue;
        };
        indexes.insert(*split, sha256(index.as_bytes()));
        sources.insert(*split, crate::math_train::dataset_sources(&manifest, split));
        let mut pairs_out = Out::new(out, &format!("{split}.pairs"))?;
        let mut context_out = Out::new(out, &format!("{split}.context"))?;
        let (mut n_pairs, mut n_symbols) = (0usize, 0usize);
        let mut cover = Coverage::default();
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
                let at = |e: &dyn std::fmt::Display| format!("{path}: line {l}: {e}");
                let mut owner = vec![usize::MAX; region.strokes.len()];
                let mut members: Vec<Vec<u32>> = Vec::new();
                for (k, symbol) in truth.symbols.iter().enumerate() {
                    if !Symbol::from_latex(&symbol.label).is_some_and(|s| version.contains(s)) {
                        return Err(at(&format!("unknown label {}", symbol.label)).into());
                    }
                    let mut own: Vec<u32> = symbol.ink.iter().map(|r| r.stroke).collect();
                    own.sort_unstable();
                    for &i in &own {
                        owner[i as usize] = k;
                    }
                    members.push(own);
                }
                let mut relations = BTreeMap::new();
                for r in &truth.relations {
                    relations.insert((r.parent as usize, r.child as usize), r.relation);
                }
                let ink = &doc.ink;
                let strokes = &region.strokes;
                let scale = region_scale(ink, strokes).map_err(|e| at(&e))?;
                let pairs = candidates(ink, strokes).map_err(|e| at(&e))?;
                for &(a, b) in &pairs {
                    let (sa, sb) = (owner[a as usize], owner[b as usize]);
                    let label = if sa == sb {
                        "merge".to_string()
                    } else if let Some(r) = relations.get(&(sa, sb)) {
                        r.name().to_string()
                    } else if let Some(r) = relations.get(&(sb, sa)) {
                        format!("-{}", r.name())
                    } else {
                        "none".to_string()
                    };
                    let values = pair_features(ink, strokes, a, b, scale).map_err(|e| at(&e))?;
                    let class = index_of[label.as_str()];
                    pair_counts.entry(&labels[class]).or_default()[s] += 1;
                    pairs_out.push(&values, format_args!("{label}\t{id}\t{l}\t{a}\t{b}\n"))?;
                    n_pairs += 1;
                }
                let set: BTreeSet<(u32, u32)> = pairs.iter().copied().collect();
                for (k, own) in members.iter().enumerate() {
                    if own.len() > 1 {
                        cover.multi += 1;
                        cover.connected += usize::from(connected(own, &set));
                    }
                    let values = context_features(ink, strokes, own, scale).map_err(|e| at(&e))?;
                    let label = &truth.symbols[k].label;
                    context_out.push(&values, format_args!("{label}\t{id}\t{l}\t{k}\n"))?;
                    n_symbols += 1;
                }
                for (&(p, c), relation) in &relations {
                    cover.relations += 1;
                    let linked = members[p].iter().any(|&x| {
                        members[c]
                            .iter()
                            .any(|&y| set.contains(&(x.min(y), x.max(y))))
                    });
                    cover.linked += usize::from(linked);
                    if !linked {
                        *cover.missed.entry(relation.name()).or_default() += 1;
                    }
                }
            }
        }
        pairs_out.finish()?;
        context_out.finish()?;
        counts.insert(*split, json!({"pairs": n_pairs, "symbols": n_symbols}));
        coverage.insert(
            *split,
            json!({"multi_stroke_symbols": cover.multi, "connected": cover.connected,
                   "relations": cover.relations, "linked": cover.linked,
                   "missed": cover.missed}),
        );
        for name in ["pairs.f32", "pairs.tsv", "context.f32", "context.tsv"] {
            let file = format!("{split}.{name}");
            hashes.insert(file.clone(), sha256(&fs::read(out.join(&file))?));
        }
    }
    if counts.is_empty() {
        return Err("no split index in the corpus".into());
    }
    let run = json!({
        "inkrec": env!("CARGO_PKG_VERSION"), "features": "inkcommons-stroke-graph",
        "features_version": STROKE_GRAPH_VERSION, "pair_values": PAIR_FEATURES,
        "context_values": CONTEXT_FEATURES, "time_neighbours": TIME_NEIGHBOURS,
        "space_neighbours": SPACE_NEIGHBOURS,
        "vocabulary": version.name(),
        "pair_labels": labels, "classes": version.symbols().map(Symbol::latex).collect::<Vec<_>>(),
        "corpus": root, "manifest_sha256": sha256(&source),
        "engine_commit": manifest["engine_commit"], "grammar": manifest["grammar"],
        "indexes": indexes, "dataset_sources": sources, "counts": counts, "pair_counts": pair_counts,
        "coverage": coverage, "sha256": hashes,
    });
    fs::write(out.join("manifest.json"), serde_json::to_vec_pretty(&run)?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use inkcommons_math::Relation;

    #[test]
    fn labels_cover_both_directions_of_every_relation() {
        let labels = pair_labels();
        assert_eq!(labels.len(), 2 + 2 * Relation::ALL.len());
        assert_eq!(&labels[..4], ["none", "merge", "Right", "-Right"]);
    }

    #[test]
    fn components_follow_candidate_pairs() {
        let pairs = BTreeSet::from([(0, 1), (1, 3)]);
        assert!(connected(&[0, 1, 3], &pairs));
        assert!(!connected(&[0, 2], &pairs));
        assert!(connected(&[2], &pairs));
    }
}
