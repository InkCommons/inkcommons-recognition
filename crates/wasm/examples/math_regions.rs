//! Compare M5.2 page analysis with the maths lines of a corpus split: for
//! each annotated line, where do its strokes go? Prints one JSON summary.
use inkcommons_recognizer::page::{analyze_page, PageOptions};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::{env, fs, path::Path};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = env::args().collect();
    let [_, corpus, split] = args.as_slice() else {
        return Err("usage: math_regions CORPUS SPLIT".into());
    };
    let corpus = Path::new(corpus);
    let mut outcomes: BTreeMap<&str, usize> = BTreeMap::new();
    let (mut pages, mut lines, mut strokes, mut in_math) = (0, 0, 0, 0);
    let mut fraction_lines = 0;
    for row in fs::read_to_string(corpus.join(split).join("index.jsonl"))?.lines() {
        let row: Value = serde_json::from_str(row)?;
        let path = row["path"].as_str().ok_or("missing path")?;
        let (doc, annotation) =
            inkcommons_inkml::math::read(&fs::read_to_string(corpus.join(path))?)?;
        let layout = analyze_page(&doc.ink, PageOptions::default())?;
        let mut region_of = vec![None; doc.ink.strokes.len()];
        for (r, region) in layout.math.iter().enumerate() {
            for &s in region {
                region_of[s as usize] = Some(r);
            }
        }
        pages += 1;
        for line in annotation.ok_or("no maths annotation")?.regions {
            lines += 1;
            strokes += line.strokes.len();
            let truth = line.truth.ok_or("no truth")?;
            if truth.latex.contains("\\frac") {
                fraction_lines += 1;
            }
            let found: Vec<_> = line
                .strokes
                .iter()
                .map(|&s| region_of[s as usize])
                .collect();
            in_math += found.iter().flatten().count();
            let mut regions: Vec<_> = found.iter().flatten().collect();
            regions.sort();
            regions.dedup();
            let outcome = match (regions.as_slice(), found.iter().all(Option::is_some)) {
                ([], _) => "no maths region",
                ([r], true) if layout.math[**r].len() == line.strokes.len() => "one region, exact",
                ([_], true) => "one region with other strokes",
                ([_], false) => "part of the line in one region",
                (_, _) => "several regions",
            };
            *outcomes.entry(outcome).or_default() += 1;
        }
    }
    println!(
        "{}",
        json!({
            "pages": pages, "lines": lines, "lines_with_fractions": fraction_lines,
            "strokes": strokes, "strokes_in_maths_regions": in_math, "outcomes": outcomes,
        })
    );
    Ok(())
}
