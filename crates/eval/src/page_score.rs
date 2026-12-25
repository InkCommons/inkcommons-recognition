//! `inkrec page-score`: run page analysis on a split of the synthetic page
//! corpus written by `inksynth pages`, or of the synthetic document corpus
//! written by `inksynth documents` (through its page projection), and score
//! it against the saved truth by language, ruling, template and hand.
//!
//! The development split (`dev`, or `train` and `valid` of documents) can be
//! read at will. The test split is fixed and
//! read once per milestone: it needs `--allow-test`, a `--milestone` and a
//! `--readings` file. A milestone already recorded there for the same test
//! split is refused; a new reading is appended after scoring.
use crate::{sha256, CliResult as Result};
use inkcommons_eval::document_corpus::DocumentTruth;
use inkcommons_eval::page_corpus::{
    keys, markdown, Breakdown, Class, PageTruth, Proposal, Tally, CLASSES,
};
use inkcommons_recognizer::page::{analyze_page, PageOptions, Ruling};
use serde_json::{json, Value};
use std::fs;
use std::path::Path;

const USAGE: &str = "inkrec page-score <corpus> dev|train|valid|test [--out FILE.json] [--layouts FILE.jsonl] [--allow-test --milestone ID --readings FILE]";

/// Civil date (UTC) of a count of days since 1970-01-01.
fn civil(days: i64) -> String {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

fn today() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    civil((secs / 86_400) as i64)
}

