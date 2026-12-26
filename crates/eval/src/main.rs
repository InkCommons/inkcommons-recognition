//! `inkrec`: command line tools for InkCommons Recognition.
//!
//! ```text
//! inkrec check-datasets data/datasets.toml
//! inkrec check-models data/models.toml
//! inkrec formula-extract tex|mathml|jsonl-tex|jsonl-wikitext|jsonl-latex|se-posts input out.txt
//! inkrec formula-corpus out.txt [--repeats] candidates.txt... --held-out list.toml...
//! inkrec latex-prior out.tsv ORDER MIN_COUNT corpus.txt...   (version 2 Kneser-Ney prior)
//! inkrec check-texts data/texts.toml [--training-chars]
//! inkrec build-lm data/texts.toml out [--exclude-nluk FILE | --exclude-nluk-tokens FILE [--merge NAME]]
//! inkrec image-features corpus out
//! inkrec math-symbols corpus out
//! inkrec math-pairs corpus out
//! inkrec math-recognize pairs_dir[,pairs_dir...] context_dir[,context_dir...] corpus split out [--candidates N] [--list V] [--prior FILE WEIGHT] [--fuse-nbest] [--structure P] [--syntax P] [--score]
//! inkrec math-read pairs_dir context_dir formula.inkml [--candidates N] [--prior FILE WEIGHT] [--model ID VERSION] [--systems]
//! inkrec math-prompts data/prompts/math-v1.toml out.js
//! inkrec text-prompts data/prompts/text-v2 out.js
//! inkrec multiline-prompts data/prompts/multiline-v1.toml out.js
//! inkrec line-prompts data/prompts/line-heldout-v1.toml out.js
//! inkrec path-prompts data/prompts/path-v1.toml out.js
//! inkrec math-regions pairs_dir context_dir corpus split [--truth-lines] [--out summary.json] [--misses misses.tsv]
//! inkrec page-score corpus dev|train|valid|test [--out FILE.json] [--layouts FILE.jsonl] [--allow-test --milestone ID --readings FILE]
//! inkrec batch model.safetensors corpus valid out [--mark-order off|strokes|split] [--compare-bowls] [--school-order | --letter-order] [--output-type TYPE] [--numeric-log-prob LOGP] [--symbol-lm prose:DIR|FILE ORDER WEIGHT WORD_BONUS CHAR_BONUS class|plain] [--tta default|5|3|stretch:F,shear:F,... [--tta-pool N]] [--open-lexicon DIR PENALTY] [--beam WIDTH [--lm DIR ORDER WEIGHT WORD_BONUS [CHAR_BONUS] | --lexicon DIR COST]]
//! inkrec score references.tsv hypotheses.tsv [--per-sample]
//! inkrec score-marks references.tsv hypotheses.tsv
//! inkrec score-lines refs.tsv hypotheses.tsv [--per-sample]
//! inkrec multiline-recognize corpus out [--split valid|test] [--allow-test] [--model model.safetensors] [--beam WIDTH] [--lm LANG FILE WEIGHT WORD_BONUS CHAR_BONUS]... [--score]
//! inkrec score-classes references.tsv hypotheses.tsv
//! inkrec score-first references.tsv hypotheses.tsv
//! inkrec mark-audit corpus split [--school-order | --letter-order]
//! inkrec truth-order corpus split school|letter out.tsv
//! inkrec recognize model.safetensors line.inkml LANGUAGE [--lm FILE WEIGHT WORD_BONUS CHAR_BONUS] [--mark-order off|strokes|split] [--order LIST]
//!     [--output-type TYPE] [--beam WIDTH] [--symbol-lm FILE ORDER WEIGHT WORD_BONUS CHAR_BONUS class|plain]
//! inkrec score-math reference_dir hypothesis_dir [--per-file]
//! inkrec math-case latex.tsv...   (letter case confusions and \times kept, of maths readings, aggregates only)
//! inkrec fuse online.safetensors offline.safetensors corpus split|refs.tsv out --n N --lm DIR [--letter-order] [--language LANG] [--limit K] [--png K]
//! inkrec fuse-score out [--lambda L] [--lm-weight W] [--word-bonus B] [--char-bonus C] [--hyps DIR]
//! inkrec fuse-grid DIR:GROUP=WEIGHT... --lambdas L,... --lm-weights W,...
//! inkrec render-calibrate corpus split
//! inkrec render-features recipe.toml root out
//! ```
//!
//! Score files are UTF-8, one sample per line: `id<TAB>text`.
//! Missing hypotheses count as empty text.
//! Maths graphs are `.lg` files paired by file stem. A missing hypothesis is
//! scored as an empty graph.

