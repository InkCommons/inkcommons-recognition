//! Frozen NLUK-210 word protocol for Zenodo 7894283. The two language
//! views use different repetitions of the same bilingual prompt list. The
//! M2.11 sessions view adds the other complete sessions of the train and
//! valid writers as a separate corpus, and the M2.12 views the validation
//! writers' training spellings and the test writers' later sessions.
use super::{File, Set};
use crate::{hash, output::partition, Corpus, Inputs, Point, Result};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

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
        // M2.13 test-cross: the training and validation spellings together.
        "known" => 0..105,
        _ => unreachable!(),
    };
    set.segments = set.segments.drain(ranks).collect();
}

type Sessions = BTreeMap<String, Vec<PathBuf>>;

/// Complete numbered sessions per writer (sorted paths: for this release
/// set1 through set6 sort numerically) and the count of incomplete ones,
/// after checking the frozen inventory of the release.
fn complete_sessions(inputs: &mut Inputs) -> Result<(Sessions, usize)> {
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
    Ok((writers, incomplete))
}

/// Hash of a word's contact trajectory, for the duplicate check.
fn trajectory(strokes: &[&[Point]]) -> String {
    let mut xy = Vec::new();
    for stroke in strokes {
        xy.extend((stroke.len() as u64).to_le_bytes());
        for p in *stroke {
            xy.extend(p.x.to_le_bytes());
            xy.extend(p.y.to_le_bytes());
        }
    }
    hash(xy)
}