fn commit() -> String {
    std::process::Command::new("git")
        .args(["rev-parse", "--short=12", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map_or("unknown".into(), |o| {
            String::from_utf8_lossy(&o.stdout).trim().to_owned()
        })
}

const HEADER: &str = "date\tmilestone\tcorpus\ttest_index_sha256\tcommit";

/// Refuse a second reading of one test split in one milestone.
fn check_reading(readings: &Path, milestone: &str, index: &str) -> Result<()> {
    let Ok(text) = fs::read_to_string(readings) else {
        return Ok(());
    };
    for line in text.lines().filter(|l| !l.starts_with('#') && *l != HEADER) {
        let cols: Vec<&str> = line.split('\t').collect();
        if cols.get(1) == Some(&milestone) && cols.get(3) == Some(&index) {
            return Err(format!(
                "the test split was already read for {milestone} ({line}); it is read once per milestone"
            )
            .into());
        }
    }
    Ok(())
}

fn record_reading(readings: &Path, milestone: &str, corpus: &str, index: &str) -> Result<()> {
    let mut text = fs::read_to_string(readings).unwrap_or_else(|_| format!("{HEADER}\n"));
    if !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(&format!(
        "{}\t{milestone}\t{corpus}\t{index}\t{}\n",
        today(),
        commit()
    ));
    fs::write(readings, text)?;
    Ok(())
}

fn scores(t: &Tally) -> Value {
    let classes: serde_json::Map<String, Value> = CLASSES
        .iter()
        .map(|&c| (c.name().to_owned(), json!(t.class(c))))
        .collect();
    json!({
        "counts": t, "classes": classes, "macro_f1": t.macro_f1(), "abstentions": t.abstentions(),
        "lines": {"exact_f1": t.lines.exact_f1(), "iou_f1": t.lines.iou_f1(), "pair_f1": t.lines.pair_f1(), "splits": t.lines.splits(), "merges": t.lines.merges()},
        "words": {"exact_f1": t.words.exact_f1(), "iou_f1": t.words.iou_f1(), "pair_f1": t.words.pair_f1(), "splits": t.words.splits(), "merges": t.words.merges()},
        "drawings": {"exact_f1": t.drawings.exact_f1(), "iou_f1": t.drawings.iou_f1()},
        "math": {"exact_f1": t.math.exact_f1(), "iou_f1": t.math.iou_f1()},
    })
}

pub fn run(corpus: &Path, split: &str, flags: &[&str]) -> Result<()> {
    let (mut out, mut allow_test, mut milestone, mut readings) = (None, false, None, None);
    let mut layouts = None;
    let mut proposed = String::new();
    let mut rest = flags.iter();
    while let Some(&flag) = rest.next() {
        match flag {
            "--out" => out = Some(*rest.next().ok_or(USAGE)?),
            "--layouts" => layouts = Some(*rest.next().ok_or(USAGE)?),
            "--allow-test" => allow_test = true,
            "--milestone" => milestone = Some(*rest.next().ok_or(USAGE)?),
            "--readings" => readings = Some(Path::new(*rest.next().ok_or(USAGE)?)),
            _ => return Err(USAGE.into()),
        }
    }
    let manifest: Value = serde_json::from_str(&fs::read_to_string(corpus.join("manifest.json"))?)?;
    let documents = manifest["kind"] == "documents";
    if !(manifest["kind"] == "pages" || documents) || manifest["synthetic"] != true {
        return Err(
            "not a synthetic corpus written by inksynth pages or inksynth documents".into(),
        );
    }
    let open = if documents {
        &["train", "valid"][..]
    } else {
        &["dev"][..]
    };
    let index_text = fs::read_to_string(corpus.join(split).join("index.jsonl"))?;
    let index_sha = sha256(index_text.as_bytes());
    if manifest["splits"][split]["index_sha256"] != index_sha.as_str() {
        return Err(format!("{split}/index.jsonl differs from the manifest").into());
    }
    let reading = match split {
        s if open.contains(&s) => None,
        "test" => {
            let (true, Some(m), Some(r)) = (allow_test, milestone, readings) else {
                return Err("the test split is read once per milestone: add --allow-test --milestone ID --readings FILE".into());
            };
            check_reading(r, m, &index_sha)?;
            Some((m, r))
        }
        _ => return Err(USAGE.into()),
    };
    let mut breakdown = Breakdown::new();
    for row in index_text.lines() {
        let row: Value = serde_json::from_str(row)?;
        let path = |key: &str| -> Result<String> {
            let rel = row[key].as_str().ok_or("index row without path")?;
            Ok(fs::read_to_string(corpus.join(rel))?)
        };
        let truth_text = path("truth")?;
        let inkml = path("inkml")?;
        if sha256(truth_text.as_bytes()) != row["truth_sha256"].as_str().unwrap_or_default()
            || sha256(inkml.as_bytes()) != row["inkml_sha256"].as_str().unwrap_or_default()
        {
            return Err(format!("{}: file differs from the index", row["id"]).into());
        }
        let truth: PageTruth = if documents {
            let doc: DocumentTruth = serde_json::from_str(&truth_text)?;
            doc.validate()?;
            doc.page()
        } else {
            serde_json::from_str(&truth_text)?
        };
        truth.validate()?;
        let ink = inkcommons_inkml::read(&inkml)?.ink;
        let options = PageOptions {
            ruling: truth.hint.map(|h| Ruling {
                origin: h.origin,
                slope: h.slope,
                spacing: h.spacing,
            }),
            attach_marks: true,
        };
        let layout = analyze_page(&ink, options).map_err(|e| format!("{}: {e:?}", truth.id))?;
        if layouts.is_some() {
            proposed.push_str(&json!({"id": truth.id, "layout": layout}).to_string());
            proposed.push('\n');
        }
        let guess = Proposal {
            lines: layout.lines.iter().map(|l| l.strokes.clone()).collect(),
            words: layout.lines.iter().flat_map(|l| l.words.clone()).collect(),
            drawings: layout.drawings,
            math: layout.math,
            unresolved: layout.unresolved,
            overflow: layout.overflow,
        };
        let empty: Vec<bool> = ink.strokes.iter().map(|s| s.points.is_empty()).collect();
        let mut page = Tally::default();
        page.add(&truth, &guess, &empty)?;
        for key in keys(&truth) {
            breakdown.entry(key).or_default().merge(&page);
        }
    }
    println!(
        "Synthetic {}, {split} split of {}. No real ink.\n",
        if documents { "documents" } else { "pages" },
        corpus.display()
    );
    println!(
        "{}",
        markdown(&breakdown, |k| k == "all"
            || (k.starts_with("language=") && !k.contains(' '))
            || k.starts_with("ruling="))
    );
    if let Some(out) = out {
        let groups: serde_json::Map<String, Value> = breakdown
            .iter()
            .map(|(k, t)| (k.clone(), scores(t)))
            .collect();
        let report = json!({
            "synthetic": true, "corpus": corpus.display().to_string(), "split": split,
            "index_sha256": index_sha, "generator_version": manifest["generator_version"],
            "engine_commit": manifest["engine_commit"], "commit": commit(),
            "class_order": CLASSES.map(Class::name), "groups": groups,
        });
        fs::write(out, serde_json::to_string_pretty(&report)? + "\n")?;
    }
    if let Some(path) = layouts {
        fs::write(path, proposed)?;
    }
    if let Some((m, r)) = reading {
        record_reading(r, m, &corpus.display().to_string(), &index_sha)?;
        println!("Recorded the {m} test reading in {}.", r.display());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_and_reading_counter() {
        assert_eq!(civil(0), "1970-01-01");
        assert_eq!(civil(20_812), "2026-12-25");
        let dir = std::env::temp_dir().join(format!("page-score-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("readings.tsv");
        let _ = fs::remove_file(&file);
        check_reading(&file, "M5.2", "abc").unwrap();
        record_reading(&file, "M5.2", "corpus", "abc").unwrap();
        assert!(check_reading(&file, "M5.2", "abc").is_err());
        check_reading(&file, "M5.3", "abc").unwrap();
        check_reading(&file, "M5.2", "other").unwrap();
        assert!(fs::read_to_string(&file).unwrap().starts_with(HEADER));
        fs::remove_dir_all(dir).unwrap();
    }
}