mod audit;
mod batch;
mod formula_cli;
mod fuse;
mod images;
mod lm;
mod math_cli;
mod math_read;
mod math_recognize;
mod math_regions;
mod math_train;
mod multiline_recognize;
mod page_score;
mod pairs;
mod recognize;
mod render_features;
mod symbols;
mod truth_order;

use inkcommons_eval::manifest;
use inkcommons_eval::metrics::{Tally, Variant};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::process::ExitCode;

type CliResult<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn sha256(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["check-datasets", path] => check_datasets(path),
        ["check-models", path] => check_models(path),
        ["latex-prior", out, order, min_count, ref inputs @ ..] if !inputs.is_empty() => {
            latex_prior(out, order, min_count, inputs)
        }
        ["formula-extract", kind, input, out] => formula_cli::extract(kind, input, out),
        ["formula-corpus", out, ref rest @ ..] => {
            let repeats = rest.first() == Some(&"--repeats");
            let rest = if repeats { &rest[1..] } else { rest };
            let split = rest.iter().position(|a| *a == "--held-out").unwrap_or(rest.len());
            let held = rest.get(split + 1..).unwrap_or(&[]);
            formula_cli::corpus(out, &rest[..split], held, repeats)
        }
        // Held-out prompt texts (NFC, whitespace collapsed), one per line, for
        // training scripts that must leave them out (docs/data/line-heldout-capture.md).
        ["held-out-texts"] => {
            for text in inkcommons_eval::heldout::texts().keys() {
                println!("{text}");
            }
            Ok(())
        }
        // Fail if a synthetic maths corpus holds a formula of a real prompt
        // list, or a language-model directory was built without the
        // held-out filter.
        ["held-out-check", ref rest @ ..] if !rest.is_empty() => {
            inkcommons_eval::heldout::check(rest)
                .map(|n| println!("held-out check: {n} lines, none held out"))
        }
        ["check-texts", path] => check_texts(path, false),
        ["check-texts", path, "--training-chars"] => check_texts(path, true),
        ["build-lm", register, out] => {
            lm::run(register.as_ref(), out.as_ref(), None, None).map_err(|e| format!("build-lm: {e}"))
        }
        ["build-lm", register, out, "--exclude-nluk", path] => {
            lm::run(register.as_ref(), out.as_ref(), Some(lm::Filter::Isolated(path.as_ref())), None)
                .map_err(|e| format!("build-lm: {e}"))
        }
        ["build-lm", register, out, "--exclude-nluk-tokens", path, "--merge", name] => {
            lm::run(register.as_ref(), out.as_ref(), Some(lm::Filter::Tokens(path.as_ref())), Some(name))
                .map_err(|e| format!("build-lm: {e}"))
        }
        ["build-lm", register, out, "--exclude-nluk-tokens", path] => {
            lm::run(register.as_ref(), out.as_ref(), Some(lm::Filter::Tokens(path.as_ref())), None)
                .map_err(|e| format!("build-lm: {e}"))
        }
        ["image-features", root, out] => images::prepare(root.as_ref(),out.as_ref()).map_err(|e| e.to_string()),
        ["math-recognize", pairs, context, root, split, out, ref flags @ ..] => {
            let mut candidates = Ok(1);
            let mut score = false;
            let mut list = None;
            let mut prior = None;
            let mut fuse = false;
            let mut structure = None;
            let mut syntax = None;
            let mut rest = flags;
            while let Some((&flag, tail)) = rest.split_first() {
                match (flag, tail) {
                    ("--score", _) => {
                        score = true;
                        rest = tail;
                    }
                    ("--candidates", [n, tail @ ..]) => {
                        candidates = n.parse().map_err(|_| "invalid candidate count".to_string());
                        rest = tail;
                    }
                    ("--list", [v, tail @ ..]) if v.parse::<u32>().is_ok() => {
                        list = v.parse().ok();
                        rest = tail;
                    }
                    ("--prior", [file, w, tail @ ..]) if w.parse::<f32>().is_ok_and(|w| w >= 0.0) => {
                        prior = Some((*file, w.parse::<f32>().unwrap()));
                        rest = tail;
                    }
                    ("--fuse-nbest", _) => {
                        fuse = true;
                        rest = tail;
                    }
                    ("--structure", [p, tail @ ..]) if p.parse::<f32>().is_ok_and(|p| (0.0..=1.0).contains(&p)) => {
                        structure = p.parse().ok();
                        rest = tail;
                    }
                    ("--syntax", [p, tail @ ..]) if p.parse::<f32>().is_ok_and(|p| (0.0..=1.0).contains(&p)) => {
                        syntax = p.parse().ok();
                        rest = tail;
                    }
                    _ => {
                        candidates = Err(
                            "expected --candidates N, --list V, --prior FILE WEIGHT, --fuse-nbest, --structure P, --syntax P or --score"
                                .to_string(),
                        );
                        break;
                    }
                }
            }
            candidates.and_then(|n| {
                math_recognize::run(
                    pairs.as_ref(),
                    context.as_ref(),
                    root.as_ref(),
                    split,
                    out.as_ref(),
                    n,
                    score,
                    list,
                    prior.map(|(f, w)| (std::path::Path::new(f), w)),
                    fuse,
                    structure,
                    syntax,
                )
                .map_err(|e| format!("math-recognize: {e}"))
            })
        }
        ["math-prior", root, split, out] => math_prior(root, split, out, 0),
        ["math-prior", root, split, out, "--exclude-held-out"] => math_prior(root, split, out, 4),
        ["math-prior", root, split, out, "--exclude-held-out-and-diagnostic"] => {
            math_prior(root, split, out, 5)
        }
        ["math-align", pairs, context, root, split, out] => math_train::align(
            pairs.as_ref(),
            context.as_ref(),
            root.as_ref(),
            split,
            out.as_ref(),
        )
        .map_err(|e| format!("math-align: {e}")),
        ["math-augment", root, out, copies, seed] => match (copies.parse(), seed.parse()) {
            (Ok(copies), Ok(seed)) => {
                math_train::augment(root.as_ref(), out.as_ref(), copies, seed)
                    .map_err(|e| format!("math-augment: {e}"))
            }
            _ => Err("math-augment: expected numbers of copies and a seed".into()),
        },
        ["math-prompts", list, out] => math_prompts(list, out),
        ["text-prompts", dir, out] => text_prompts(dir, out),
        ["multiline-prompts", list, out] => multiline_prompts(list, out),
        ["line-prompts", list, out] => line_prompts(list, out),
        ["path-prompts", list, out] => path_prompts(list, out),
        ["math-regions", pairs, context, root, split, ref flags @ ..] => {
            let mut truth_lines = false;
            let mut out = None;
            let mut misses = None;
            let mut rest = flags.iter();
            let mut bad = false;
            while let Some(flag) = rest.next() {
                match *flag {
                    "--truth-lines" => truth_lines = true,
                    "--out" => out = rest.next(),
                    "--misses" => misses = rest.next(),
                    _ => bad = true,
                }
            }
            if bad {
                Err("expected --truth-lines, --out FILE or --misses FILE".to_string())
            } else {
                math_regions::run(
                    pairs.as_ref(),
                    context.as_ref(),
                    root.as_ref(),
                    split,
                    truth_lines,
                    out.map(|p| p.as_ref()),
                    misses.map(|p| p.as_ref()),
                )
                .map_err(|e| format!("math-regions: {e}"))
            }
        }
        ["page-score", corpus, split, ref flags @ ..] => {
            page_score::run(corpus.as_ref(), split, flags).map_err(|e| format!("page-score: {e}"))
        }
        ["math-pairs", root, out] => {
            pairs::prepare(root.as_ref(), out.as_ref()).map_err(|e| format!("math-pairs: {e}"))
        }
        ["math-symbols", root, out] => {
            symbols::prepare(root.as_ref(), out.as_ref()).map_err(|e| format!("math-symbols: {e}"))
        }
        ["batch", model, corpus, split, out, ref flags @ ..] => {
            batch::run(model.as_ref(), corpus.as_ref(), split, out.as_ref(), flags)
                .map_err(|e| format!("batch: {e}"))
        }
        ["fuse", online, offline, corpus, split, out, ref flags @ ..] => {
            fuse::run(online.as_ref(), offline.as_ref(), corpus.as_ref(), split, out.as_ref(), flags)
                .map_err(|e| format!("fuse: {e}"))
        }
        ["fuse-score", dir, ref flags @ ..] => {
            fuse::score(dir.as_ref(), flags).map_err(|e| format!("fuse-score: {e}"))
        }
        ["fuse-grid", ref flags @ ..] => fuse::grid(flags).map_err(|e| format!("fuse-grid: {e}")),
        ["render-calibrate", corpus, split] => {
            fuse::calibrate(corpus.as_ref(), split).map_err(|e| format!("render-calibrate: {e}"))
        }
        ["render-features", recipe, root, out] => {
            render_features::run(recipe.as_ref(), root.as_ref(), out.as_ref())
                .map_err(|e| format!("render-features: {e}"))
        }
        ["score", references, hypotheses] => score(references, hypotheses, false),
        ["score", references, hypotheses, "--per-sample"] => score(references, hypotheses, true),
        ["score-lines", references, hypotheses] => score_lines(references, hypotheses, false),
        ["score-lines", references, hypotheses, "--per-sample"] => score_lines(references, hypotheses, true),
        ["multiline-recognize", corpus, out, ref flags @ ..] => {
            multiline_recognize::run(corpus.as_ref(), out.as_ref(), flags)
                .map_err(|e| format!("multiline-recognize: {e}"))
        }
        ["score-marks", references, hypotheses] => score_marks(references, hypotheses),
        ["score-classes", references, hypotheses] => score_classes(references, hypotheses),
        ["score-first", references, hypotheses] => score_first(references, hypotheses),
        ["mark-audit", corpus, split, ref flags @ ..] => {
            audit::run(corpus.as_ref(), split, flags).map_err(|e| format!("mark-audit: {e}"))
        }
        ["truth-order", corpus, split, kind, out] => {
            truth_order::run(corpus.as_ref(), split, kind, out.as_ref())
                .map_err(|e| format!("truth-order: {e}"))
        }
        ["recognize", model, inkml, language, ref flags @ ..] => {
            recognize::run(model, inkml, language, flags).map_err(|e| format!("recognize: {e}"))
        }
        ["math-read", pairs, context, inkml, ref flags @ ..] => {
            math_read::run(pairs, context, inkml, flags).map_err(|e| format!("math-read: {e}"))
        }
        ["math-case", ref files @ ..] if !files.is_empty() => math_case(files),
        ["score-math", references, hypotheses] => {
            math_cli::run(references.as_ref(), hypotheses.as_ref(), false)
        }
        ["score-math", references, hypotheses, "--per-file"] => {
            math_cli::run(references.as_ref(), hypotheses.as_ref(), true)
        }
        _ => Err("usage: inkrec check-datasets <file>\n\
             inkrec check-models <file>\n\
             inkrec page-score <corpus> dev|train|valid|test [--out FILE.json] [--layouts FILE.jsonl] [--allow-test --milestone ID --readings FILE]\n\
             inkrec formula-extract <kind> <input> <out.txt>\n\
             inkrec formula-corpus <out.txt> [--repeats] <candidates.txt>... --held-out <list.toml>...\n\
             inkrec latex-prior <out.tsv> <order> <min-count> <corpus.txt>...\n\
             inkrec check-texts <file> [--training-chars]\n\
             inkrec held-out-texts\n\
             inkrec held-out-check [--math <corpus>]... [--lm <dir>]...\n\
             inkrec build-lm <texts.toml> <out> [--exclude-nluk FILE | --exclude-nluk-tokens FILE [--merge NAME]]\n\
             inkrec image-features <corpus> <out>\n\
             inkrec math-symbols <corpus> <out>\n\
             inkrec math-pairs <corpus> <out>\n\
             inkrec math-align <pairs-dir> <context-dir> <corpus> <split> <out>\n\
             inkrec math-augment <aligned-corpus> <out> <copies> <seed>\n\
             inkrec math-recognize <pairs_dir> <context_dir> <corpus> <split> <out> [--candidates N] [--list V] [--prior FILE WEIGHT]\n\
             inkrec math-read <pairs_dir> <context_dir> <formula.inkml> [--candidates N] [--prior FILE WEIGHT] [--model ID VERSION] [--systems]\n\
             inkrec math-prior <corpus[,corpus...]> <split> <out.tsv> [--exclude-held-out | --exclude-held-out-and-diagnostic]\n\
             inkrec batch <model.safetensors> <corpus> <split> <out> \
             [--mark-order off|strokes|split] [--compare-bowls] [--school-order | --letter-order] [--output-type TYPE] [--numeric-log-prob LOGP] [--symbol-lm prose:DIR|FILE ORDER WEIGHT WORD_BONUS CHAR_BONUS class|plain] [--tta default|5|3|stretch:F,shear:F,... [--tta-pool N]] [--open-lexicon DIR PENALTY] [--beam WIDTH [--lm DIR ORDER WEIGHT WORD_BONUS [CHAR_BONUS] | --lexicon DIR COST]]\n\
             (--tta: test-time augmentation, about 5x slower with default or 5 and 3x with 3 (ADR 0053); --open-lexicon: --output-type text only)\n\
             inkrec score <references.tsv> <hypotheses.tsv> [--per-sample]\n\
             inkrec score-lines <refs.tsv> <hypotheses.tsv> [--per-sample]\n\
             inkrec multiline-recognize <corpus> <out> [--split valid|test] [--allow-test] [--model model.safetensors] \
             [--beam WIDTH] [--lm LANG FILE WEIGHT WORD_BONUS CHAR_BONUS]... [--tta default|5|3|SPEC [--tta-pool N]] [--score]\n\
             inkrec score-marks <references.tsv> <hypotheses.tsv>\n\
             inkrec score-classes <references.tsv> <hypotheses.tsv>\n\
             inkrec score-first <references.tsv> <hypotheses.tsv>\n\
             inkrec mark-audit <corpus> <split> [--school-order | --letter-order]\n\
             inkrec truth-order <corpus> <split> school|letter <out.tsv>\n\
             inkrec recognize <model.safetensors> <line.inkml> <language> \
             [--lm FILE WEIGHT WORD_BONUS CHAR_BONUS] [--mark-order off|strokes|split] [--order LIST] \
             [--output-type TYPE] [--beam WIDTH] [--symbol-lm FILE ORDER WEIGHT WORD_BONUS CHAR_BONUS class|plain]\n\
             inkrec fuse <online> <offline> <corpus> <split|refs.tsv> <out> --n N --lm DIR \
             [--letter-order] [--language LANG] [--limit K] [--png K]\n\
             inkrec fuse-score <out> [--lambda L] [--lm-weight W] [--word-bonus B] [--char-bonus C] [--hyps DIR]\n\
             inkrec fuse-grid <DIR:GROUP=WEIGHT>... --lambdas L,... --lm-weights W,...\n\
             inkrec render-calibrate <corpus> <split>\n\
             inkrec render-features <recipe.toml> <root> <out>\n\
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
        println!(
            "{} prompt sources, {} books, {} formula sources",
            m.source.len(),
            m.book.len(),
            m.formulas.len()
        );
    }
    Ok(())
}

