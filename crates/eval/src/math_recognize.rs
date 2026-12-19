//! `inkrec math-recognize`: run the maths recogniser on every line of one
//! split of a maths corpus and write reference and hypothesis `.lg` files
//! for `inkrec score-math`.
use crate::{sha256, CliResult as Result};
use inkcommons_eval::math::{compare, compare_layout};
use inkcommons_math::{lg, Edge, GraphSymbol, LabelGraph, Symbol};
use inkcommons_recognizer::math_parse::{
    best_graph, candidate_graph, recognize_n_ranked, Rescoring,
};
use inkcommons_recognizer::math_prior::LatexPrior;
use inkcommons_recognizer::symbol_mlp::{StrokeModel, SymbolMlp};
use inkcommons_recognizer::{Ink, Model};
use serde_json::{json, Value};
use std::fs;
use std::path::{Component, Path};
use std::time::Instant;

pub(crate) fn load(dir: &Path, name: &str) -> Result<SymbolMlp> {
    let weights = fs::read(dir.join(format!("{name}.safetensors")))?;
    let alphabet = fs::read(dir.join(format!("{name}.alphabet.txt")))?;
    Ok(SymbolMlp::from_bytes(&weights, &alphabet)?)
}

/// Write `references/`, `hypotheses/` (best candidate), `latex.tsv` (canonical
/// LaTeX of each reference and first reading) and `run.json` into
/// the new directory `out`. Files are named `<page>-<line>.lg`. With
/// `candidates` above 1, `run.json` also gives the share of lines whose
/// reference is among the first `k` candidates, for each `k`. With `list`,
/// only the rows whose prompt belongs to that prompt list version are read:
/// in the volunteer maths corpus, lists 1 and 3 share the `test` split.
/// With `prior`, a LaTeX prior file and its weight, readings are rescored
/// (M8.11c, [`Rescoring`]). `pairs` and `context` may each list several
/// comma-separated directories, one per member of a seed ensemble: their
/// probabilities are averaged, or with `fuse` each member reads alone and
/// the n-best lists are merged by LaTeX, scored by the mean of the members'
/// scores. With `structure`, a penalty `P` in `[0, 1]`, candidates are
/// ranked after multiplying their score by `P` per structure violation
/// ([`inkcommons_recognizer::math_structure`]).
#[allow(clippy::too_many_arguments)]
pub fn run(
    pairs: &Path,
    context: &Path,
    root: &Path,
    split: &str,
    out: &Path,
    candidates: usize,
    score: bool,
    list: Option<u32>,
    prior: Option<(&Path, f32)>,
    fuse: bool,
    structure: Option<f32>,
) -> Result<()> {
    if !matches!(split, "train" | "valid" | "test") {
        return Err("split must be train, valid or test".into());
    }
    if candidates == 0 {
        return Err("expected at least one candidate".into());
    }
    let mut found = vec![0usize; candidates];
    let mut offered = 0usize;
    // Comma-separated model directories form a seed ensemble: by default the
    // members' probabilities are averaged; with `fuse`, each member reads
    // alone and the n-best lists are merged by LaTeX (mean score, 0 when a
    // member lacks the reading).
    let dirs = |p: &Path| -> Vec<std::path::PathBuf> {
        p.to_string_lossy()
            .split(',')
            .map(std::path::PathBuf::from)
            .collect()
    };
    let (pair_dirs, context_dirs) = (dirs(pairs), dirs(context));
    if pair_dirs.len() != context_dirs.len() {
        return Err("as many pairs as context directories".into());
    }
    let mut members = Vec::new();
    for (p, c) in pair_dirs.iter().zip(&context_dirs) {
        members.push((load(p, "pairs")?, load(c, "context")?));
    }
    if fuse && pair_dirs.len() < 2 {
        return Err("--fuse-nbest needs at least two model directories".into());
    }
    let singles: Vec<StrokeModel> = if fuse {
        pair_dirs
            .iter()
            .zip(&context_dirs)
            .map(|(p, c)| Ok(StrokeModel::new(load(p, "pairs")?, load(c, "context")?)?))
            .collect::<Result<_>>()?
    } else {
        Vec::new()
    };
    let model = StrokeModel::ensemble(members)?;
    // Exploration: INKREC_TTA="sx1.15,sx0.87,sh0.15,sh-0.15" adds readings of
    // stretched or sheared ink, fused with the plain one.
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
    let (mut ref_violations, mut hyp_violations) = (0usize, 0usize);
    let id = Model {
        id: "inkcommons-math-stroke-model".into(),
        version: "m8.9-local".into(),
    };
    let loaded = match prior {
        Some((path, weight)) => Some((
            LatexPrior::from_text(&fs::read_to_string(path)?)?,
            weight,
            sha256(&fs::read(path)?),
        )),
        None => None,
    };
    let rescoring = loaded.as_ref().map(|(prior, weight, _)| Rescoring {
        prior,
        weight: *weight,
    });
    let index = fs::read_to_string(root.join(split).join("index.jsonl"))?;
    fs::create_dir(out)?;
    fs::create_dir(out.join("references"))?;
    fs::create_dir(out.join("hypotheses"))?;
    let (mut lines, mut seconds, mut slowest) = (0usize, 0f64, 0f64);
    // Canonical LaTeX of each reference and first reading, by file stem.
    let mut latex = String::from("id\treference\thypothesis\n");
    // Lines of formulas written without the handwritten model shown, when the
    // capture page recorded `model_shown` (docs/data/math-capture.md).
    let mut unshown = std::collections::BTreeSet::new();
    let mut shown_counts = std::collections::BTreeMap::<&str, usize>::new();
    for row in index.lines() {
        let row: Value = serde_json::from_str(row)?;
        if let Some(list) = list {
            let prompt = row["prompt"]
                .as_str()
                .ok_or("--list needs index rows with a prompt")?;
            if inkcommons_eval::math_prompts::version_of(prompt) != Some(list) {
                continue;
            }
        }
        let model_shown = match row.get("model_shown") {
            None => None,
            Some(v) => Some(
                v.as_bool()
                    .ok_or("index row: model_shown must be a boolean")?,
            ),
        };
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
            // Written prompts have no stroke assignment: their reference is
            // the layout of the index row's LaTeX, compared by layout.
            let reference = match region.truth.as_ref() {
                Some(truth) => LabelGraph {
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
                },
                None => {
                    let latex = row["latex"][l]
                        .as_str()
                        .ok_or_else(|| format!("{path}: no truth and no LaTeX for line {l}"))?;
                    let mut graph = LabelGraph::from_latex(latex)
                        .map_err(|e| format!("{path}: line {l}: {e}"))?;
                    graph.symbols.iter_mut().for_each(|s| s.source = None);
                    graph
                }
            };
            let layout = region.truth.is_none();
            let score = |hypothesis: &LabelGraph| {
                if layout {
                    compare_layout(&reference, hypothesis)
                } else {
                    compare(&reference, hypothesis)
                }
            };
            let started = Instant::now();
            let read = |m: &StrokeModel, t: Option<(f32, f32)>| {
                let ink = match t {
                    None => doc.ink.clone(),
                    Some((sx, sh)) => {
                        let pts = region
                            .strokes
                            .iter()
                            .flat_map(|&s| &doc.ink.strokes[s as usize].points);
                        let (mut cx, mut cy, mut k) = (0f32, 0f32, 0f32);
                        for p in pts {
                            cx += p.x;
                            cy += p.y;
                            k += 1.;
                        }
                        let (cx, cy) = (cx / k.max(1.), cy / k.max(1.));
                        let mut v = doc.ink.clone();
                        for s in &mut v.strokes {
                            for p in &mut s.points {
                                p.x = cx + sx * (p.x - cx) + sh * (p.y - cy);
                            }
                        }
                        v
                    }
                };
                recognize_n_ranked(
                    m,
                    &ink,
                    &region.strokes,
                    &id,
                    candidates,
                    rescoring.as_ref(),
                    structure,
                )
                .map_err(|e| format!("{path}: line {l}: {e}"))
            };
            let mut readers: Vec<(&StrokeModel, Option<(f32, f32)>)> = Vec::new();
            let bases: Vec<&StrokeModel> = if fuse {
                singles.iter().collect()
            } else {
                vec![&model]
            };
            for m in &bases {
                readers.push((m, None));
                for &t in &tta {
                    readers.push((m, Some(t)));
                }
            }
            let result = if readers.len() > 1 {
                let mut fused: std::collections::BTreeMap<
                    String,
                    (f64, f64, inkcommons_recognizer::math::MathCandidate),
                > = Default::default();
                let mut first = None;
                for &(m, t) in &readers {
                    let r = read(m, t)?;
                    for c in &r.candidates {
                        let e = fused.entry(c.latex.clone()).or_insert((0., -1., c.clone()));
                        e.0 += c.score / readers.len() as f64;
                        if c.score > e.1 {
                            e.1 = c.score;
                            e.2 = c.clone();
                        }
                    }
                    first.get_or_insert(r);
                }
                let mut r = first.expect("one member");
                let mut list: Vec<_> = fused
                    .into_values()
                    .map(|(s, _, mut c)| {
                        c.score = s;
                        c
                    })
                    .collect();
                list.sort_by(|a, b| b.score.total_cmp(&a.score));
                list.truncate(candidates);
                r.candidates = list;
                r
            } else {
                read(&model, None)?
            };
            if inkcommons_recognizer::math_structure::violations(&reference) > 0 {
                ref_violations += 1;
            }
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
            if inkcommons_recognizer::math_structure::violations(&hypothesis) > 0 {
                hyp_violations += 1;
            }
            offered += result.candidates.len();
            for (k, candidate) in result.candidates.iter().enumerate() {
                let c = score(&candidate_graph(candidate))
                    .map_err(|e| format!("{path}: line {l}: {e}"))?;
                if c.objects.label_errors() == Some(0) {
                    found[k..].iter_mut().for_each(|f| *f += 1);
                    break;
                }
            }
            let name = format!("{page:08}-{l}.lg");
            let key = match model_shown {
                None => "absent",
                Some(true) => "true",
                Some(false) => "false",
            };
            *shown_counts.entry(key).or_default() += 1;
            if model_shown == Some(false) {
                unshown.insert(format!("{page:08}-{l}"));
            }
            fs::write(out.join("references").join(&name), lg::write(&reference))?;
            fs::write(out.join("hypotheses").join(&name), lg::write(&hypothesis))?;
            let tex = |g: &LabelGraph| {
                g.canonical_latex()
                    .unwrap_or_else(|e| format!("(invalid: {e})"))
            };
            latex.push_str(&format!(
                "{page:08}-{l}\t{}\t{}\n",
                tex(&reference),
                tex(&hypothesis)
            ));
            lines += 1;
        }
    }
    let digest = |dir: &Path, name: &str| -> Result<String> {
        Ok(sha256(&fs::read(dir.join(format!("{name}.safetensors")))?))
    };
    // One hash as a string, as before; a list for a seed ensemble.
    let hashes = |dirs: &[std::path::PathBuf], name: &str| -> Result<Value> {
        let all = dirs
            .iter()
            .map(|d| digest(d, name))
            .collect::<Result<Vec<_>>>()?;
        Ok(if all.len() == 1 {
            json!(all[0])
        } else {
            json!(all)
        })
    };
    let run = json!({
        "inkrec": env!("CARGO_PKG_VERSION"), "corpus": root, "split": split, "list": list,
        "prior_sha256": loaded.as_ref().map(|l| l.2.clone()), "prior_weight": loaded.as_ref().map(|l| l.1),
        "index_sha256": sha256(index.as_bytes()), "pairs_sha256": hashes(&pair_dirs, "pairs")?,
        "context_sha256": hashes(&context_dirs, "context")?, "lines": lines,
        "seconds": seconds, "slowest_seconds": slowest, "candidates": candidates,
        "mean_candidates": offered as f64 / lines.max(1) as f64,
        "top_k_exact": found.iter().map(|&f| f as f64 / lines.max(1) as f64).collect::<Vec<_>>(),
        "model_shown": shown_counts, "members": pair_dirs.len(), "fuse_nbest": fuse,
        "structure_penalty": structure, "references_with_violations": ref_violations,
        "hypotheses_with_violations": hyp_violations,
    });
    fs::write(out.join("latex.tsv"), latex)?;
    fs::write(out.join("run.json"), serde_json::to_vec_pretty(&run)?)?;
    println!(
        "{lines} lines in {seconds:.1} s (slowest {:.1} ms), exact within the first k: {:?}",
        slowest * 1000.,
        found
            .iter()
            .map(|&f| format!("{:.4}", f as f64 / lines.max(1) as f64))
            .collect::<Vec<_>>()
    );
    if score {
        // Next to every line, the lines written without the model shown, when
        // any line records the field.
        let recorded = shown_counts.keys().any(|k| *k != "absent");
        let subsets: Vec<(&str, &std::collections::BTreeSet<String>)> = if recorded {
            vec![("model_shown_false", &unshown)]
        } else {
            Vec::new()
        };
        crate::math_cli::run_with(
            &out.join("references"),
            &out.join("hypotheses"),
            false,
            &subsets,
        )?;
    }
    Ok(())
}
