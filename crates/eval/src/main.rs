//! `inkrec`: command line tools for InkCommons Recognition.
//!
//! ```text
//! inkrec check-datasets data/datasets.toml
//! inkrec check-texts data/texts.toml [--training-chars]
//! inkrec build-lm data/texts.toml out [--exclude-nluk FILE | --exclude-nluk-tokens FILE]
//! inkrec image-features corpus out
//! inkrec batch model.safetensors corpus valid out [--beam WIDTH [--lm DIR ORDER WEIGHT WORD_BONUS [CHAR_BONUS] | --lexicon DIR COST]]
//! inkrec score references.tsv hypotheses.tsv [--per-sample]
//! inkrec score-math reference_dir hypothesis_dir [--per-file]
//! ```
//!
//! Score files are UTF-8, one sample per line: `id<TAB>text`.
//! Missing hypotheses count as empty text.
//! Maths graphs are `.lg` files paired by file stem. A missing hypothesis is
//! scored as an empty graph.

mod batch;
mod images;
mod lm;
mod math_cli;

use inkcommons_eval::manifest;
use inkcommons_eval::metrics::{Tally, Variant};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::process::ExitCode;

type CliResult<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn sha256(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["check-datasets", path] => check_datasets(path),
        ["check-texts", path] => check_texts(path, false),
        ["check-texts", path, "--training-chars"] => check_texts(path, true),
        ["build-lm", register, out] => {
            lm::run(register.as_ref(), out.as_ref(), None).map_err(|e| format!("build-lm: {e}"))
        }
        ["build-lm", register, out, "--exclude-nluk", path] => {
            lm::run(register.as_ref(), out.as_ref(), Some(lm::Filter::Isolated(path.as_ref())))
                .map_err(|e| format!("build-lm: {e}"))
        }
        ["build-lm", register, out, "--exclude-nluk-tokens", path] => {
            lm::run(register.as_ref(), out.as_ref(), Some(lm::Filter::Tokens(path.as_ref())))
                .map_err(|e| format!("build-lm: {e}"))
        }
        ["image-features", root, out] => images::prepare(root.as_ref(),out.as_ref()).map_err(|e| e.to_string()),
        ["batch", model, corpus, split, out, ref flags @ ..] => {
            batch::run(model.as_ref(), corpus.as_ref(), split, out.as_ref(), flags)
                .map_err(|e| format!("batch: {e}"))
        }
        ["score", references, hypotheses] => score(references, hypotheses, false),
        ["score", references, hypotheses, "--per-sample"] => score(references, hypotheses, true),
        ["score-math", references, hypotheses] => {
            math_cli::run(references.as_ref(), hypotheses.as_ref(), false)
        }
        ["score-math", references, hypotheses, "--per-file"] => {
            math_cli::run(references.as_ref(), hypotheses.as_ref(), true)
        }
        _ => Err("usage: inkrec check-datasets <file>\n\
             inkrec check-texts <file> [--training-chars]\n\
             inkrec build-lm <texts.toml> <out> [--exclude-nluk FILE | --exclude-nluk-tokens FILE]\n\
             inkrec image-features <corpus> <out>\n\
             inkrec batch <model.safetensors> <corpus> <split> <out> \
             [--beam WIDTH [--lm DIR ORDER WEIGHT WORD_BONUS [CHAR_BONUS] | --lexicon DIR COST]]\n\
             inkrec score <references.tsv> <hypotheses.tsv> [--per-sample]\n\
             inkrec score-math <reference_dir> <hypothesis_dir> [--per-file]"
            .into()),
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

fn check_texts(path: &str, training_chars: bool) -> Result<(), String> {
    let directory = std::path::Path::new(path).parent().unwrap();
    let m = inkcommons_eval::texts::check_in(&read(path)?, directory)
        .map_err(|errors| errors.join("\n"))?;
    if training_chars {
        let mut chars = std::collections::BTreeSet::new();
        for source in m.source {
            for prompt in source.train.words.iter().chain(&source.train.lines) {
                chars.extend(prompt.chars());
            }
        }
        println!("{}", chars.into_iter().collect::<String>());
    } else {
        println!("{} prompt sources, {} books", m.source.len(), m.book.len());
    }
    Ok(())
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
        if id.is_empty() {
            return Err(format!("{path}:{}: empty id", n + 1));
        }
        if rows.insert(id.to_string(), text.to_string()).is_some() {
            return Err(format!("{path}:{}: duplicate id {id}", n + 1));
        }
    }
    Ok(rows)
}

fn print_row(id: &str, variant: &str, samples: usize, missing: usize, cer: Tally, wer: Tally) {
    println!(
        "{id}\t{variant}\t{samples}\t{missing}\t{}\t{}\t{:.4}\t{}\t{}\t{:.4}",
        cer.errors,
        cer.reference,
        cer.rate(),
        wer.errors,
        wer.reference,
        wer.rate()
    );
}

fn score(references: &str, hypotheses: &str, per_sample: bool) -> Result<(), String> {
    let references = table(references)?;
    let hypotheses = table(hypotheses)?;
    println!("id\tvariant\tsamples\tmissing\tchar_errors\tchars\tcer\tword_errors\twords\twer");
    for (name, variant) in [("strict", Variant::Strict), ("lenient", Variant::Lenient)] {
        let (mut cer, mut wer) = (Tally::default(), Tally::default());
        let mut missing = 0;
        for (id, reference) in &references {
            let hypothesis = hypotheses.get(id).map(String::as_str);
            let absent = usize::from(hypothesis.is_none());
            let (chars, words) = variant.score(reference, hypothesis.unwrap_or_default());
            if per_sample {
                print_row(id, name, 1, absent, chars, words);
            }
            missing += absent;
            cer.add(chars);
            wer.add(words);
        }
        print_row("", name, references.len(), missing, cer, wer);
    }
    Ok(())
}
