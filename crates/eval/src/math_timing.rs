//! Exploration (2026-12-19): timing between consecutive strokes of maths
//! regions with stroke-level truth. Prints one row per consecutive pair:
//! `file  gap_ms  air  same  merge_p`, where `air` is the pen-up distance
//! over the region scale and `merge_p` the pair model's merge probability
//! (or -1 when the pair is not a candidate).
use crate::math_recognize::load;
use crate::CliResult as Result;
use inkcommons_recognizer::symbol_mlp::StrokeModel;
use serde_json::Value;
use std::fs;
use std::path::Path;

pub fn run(pairs: &Path, context: &Path, root: &Path, split: &str) -> Result<()> {
    let model = StrokeModel::new(load(pairs, "pairs")?, load(context, "context")?)?;
    let index = fs::read_to_string(root.join(split).join("index.jsonl"))?;
    println!("file\tgap_ms\tair\tsame\tmerge_p");
    for row in index.lines() {
        let row: Value = serde_json::from_str(row)?;
        let path = row["path"].as_str().ok_or("no path")?;
        let (doc, annotation) =
            inkcommons_inkml::math::read(&fs::read_to_string(root.join(path))?)?;
        let Some(annotation) = annotation else {
            continue;
        };
        for region in &annotation.regions {
            let Some(truth) = region.truth.as_ref() else {
                continue;
            };
            let n = region.strokes.len();
            let mut owner = vec![usize::MAX; n];
            for (k, s) in truth.symbols.iter().enumerate() {
                for r in &s.ink {
                    owner[r.stroke as usize] = k;
                }
            }
            let (scale, scores) = model.score_pairs(&doc.ink, &region.strokes)?;
            for a in 0..n.saturating_sub(1) {
                let sa = &doc.ink.strokes[region.strokes[a] as usize].points;
                let sb = &doc.ink.strokes[region.strokes[a + 1] as usize].points;
                let (Some(last), Some(first)) = (sa.last(), sb.first()) else {
                    continue;
                };
                let (Some(t0), Some(t1)) = (last.t, first.t) else {
                    continue;
                };
                let air = ((first.x - last.x).powi(2) + (first.y - last.y).powi(2)).sqrt() / scale;
                let p = scores
                    .iter()
                    .find(|s| s.a == a as u32 && s.b == a as u32 + 1)
                    .map_or(-1., |s| s.probabilities[1]);
                println!(
                    "{path}\t{:.1}\t{air:.3}\t{}\t{p:.4}",
                    t1 - t0,
                    u8::from(owner[a] == owner[a + 1] && owner[a] != usize::MAX)
                );
            }
        }
    }
    Ok(())
}