pub fn convert(inputs: &mut Inputs, corpus: &mut Corpus, source: &mut Value) -> Result<()> {
    let (writers, incomplete) = complete_sessions(inputs)?;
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
                if !ink.insert(trajectory(&strokes)) {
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

/// Drop the words whose trajectory is already in `ink` (and record the
/// others). In session 1 a repeat is an error, as in [`convert`]. Returns
/// the number of words dropped.
fn drop_repeated(set: &mut Set, ink: &mut BTreeSet<String>, first: bool) -> Result<usize> {
    let mut kept = Vec::new();
    let mut dropped = 0;
    for s in std::mem::take(&mut set.segments) {
        let (_, strokes) = set.select(&s.range)?;
        if ink.insert(trajectory(&strokes)) {
            kept.push(s);
        } else if first {
            return Err("duplicate PluColl trajectory".into());
        } else {
            dropped += 1;
        }
    }
    set.segments = kept;
    Ok(dropped)
}

/// M2.11 sessions view of NLUK v1: sessions 2 to 5 (numbered order, complete
/// lists only) of the training and validation writers, with the prompts of
/// their own NLUK v1 split. Training writers go to `train`, validation
/// writers to `valid`. Test writers are skipped without being parsed, so
/// the view has no `test` split and never reads test ink. The NLUK v1
/// corpus itself is written by [`convert`] and is unchanged.
pub fn convert_sessions(
    inputs: &mut Inputs,
    corpus: &mut Corpus,
    source: &mut Value,
) -> Result<()> {
    let (writers, incomplete) = complete_sessions(inputs)?;
    let mut ink = BTreeSet::new();
    let mut counts = BTreeMap::new();
    let (mut sessions, mut skipped, mut repeated) =
        (BTreeMap::new(), BTreeMap::new(), BTreeMap::new());
    for (writer, paths) in writers {
        let split = partition(&corpus.writer_key(&writer));
        if split == "test" {
            continue;
        }
        // Session 1 is NLUK v1: it must pass as in `convert`, and it is hashed,
        // not emitted, so no word of this view repeats a v1 trajectory. A later
        // session whose word blocks do not match the list is skipped whole; a
        // later word whose trajectory was already seen (the release repeats
        // some recordings) is dropped, the first occurrence winning.
        for (session, path) in paths.iter().enumerate() {
            let mut file = File {
                nluk: true,
                ..Default::default()
            };
            file.parse(path, inputs, corpus, false)?;
            let set = &mut file.set;
            if let Err(e) = validate(set, &writer, NLUK) {
                if session == 0 {
                    return Err(e);
                }
                *skipped.entry(split).or_insert(0usize) += 1;
                continue;
            }
            select_prompts(set, split);
            *repeated.entry(split).or_insert(0usize) += drop_repeated(set, &mut ink, session == 0)?;
            if session == 0 || set.segments.is_empty() {
                continue;
            }
            for c in &mut set.components {
                c.header.language = Some("en".into());
            }
            set.emit(corpus)?;
            *sessions.entry(split).or_insert(0usize) += 1;
            *counts.entry(split).or_insert(0usize) += set.segments.len();
        }
    }
    source["protocol"] = json!({"id":"nluk-v1-sessions","list_sha256":NLUK,"incomplete":incomplete,
      "prompt_split":"as nluk-v1: SHA-256(1729:word), first 70 train, next 35 valid",
      "views":"sessions 2-5 (complete, numbered order) of the train and valid writers, en; test writers not read",
      "sessions":sessions,"words":counts,"skipped_sessions":skipped,"repeated_words_dropped":repeated});
    Ok(())
}

/// Keep the segments of `set` written with the prompts of `spellings` whose
/// trajectory was never seen. Every word of the session (all 210 prompts)
/// is hashed into `ink` first, so a later word repeating any earlier
/// recording, of any prompt, is dropped. Returns the number dropped among
/// the kept prompts.
fn fresh_prompts(set: &mut Set, ink: &mut BTreeSet<String>, spellings: &str) -> Result<usize> {
    let mut fresh = BTreeSet::new();
    for s in &set.segments {
        let (_, strokes) = set.select(&s.range)?;
        if ink.insert(trajectory(&strokes)) {
            fresh.insert(s.position);
        }
    }
    select_prompts(set, spellings);
    let before = set.segments.len();
    set.segments.retain(|s| fresh.contains(&s.position));
    Ok(before - set.segments.len())
}

/// Sessions of a writer split emitted by [`convert_m212`], and the prompts
/// they keep: the validation writers' training spellings in every session
/// (never emitted by NLUK v1 or the sessions view), the test writers' own
/// spellings from session 3 on (sessions 1 and 2 are the v1 `en` and `nl`
/// test views, already read).
fn m212_view(split: &str, session: usize) -> Option<&'static str> {
    match split {
        "valid" => Some("train"),
        "test" if session >= 2 => Some("test"),
        _ => None,
    }
}

/// M2.12 views of NLUK v1 (eval/thresholds/m2.12-styles.toml, amendment 1):
/// `valid/en`, the 7 validation writers writing the 70 training spellings
/// in sessions 1 to 5, a selection view never read; `test/en`, the 3 test
/// writers' own 105 spellings in sessions 3 to 5, a test view never read.
/// Training writers are skipped without being parsed. Words repeating an
/// earlier recording are dropped (see [`fresh_prompts`]); a later session
/// whose word blocks do not match the list is skipped whole.
pub fn convert_m212(inputs: &mut Inputs, corpus: &mut Corpus, source: &mut Value) -> Result<()> {
    let mut protocol = convert_views(inputs, corpus, m212_view)?;
    // The M2.12 manifest predates the strata: keep it byte for byte.
    protocol.as_object_mut().unwrap().remove("strata");
    source["protocol"] = json!({"id":"nluk-v1-m212","list_sha256":NLUK,
      "prompt_split":"as nluk-v1: SHA-256(1729:word), first 70 train, next 35 valid, last 105 test",
      "views":"valid: validation writers, training spellings, sessions 1-5; test: test writers, test spellings, sessions 3-5; en; training writers not read"});
    merge(source, protocol);
    Ok(())
}

/// Sessions of a writer split emitted by [`convert_m213`], and the prompts
/// they keep: the validation writers' 105 test spellings in every session
/// (valid-new, never emitted by an earlier view), the test writers' 70
/// training and 35 validation spellings in every session (test-cross,
/// never emitted: NLUK v1 and the M2.12 test view only kept the test
/// writers' test spellings).
fn m213_view(split: &str, _session: usize) -> Option<&'static str> {
    match split {
        "valid" => Some("test"),
        "test" => Some("known"),
        _ => None,
    }
}