/// Check a maths prompt list and write the capture page's copy of it.
/// M8.11c: a LaTeX token prior from the canonical LaTeX lines of one split
/// of a synthetic maths corpus (index rows with a `latex` array).
/// Build the LaTeX prior from the lines of a split of one or more corpora
/// (comma-separated roots). With `held_lists` above 0, lines that are a
/// formula of maths prompt lists 1 to `held_lists` are left out: 4, the
/// held-out lists (`--exclude-held-out`, M8.11e); 5, also the diagnostic
/// list 5 (`--exclude-held-out-and-diagnostic`, the M8.12 prior P3).
fn math_prior(roots: &str, split: &str, out: &str, held_lists: u32) -> Result<(), String> {
    let exclude_held_out = held_lists > 0;
    let held: std::collections::BTreeSet<String> = if exclude_held_out {
        use inkcommons_eval::math_prompts;
        (1..=held_lists)
            .filter_map(|v| math_prompts::list_in(math_prompts::LIST_ID, v))
            .flat_map(|l| l.prompts)
            .map(|p| p.canonical)
            .collect()
    } else {
        Default::default()
    };
    let mut lines = Vec::new();
    let mut excluded = 0;
    for root in roots.split(',') {
        let path = format!("{root}/{split}/index.jsonl");
        let index = std::fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"))?;
        for row in index.lines() {
            let row: serde_json::Value =
                serde_json::from_str(row).map_err(|e| format!("{path}: {e}"))?;
            let latex = row["latex"]
                .as_array()
                .ok_or(format!("{path}: row without latex"))?;
            for l in latex.iter().filter_map(|l| l.as_str()) {
                if held.contains(l) {
                    excluded += 1;
                } else {
                    lines.push(l.to_string());
                }
            }
        }
    }
    if exclude_held_out {
        println!("{excluded} held-out lines left out");
    }
    let prior =
        inkcommons_recognizer::math_prior::LatexPrior::build(lines.iter().map(String::as_str));
    let text = prior.to_text();
    std::fs::write(out, &text).map_err(|e| format!("{out}: {e}"))?;
    println!(
        "{out}: {} lines, {} n-grams, sha256 {}",
        lines.len(),
        text.lines().count() - 1,
        sha256(text.as_bytes())
    );
    Ok(())
}

