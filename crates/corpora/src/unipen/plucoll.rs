//! Frozen NLUK-210 word protocol for Zenodo 7894283. The two language
//! views use different repetitions of the same bilingual prompt list.
use super::{File, Set};
use crate::{hash, output::partition, Corpus, Inputs, Result};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

// Appendix A, one word per line, LF including the last line.
const NLUK: &str = "dd3c4cf00b9ae2b690b246238faf87e34eeb34a8906f3bdfd2475f923c7c38a1";

// Fingerprint of the 214 numbered files under the original archive root.
const INPUTS: &str = "1d67df7e7ce46dfc54cb77246d6aa2bd446d31b2b3661bd2c8779f8f6120d3f2";

fn validate(set: &Set, writer: &str, list: &str) -> Result<()> {
    let mut labels = String::new();
    for (i, s) in set.segments.iter().enumerate() {
        let end = set
            .segments
            .get(i + 1)
            .map_or(set.components.len(), |next| next.position);
        if s.unit != "word" || s.position >= end || s.range != format!("{}-{}", s.position, end - 1)
        {
            return Err("PluColl word does not cover its component block".into());
        }
        let (h, _) = set.select(&s.range)?;
        if h.writer != writer || h.channels != ["X", "Y"] || h.hz != Some(100.) {
            return Err("unexpected PluColl writer or tablet settings".into());
        }
        labels.push_str(s.truth.as_deref().ok_or("missing PluColl label")?);
        labels.push('\n');
    }
    if hash(labels) != list {
        return Err("unexpected NLUK list".into());
    }
    Ok(())
}

// Only explicit ranges are accepted above, so filtering preserves ordinals.
fn select_prompts(set: &mut Set, split: &str) {
    set.segments
        .sort_by_cached_key(|s| hash(format!("1729:{}", s.truth.as_ref().unwrap())));
    let ranks = match split {
        "train" => 0..70,
        "valid" => 70..105,
        "test" => 105..210,
        _ => unreachable!(),
    };
    set.segments = set.segments.drain(ranks).collect();
}

pub fn convert(inputs: &mut Inputs, corpus: &mut Corpus, source: &mut Value) -> Result<()> {
    let mut writers = BTreeMap::new();
    let mut incomplete = 0;
    for path in inputs.paths("dat") {
        // test.dat is a repetition for each writer, not a writer-disjoint split.
        if path.ends_with("test.dat") {
            continue;
        }
        let text = inputs.read(&path)?;
        let mut ids = text
            .lines()
            .filter_map(|line| line.strip_prefix(".WRITER_ID "))
            .map(str::trim);
        let id = ids.next().ok_or("missing PluColl writer")?;
        if ids.next().is_some()
            || path
                .parent()
                .and_then(|p| p.file_name())
                .and_then(|n| n.to_str())
                != Some(&id.to_ascii_lowercase())
        {
            return Err("inconsistent PluColl writer metadata".into());
        }
        let sessions = writers.entry(id.to_owned()).or_insert_with(Vec::new);
        if text
            .lines()
            .filter(|s| s.starts_with(".SEGMENT WORD "))
            .count()
            == 210
        {
            sessions.push(path);
        } else {
            incomplete += 1;
        }
    }
    if inputs.fingerprint()? != INPUTS || writers.len() != 43 || incomplete != 2 {
        return Err("expected complete Zenodo 7894283 numbered-session inventory".into());
    }
    // Inputs::paths is sorted. For this release set1 through set6 sort numerically.
    let mut ink = BTreeSet::new();
    for (writer, paths) in writers {
        let split = partition(&corpus.writer_key(&writer));
        let languages: &[_] = if split == "test" {
            &["en", "nl"]
        } else {
            &["en"]
        };
        if paths.len() < languages.len() {
            return Err("missing complete PluColl session".into());
        }
        for (path, lang) in paths.iter().zip(languages) {
            let mut file = File {
                nluk: true,
                ..Default::default()
            };
            file.parse(path, inputs, corpus, false)?;
            let set = &mut file.set;
            validate(set, &writer, NLUK)?;
            select_prompts(set, split);
            for s in &set.segments {
                let (_, strokes) = set.select(&s.range)?;
                let mut xy = Vec::new();
                for stroke in strokes {
                    xy.extend((stroke.len() as u64).to_le_bytes());
                    for p in stroke {
                        xy.extend(p.x.to_le_bytes());
                        xy.extend(p.y.to_le_bytes());
                    }
                }
                if !ink.insert(hash(xy)) {
                    return Err("duplicate PluColl trajectory".into());
                }
            }
            for c in &mut set.components {
                c.header.language = Some(lang.to_string());
            }
            set.emit(corpus)?;
        }
    }
    source["protocol"] = json!({"id":"nluk-v1","list_sha256":NLUK,"incomplete":incomplete,
      "prompt_split":"SHA-256(1729:word), first 70 train, next 35 valid, last 105 test",
      "views":"first complete numbered session en, second nl (test only), shared bilingual vocabulary"});
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::unipen::Header;

    #[test]
    fn word_blocks_are_checked_before_filtering() {
        let header = Header {
            writer: "synthetic".into(),
            hz: Some(100.),
            channels: vec!["X".into(), "Y".into()],
            ..Default::default()
        };
        let mut set = Set::default();
        set.segment(r#"WORD 0-2 BAD "ox""#).unwrap();
        set.pen(&header, true, "1 1").unwrap();
        set.pen(&header, false, "2 2").unwrap();
        set.pen(&header, true, "3 3").unwrap();
        set.segment(r#"WORD 3-3 ? "toy""#).unwrap();
        set.pen(&header, true, "1 2").unwrap();
        let list = hash("ox\ntoy\n");
        validate(&set, "synthetic", &list).unwrap();
        assert_eq!(set.select("0-2").unwrap().1[1][0].ms, 20.);
        assert!(validate(&set, "other", &list).is_err());
        assert!(validate(&set, "synthetic", &hash("toy\nox\n")).is_err());
        set.segments[0].range = "0-3".into();
        assert!(validate(&set, "synthetic", &list).is_err());
    }

    #[test]
    fn prompt_partitions_are_disjoint_and_stable_across_repetitions() {
        let prompts = |split: &str, reversed: bool| {
            let mut set = Set::default();
            for i in 0..210 {
                set.segment(&format!(r#"WORD 0-0 OK "fake{i}""#)).unwrap();
            }
            if reversed {
                set.segments.reverse();
            }
            select_prompts(&mut set, split);
            set.segments
                .into_iter()
                .map(|s| s.truth.unwrap())
                .collect::<Vec<_>>()
        };
        let mut all = BTreeSet::new();
        for (split, count) in [("train", 70), ("valid", 35), ("test", 105)] {
            let labels = prompts(split, false);
            assert_eq!(labels.len(), count);
            assert_eq!(labels, prompts(split, true));
            all.extend(labels);
        }
        assert_eq!(all.len(), 210);
    }
}
