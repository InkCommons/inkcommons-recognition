//! Export a stroke order of a labelled corpus split, built from truth spans.
//!
//! ```text
//! inkrec truth-order corpus split school|letter out.tsv
//! ```
//!
//! `school` writes each separate mark after the last body stroke of its word
//! ([`inkcommons_eval::marks::school_order`]). `letter` writes it right after
//! its letter, with the body resuming in a new stroke
//! ([`inkcommons_eval::marks::letter_order`]). The output has one row
//! `id<TAB>language<TAB>changed<TAB>pieces` per sample, where `pieces` lists
//! `stroke:start-end` point ranges of the original ink in the new order and
//! `changed` is 1 unless the order is the original one. Training code
//! applies the pieces to its own copy of the ink. The corpus is only read.
use crate::CliResult as Result;
use inkcommons_eval::marks::{letter_order, school_order};
use inkcommons_inkml::profile;
use inkcommons_recognizer::marks::StrokeOrder;
use inkcommons_recognizer::{Ink, Span};
use serde_json::Value;
use std::fmt::Write as _;
use std::fs;
use std::path::{Component, Path};

/// A truth-span stroke order applied to labelled synthetic ink.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TruthOrder {
    School,
    Letter,
}

impl TruthOrder {
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "school" => Some(Self::School),
            "letter" => Some(Self::Letter),
            _ => None,
        }
    }

    pub fn order(self, truth: &str, spans: &[Span], ink: &Ink) -> Option<StrokeOrder> {
        match self {
            Self::School => school_order(truth, spans, ink),
            Self::Letter => letter_order(truth, spans, ink),
        }
    }
}

pub fn run(corpus: &Path, split: &str, kind: &str, out: &Path) -> Result<()> {
    let kind = TruthOrder::parse(kind).ok_or("expected school or letter")?;
    fs::write(out, orders(corpus, split, kind)?)?;
    Ok(())
}

pub fn orders(corpus: &Path, split: &str, kind: TruthOrder) -> Result<String> {
    let manifest: Value = serde_json::from_slice(&fs::read(corpus.join("manifest.json"))?)?;
    let mut table = String::from("id\tlanguage\tchanged\tpieces\n");
    let mut groups = 0;
    for lang in ["fr", "en"] {
        let group = format!("{split}/{lang}");
        if manifest["counts"].get(&group).is_none() {
            continue;
        }
        groups += 1;
        let index = fs::read_to_string(corpus.join(&group).join("index.jsonl"))?;
        for line in index.lines() {
            let row: Value = serde_json::from_str(line)?;
            let id = row["id"].as_u64().ok_or("missing id")?;
            let path = Path::new(row["path"].as_str().ok_or("missing path")?);
            if !path.starts_with(&group)
                || !path.components().all(|c| matches!(c, Component::Normal(_)))
            {
                return Err(format!("invalid index path for sample {id}").into());
            }
            let (doc, annotations) = profile::read(&fs::read_to_string(corpus.join(path))?)?;
            if annotations.language.as_deref() != Some(lang) {
                return Err(format!("profile/index mismatch for sample {id}").into());
            }
            let truth = annotations.truth.ok_or("missing truth")?;
            let order = kind
                .order(&truth, &annotations.truth_spans, &doc.ink)
                .ok_or_else(|| format!("no truth spans in sample {id}"))?;
            let pieces: Vec<String> = order
                .pieces()
                .iter()
                .map(|p| format!("{}:{}-{}", p.stroke, p.start, p.end))
                .collect();
            let changed = u8::from(!order.is_identity());
            writeln!(table, "{id}\t{lang}\t{changed}\t{}", pieces.join(","))?;
        }
    }
    if groups == 0 {
        return Err(format!("no {split} groups in the manifest").into());
    }
    Ok(table)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exports_pieces_per_sample() {
        let dir = std::env::temp_dir().join(format!("inkrec-truth-order-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("valid/fr/00000")).unwrap();
        fs::copy(
            "../../eval/fixtures/ecole-bonjour.inkml",
            dir.join("valid/fr/00000/00000003.inkml"),
        )
        .unwrap();
        fs::write(
            dir.join("valid/fr/index.jsonl"),
            "{\"id\":3,\"path\":\"valid/fr/00000/00000003.inkml\"}\n",
        )
        .unwrap();
        fs::write(dir.join("manifest.json"), r#"{"counts":{"valid/fr":1}}"#).unwrap();
        // The j dot (stroke 3) already follows the last body of « bonjour ».
        assert_eq!(
            orders(&dir, "valid", TruthOrder::School).unwrap(),
            "id\tlanguage\tchanged\tpieces\n3\tfr\t0\t0:0-217,1:0-383,2:0-297,3:0-6\n"
        );
        // After the letter: « bonj » ends stroke 1, so the dot follows it.
        assert_eq!(
            orders(&dir, "valid", TruthOrder::Letter).unwrap(),
            "id\tlanguage\tchanged\tpieces\n3\tfr\t1\t0:0-217,1:0-383,3:0-6,2:0-297\n"
        );
        assert!(orders(&dir, "test", TruthOrder::Letter).is_err());
        fs::remove_dir_all(&dir).unwrap();
    }
}