/// M8.11f: a version 2 (Kneser-Ney) LaTeX prior from canonical formula
/// files, one formula per line.
fn latex_prior(out: &str, order: &str, min_count: &str, inputs: &[&str]) -> Result<(), String> {
    let order: usize = order.parse().map_err(|_| format!("bad order {order}"))?;
    if !(2..=inkcommons_recognizer::math_prior::MAX_ORDER).contains(&order) {
        return Err(format!(
            "order must be 2 to {}",
            inkcommons_recognizer::math_prior::MAX_ORDER
        ));
    }
    let min_count: u64 = min_count
        .parse()
        .map_err(|_| format!("bad min count {min_count}"))?;
    let mut lines = Vec::new();
    for input in inputs {
        let text = std::fs::read_to_string(input).map_err(|e| format!("{input}: {e}"))?;
        lines.extend(
            text.lines()
                .filter(|l| !l.trim().is_empty())
                .map(str::to_string),
        );
    }
    let prior = inkcommons_recognizer::math_prior::LatexPrior::build_kn(
        lines.iter().map(String::as_str),
        order,
        min_count,
    );
    let text = prior.to_text();
    std::fs::write(out, &text).map_err(|e| format!("{out}: {e}"))?;
    println!(
        "{out}: {} lines, {} n-grams, {} bytes, sha256 {}",
        lines.len(),
        prior.len(),
        text.len(),
        sha256(text.as_bytes())
    );
    Ok(())
}