/// M2.13 views of NLUK v1 (eval/thresholds/m2.13-lines.toml): `valid/en`
/// (valid-new), the 7 validation writers writing the 105 test spellings in
/// sessions 1 to 5, the selection view; `test/en` (test-cross), the 3 test
/// writers writing the 70 training and 35 validation spellings in sessions
/// 1 to 5, the decision view. The two views share no spelling. The
/// manifest lists the training and validation spellings
/// (`protocol.strata`), so the test can be reported in two strata.
/// Everything else is as in [`convert_m212`].
pub fn convert_m213(inputs: &mut Inputs, corpus: &mut Corpus, source: &mut Value) -> Result<()> {
    let protocol = convert_views(inputs, corpus, m213_view)?;
    source["protocol"] = json!({"id":"nluk-v1-m213","list_sha256":NLUK,
      "prompt_split":"as nluk-v1: SHA-256(1729:word), first 70 train, next 35 valid, last 105 test",
      "views":"valid: validation writers, test spellings, sessions 1-5; test: test writers, training and validation spellings, sessions 1-5; en; training writers not read"});
    merge(source, protocol);
    Ok(())
}

/// Appends the fields of `protocol` after those already in
/// `source["protocol"]`.
fn merge(source: &mut Value, protocol: Value) {
    if let (Some(to), Value::Object(from)) = (source["protocol"].as_object_mut(), protocol) {
        to.extend(from);
    }
}

/// The training and validation spellings of the NLUK list, in prompt-split
/// order, from a validated session.
fn spelling_strata(set: &Set) -> Value {
    let mut labels: Vec<&str> = set
        .segments
        .iter()
        .filter_map(|s| s.truth.as_deref())
        .collect();
    labels.sort_by_cached_key(|l| hash(format!("1729:{l}")));
    json!({"train": labels[..70], "valid": labels[70..105]})
}

