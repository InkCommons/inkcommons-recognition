//! `inkrec`: command line tools for InkCommons Recognition.
//!
//! ```text
//! inkrec check-datasets data/datasets.toml
//! inkrec score references.tsv hypotheses.tsv
//! ```
//!
//! Score files are UTF-8, one sample per line: `id<TAB>text`. Every reference
//! id must have a hypothesis. Missing hypotheses count as empty text.

use inkcommons_eval::{manifest, metrics};
use std::collections::BTreeMap;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["check-datasets", path] => check_datasets(path),
        ["score", references, hypotheses] => score(references, hypotheses),
        _ => Err(
            "usage: inkrec check-datasets <file> | inkrec score <references.tsv> <hypotheses.tsv>"
                .into(),
        ),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

fn read(path: &str) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))
}

fn check_datasets(path: &str) -> Result<(), String> {
    match manifest::check(&read(path)?) {
        Ok(m) => {
            let approved = m.dataset.iter().filter(|d| d.status == "approved").count();
            println!("{} datasets, {approved} approved", m.dataset.len());
            Ok(())
        }
        Err(problems) => Err(problems.join("\n")),
    }
}

fn table(path: &str) -> Result<BTreeMap<String, String>, String> {
    let mut rows = BTreeMap::new();
    for (n, line) in read(path)?.lines().enumerate() {
        if line.is_empty() {
            continue;
        }
        let (id, text) = line
            .split_once('\t')
            .ok_or_else(|| format!("{path}:{}: expected id<TAB>text", n + 1))?;
        if rows.insert(id.to_string(), text.to_string()).is_some() {
            return Err(format!("{path}:{}: duplicate id {id}", n + 1));
        }
    }
    Ok(rows)
}

fn score(references: &str, hypotheses: &str) -> Result<(), String> {
    let references = table(references)?;
    let hypotheses = table(hypotheses)?;
    let (mut cer, mut wer) = (metrics::Tally::default(), metrics::Tally::default());
    let mut missing = 0;
    for (id, reference) in &references {
        let hypothesis = hypotheses.get(id).map(String::as_str).unwrap_or_else(|| {
            missing += 1;
            ""
        });
        cer.add(metrics::cer(reference, hypothesis));
        wer.add(metrics::wer(reference, hypothesis));
    }
    println!("samples\t{}", references.len());
    println!("missing\t{missing}");
    println!("cer\t{:.4}", cer.rate());
    println!("wer\t{:.4}", wer.rate());
    Ok(())
}