fn math_prompts(list: &str, out: &str) -> Result<(), String> {
    let bytes = std::fs::read(list).map_err(|e| format!("{list}: {e}"))?;
    let text = String::from_utf8(bytes.clone()).map_err(|e| format!("{list}: {e}"))?;
    let module = inkcommons_eval::math_prompts::site_module(&text, &sha256(&bytes))
        .map_err(|errors| format!("{list}:\n{}", errors.join("\n")))?;
    std::fs::write(out, module).map_err(|e| format!("{out}: {e}"))?;
    println!("{out}");
    Ok(())
}

/// Check the held-out line prompt list and write the site copy.
fn line_prompts(list: &str, out: &str) -> Result<(), String> {
    let bytes = std::fs::read(list).map_err(|e| format!("{list}: {e}"))?;
    let text = String::from_utf8(bytes.clone()).map_err(|e| format!("{list}: {e}"))?;
    let module = inkcommons_eval::line_prompts::site_module(&text, &sha256(&bytes))
        .map_err(|errors| format!("{list}:\n{}", errors.join("\n")))?;
    std::fs::write(out, module).map_err(|e| format!("{out}: {e}"))?;
    println!("{out}");
    Ok(())
}

/// Check the contributor path prompt list and write the site copy.
fn path_prompts(list: &str, out: &str) -> Result<(), String> {
    let text = std::fs::read_to_string(list).map_err(|e| format!("{list}: {e}"))?;
    let module = inkcommons_eval::path_prompts::site_module(&text)
        .map_err(|errors| format!("{list}:\n{}", errors.join("\n")))?;
    std::fs::write(out, module).map_err(|e| format!("{out}: {e}"))?;
    println!("{out}");
    Ok(())
}