/// Emits the sessions that `view` keeps, from the validation and test
/// writers, and returns the counts for the manifest's protocol object.
/// Training writers are skipped without being parsed.
fn convert_views(
    inputs: &mut Inputs,
    corpus: &mut Corpus,
    view: fn(&str, usize) -> Option<&'static str>,
) -> Result<Value> {
    let (writers, incomplete) = complete_sessions(inputs)?;
    let mut strata = Value::Null;
    let mut ink = BTreeSet::new();
    let mut counts = BTreeMap::new();
    // Emitted sessions in emission order, so sample ids map to sessions.
    let mut blocks: BTreeMap<&str, Vec<Value>> = BTreeMap::new();
    let (mut sessions, mut skipped, mut repeated) =
        (BTreeMap::new(), BTreeMap::new(), BTreeMap::new());
    for (writer, paths) in writers {
        let split = partition(&corpus.writer_key(&writer));
        if split == "train" {
            continue;
        }
        for (session, path) in paths.iter().enumerate() {
            let mut file = File {
                nluk: true,
                ..Default::default()
            };
            file.parse(path, inputs, corpus, false)?;
            let set = &mut file.set;
            if let Err(e) = validate(set, &writer, NLUK) {
                if session == 0 {
                    return Err(e);
                }
                *skipped.entry(split).or_insert(0usize) += 1;
                continue;
            }
            if strata.is_null() {
                strata = spelling_strata(set);
            }
            let Some(spellings) = view(split, session) else {
                // Hashed only, so no emitted word repeats it.
                for s in &set.segments {
                    let (_, strokes) = set.select(&s.range)?;
                    ink.insert(trajectory(&strokes));
                }
                continue;
            };
            *repeated.entry(split).or_insert(0usize) += fresh_prompts(set, &mut ink, spellings)?;
            if set.segments.is_empty() {
                continue;
            }
            for c in &mut set.components {
                c.header.language = Some("en".into());
            }
            let first_id = corpus.samples();
            set.emit(corpus)?;
            *sessions.entry(split).or_insert(0usize) += 1;
            blocks.entry(split).or_default().push(
                json!({"session": session + 1, "first_id": first_id, "words": set.segments.len()}),
            );
            *counts.entry(split).or_insert(0usize) += set.segments.len();
        }
    }
    Ok(
        json!({"incomplete":incomplete,"sessions":sessions,"words":counts,
      "skipped_sessions":skipped,"repeated_words_dropped":repeated,"session_blocks":blocks,
      "strata":strata}),
    )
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
    fn repeated_trajectories_are_dropped_after_session_one() {
        let header = Header {
            writer: "synthetic".into(),
            hz: Some(100.),
            channels: vec!["X".into(), "Y".into()],
            ..Default::default()
        };
        let session = |second: &str| {
            let mut set = Set::default();
            set.segment(r#"WORD 0-0 OK "ox""#).unwrap();
            set.pen(&header, true, "1 1\n2 2").unwrap();
            set.segment(r#"WORD 1-1 OK "toy""#).unwrap();
            set.pen(&header, true, second).unwrap();
            set
        };
        let mut ink = BTreeSet::new();
        let mut first = session("5 5");
        assert_eq!(drop_repeated(&mut first, &mut ink, true).unwrap(), 0);
        // A later session repeating one recording keeps only the new word.
        let mut later = session("6 6");
        assert_eq!(drop_repeated(&mut later, &mut ink, false).unwrap(), 1);
        let kept: Vec<_> = later
            .segments
            .iter()
            .map(|s| s.truth.clone().unwrap())
            .collect();
        assert_eq!(kept, ["toy"]);
        assert_eq!(
            later.select(&later.segments[0].range).unwrap().1[0][0].x,
            6.
        );
        // In session 1 a repeat stays an error, as in the v1 conversion.
        assert!(drop_repeated(&mut session("7 7"), &mut ink, true).is_err());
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

    #[test]
    fn m212_views_keep_unread_sessions_and_prompts_only() {
        // Validation writers: training spellings, every session.
        assert_eq!(m212_view("valid", 0), Some("train"));
        assert_eq!(m212_view("valid", 4), Some("train"));
        // Test writers: sessions 1 and 2 are the v1 en and nl views.
        assert_eq!(m212_view("test", 0), None);
        assert_eq!(m212_view("test", 1), None);
        assert_eq!(m212_view("test", 2), Some("test"));
        assert_eq!(m212_view("train", 3), None);
    }

    #[test]
    fn m213_views_use_disjoint_unread_spellings() {
        // Validation writers: the test spellings, every session.
        for session in 0..5 {
            assert_eq!(m213_view("valid", session), Some("test"));
            assert_eq!(m213_view("test", session), Some("known"));
            assert_eq!(m213_view("train", session), None);
        }
        let prompts = |split: &str| {
            let mut set = Set::default();
            for i in 0..210 {
                set.segment(&format!(r#"WORD 0-0 OK "fake{i}""#)).unwrap();
            }
            select_prompts(&mut set, split);
            set.segments
                .into_iter()
                .map(|s| s.truth.unwrap())
                .collect::<BTreeSet<_>>()
        };
        let (known, test) = (prompts("known"), prompts("test"));
        assert_eq!(known.len(), 105);
        assert!(known.is_disjoint(&test));
        let mut both = prompts("train");
        both.extend(prompts("valid"));
        assert_eq!(known, both);
        // The strata list the training then validation spellings.
        let mut set = Set::default();
        for i in 0..210 {
            set.segment(&format!(r#"WORD 0-0 OK "fake{i}""#)).unwrap();
        }
        let strata = spelling_strata(&set);
        let listed = |key: &str| {
            strata[key]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_str().unwrap().to_string())
                .collect::<BTreeSet<_>>()
        };
        assert_eq!(listed("train"), prompts("train"));
        assert_eq!(listed("valid"), prompts("valid"));
    }

    #[test]
    fn fresh_prompts_drop_repeats_of_any_earlier_word() {
        let header = Header {
            writer: "synthetic".into(),
            hz: Some(100.),
            channels: vec!["X".into(), "Y".into()],
            ..Default::default()
        };
        // 210 words, word i drawn at (i, offset).
        let session = |offset: usize| {
            let mut set = Set::default();
            for i in 0..210 {
                set.segment(&format!(r#"WORD {i}-{i} OK "fake{i}""#))
                    .unwrap();
                set.pen(&header, true, &format!("{i} {offset}")).unwrap();
            }
            set
        };
        let mut ink = BTreeSet::new();
        let mut first = session(0);
        assert_eq!(fresh_prompts(&mut first, &mut ink, "train").unwrap(), 0);
        assert_eq!(first.segments.len(), 70);
        // A full repeat of the session keeps nothing, even for other prompts.
        let mut again = session(0);
        assert_eq!(fresh_prompts(&mut again, &mut ink, "test").unwrap(), 105);
        assert!(again.segments.is_empty());
        let mut new = session(1);
        assert_eq!(fresh_prompts(&mut new, &mut ink, "test").unwrap(), 0);
        assert_eq!(new.segments.len(), 105);
    }
}