/// Check the multi-line prompt list and write the site copy.
fn multiline_prompts(list: &str, out: &str) -> Result<(), String> {
    let bytes = std::fs::read(list).map_err(|e| format!("{list}: {e}"))?;
    let text = String::from_utf8(bytes.clone()).map_err(|e| format!("{list}: {e}"))?;
    let module = inkcommons_eval::multiline_prompts::site_module(&text, &sha256(&bytes))
        .map_err(|errors| format!("{list}:\n{}", errors.join("\n")))?;
    std::fs::write(out, module).map_err(|e| format!("{out}: {e}"))?;
    println!("{out}");
    Ok(())
}

/// Multi-line readings against the multi-line prompts
/// (docs/data/multiline-capture.md). References are the capture's
/// `refs.tsv`, `id<TAB>prompt<TAB>truth`, hypotheses `id<TAB>reading`, both
/// with line breaks escaped as `\n`. A missing hypothesis reads as empty.
fn score_lines(references: &str, hypotheses: &str, per_sample: bool) -> Result<(), String> {
    use inkcommons_eval::multiline_prompts::{repository, unescape};
    use inkcommons_eval::multiline_score::{score, Summary};
    let prompts = repository();
    let readings = table(hypotheses)?;
    let mut summary = Summary::default();
    let mut missing = 0;
    if per_sample {
        println!("id\tprompt\texpected\tfound\tline_cer\tcer_breaks\tcer_no_breaks");
    }
    for (id, row) in table(references)? {
        let (prompt, truth) = row
            .split_once('\t')
            .ok_or_else(|| format!("{references}: {id}: expected id<TAB>prompt<TAB>truth"))?;
        let entry = prompts
            .get(prompt)
            .ok_or_else(|| format!("{references}: {id}: unknown prompt {prompt}"))?;
        let truth = unescape(truth).map_err(|e| format!("{references}: {id}: {e}"))?;
        if truth != entry.truth() {
            return Err(format!(
                "{references}: {id}: the truth is not the text of prompt {prompt}"
            ));
        }
        let reading = match readings.get(&id) {
            Some(h) => unescape(h).map_err(|e| format!("{hypotheses}: {id}: {e}"))?,
            None => {
                missing += 1;
                String::new()
            }
        };
        let sample = score(&truth, entry.free, &reading);
        if per_sample {
            let mut lines = inkcommons_eval::metrics::Tally::default();
            sample.lines.iter().for_each(|t| lines.add(*t));
            let expected = sample
                .expected
                .map_or("free".to_string(), |n| n.to_string());
            let line_cer = if entry.free {
                "-".to_string()
            } else {
                format!("{:.4}", lines.rate())
            };
            println!(
                "{id}\t{prompt}\t{expected}\t{}\t{line_cer}\t{:.4}\t{:.4}",
                sample.found,
                sample.with_breaks.rate(),
                sample.without_breaks.rate()
            );
        }
        summary.add(&sample);
    }
    print_lines_summary(&summary, missing);
    Ok(())
}

/// The `score-lines` summary; `line_assignment` follows when any sample had
/// stroke-to-line truth.
fn print_lines_summary(s: &inkcommons_eval::multiline_score::Summary, missing: usize) {
    println!("samples\t{}", s.samples);
    println!("missing\t{missing}");
    println!(
        "line_count_exact\t{}\t{}\t{:.4}",
        s.count_exact,
        s.counted,
        s.count_exact as f64 / s.counted.max(1) as f64
    );
    println!("lines_found\t{}\t{}", s.lines_found, s.lines_expected);
    println!(
        "line_cer\t{}\t{}\t{:.4}",
        s.lines.errors,
        s.lines.reference,
        s.lines.rate()
    );
    println!(
        "cer_breaks\t{}\t{}\t{:.4}",
        s.with_breaks.errors,
        s.with_breaks.reference,
        s.with_breaks.rate()
    );
    println!(
        "cer_no_breaks\t{}\t{}\t{:.4}",
        s.without_breaks.errors,
        s.without_breaks.reference,
        s.without_breaks.rate()
    );
    print_assignment(s);
}

/// Strokes on the right line, over strokes with a truth line, when any.
fn print_assignment(s: &inkcommons_eval::multiline_score::Summary) {
    if s.assigned.1 > 0 {
        println!(
            "line_assignment\t{}\t{}\t{:.4}",
            s.assigned.0,
            s.assigned.1,
            s.assigned.0 as f64 / s.assigned.1 as f64
        );
    }
}

/// Check the text prompt pools and write the site copy of the offered prompts.
fn text_prompts(dir: &str, out: &str) -> Result<(), String> {
    use inkcommons_eval::text_prompts::{self as pools, CATEGORIES, FUTURE};
    let read = |name: &str| {
        let path = format!("{dir}/{name}");
        std::fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"))
    };
    let names: Vec<&str> = CATEGORIES
        .iter()
        .chain([&FUTURE])
        .map(|(c, _)| *c)
        .collect();
    let texts = names
        .iter()
        .map(|n| read(&format!("{n}.toml")))
        .collect::<Result<Vec<_>, _>>()?;
    let sources: Vec<(&str, &str)> = names
        .iter()
        .copied()
        .zip(texts.iter().map(String::as_str))
        .collect();
    let pool = pools::parse(&sources, &read("alphabet.txt")?)
        .map_err(|errors| format!("{dir}:\n{}", errors.join("\n")))?;
    std::fs::write(out, pools::site_module(&pool)).map_err(|e| format!("{out}: {e}"))?;
    for ((category, lang), count) in pools::counts(&pool) {
        println!("{category} {lang}: {count}");
    }
    println!("future: {}", pool.future.len());
    println!("{out}");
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

fn check_models(path: &str) -> Result<(), String> {
    match inkcommons_eval::models::check(&read(path)?) {
        Ok(r) => {
            let approved = r.model.iter().filter(|m| m.status == "approved").count();
            println!("{} models, {approved} approved", r.model.len());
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
    for (name, variant) in [
        ("strict", Variant::Strict),
        ("lenient", Variant::Lenient),
        ("separator", Variant::Separator),
    ] {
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

/// Strict CER by character class (digits, letters, spaces, symbols) and the
/// share of samples read exactly. See [inkcommons_eval::metrics::class_errors].
/// Leading characters lost or misread: samples whose hypothesis does not start
/// with the reference's first character (M2.9).
fn score_first(references: &str, hypotheses: &str) -> Result<(), String> {
    use inkcommons_eval::metrics::first_kept;
    let references = table(references)?;
    let hypotheses = table(hypotheses)?;
    let wrong = references
        .iter()
        .filter(|(id, r)| !first_kept(r, hypotheses.get(*id).map_or("", String::as_str)))
        .count();
    let n = references.len();
    println!("samples\tfirst_wrong\trate");
    println!("{n}\t{wrong}\t{:.4}", wrong as f64 / n.max(1) as f64);
    Ok(())
}

fn score_classes(references: &str, hypotheses: &str) -> Result<(), String> {
    use inkcommons_eval::metrics::{class_errors, normalize, CharClass};
    let references = table(references)?;
    let hypotheses = table(hypotheses)?;
    let mut tallies = [Tally::default(); 4];
    let mut exact = 0;
    for (id, reference) in &references {
        let hypothesis = hypotheses.get(id).map_or("", String::as_str);
        for (total, sample) in tallies.iter_mut().zip(class_errors(reference, hypothesis)) {
            total.add(sample);
        }
        exact += usize::from(normalize(reference) == normalize(hypothesis));
    }
    println!("class\terrors\tchars\tcer");
    let mut all = Tally::default();
    for (class, tally) in CharClass::ALL.iter().zip(tallies) {
        println!(
            "{}\t{}\t{}\t{:.4}",
            class.name(),
            tally.errors,
            tally.reference,
            tally.rate()
        );
        all.add(tally);
    }
    println!("all\t{}\t{}\t{:.4}", all.errors, all.reference, all.rate());
    let rate = exact as f64 / references.len().max(1) as f64;
    println!("exact\t{exact}\t{}\t{rate:.4}", references.len());
    Ok(())
}

/// Strict per-letter accuracy for accented, dotted and barred letters, capitals
/// and ligatures.
fn score_marks(references: &str, hypotheses: &str) -> Result<(), String> {
    use inkcommons_eval::marks::{accented, MarkTally, MARKED};
    let references = table(references)?;
    let hypotheses = table(hypotheses)?;
    let mut tally = MarkTally::default();
    for (id, reference) in &references {
        tally.add(reference, hypotheses.get(id).map_or("", String::as_str));
    }
    println!("letter\ttotal\tcorrect\tstripped\tapostrophe\taccuracy");
    let row = |name: &str, c: inkcommons_eval::marks::Counts| {
        let rate = if c.total == 0 {
            0.0
        } else {
            c.correct as f64 / c.total as f64
        };
        println!(
            "{name}\t{}\t{}\t{}\t{}\t{rate:.4}",
            c.total, c.correct, c.stripped, c.apostrophe
        );
    };
    for (c, counts) in &tally.letters {
        row(&c.to_string(), *counts);
    }
    row("accented", tally.accented());
    row("dotted", tally.sum(|c| matches!(c, 'i' | 'j')));
    row("all", tally.sum(|c| MARKED.contains(&c)));
    row("capitals", tally.sum(char::is_uppercase));
    row(
        "accented_capitals",
        tally.sum(|c| c.is_uppercase() && accented(c)),
    );
    row(
        "ligatures",
        tally.sum(|c| matches!(c, 'œ' | 'æ' | 'Œ' | 'Æ')),
    );
    row("cedilla", tally.sum(|c| matches!(c, 'ç' | 'Ç')));
    Ok(())
}

/// `inkrec math-case latex.tsv...`: letter case confusions of the readings
/// of `inkrec math-recognize` (aggregates only, never a formula).
fn math_case(files: &[&str]) -> Result<(), String> {
    let mut tally = inkcommons_eval::math_case::CaseTally::default();
    for file in files {
        let text = std::fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?;
        for line in text.lines().skip(1) {
            let mut cols = line.split('\t');
            let (Some(_), Some(reference), hypothesis) = (cols.next(), cols.next(), cols.next())
            else {
                return Err(format!("{file}: expected id, reference and hypothesis"));
            };
            tally.add(reference, hypothesis.unwrap_or(""));
        }
    }
    print!("{}", tally.report());
    Ok(())
}
