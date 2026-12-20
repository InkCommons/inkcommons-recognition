//! Multi-line capture exports of the website (`docs/data/multiline-capture.md`):
//! ZIPs, or their extracted directories, of short texts written over two to
//! four lines from the multi-line prompt list. Only samples that are
//! publishable (CC BY 4.0 accepted and evaluation ticked) and confirmed by
//! the writer are converted. The prompt's split decides the corpus split:
//! `dev` prompts go to `valid`, `test` prompts to `test`. Nothing goes to
//! training, whatever the contributor ticked: the prompt list is an
//! evaluation list.
use crate::math_capture::{
    consent, guides, input_method, pressure_matches, sessions, Consent, LICENCE_ID, LICENCE_URL,
};
use crate::{hash, Inputs, Result};
use inkcommons_eval::multiline_prompts::{self, escape, Prompt, LIST, LIST_ID};
use inkcommons_eval::{capture_times, multiline_score};
use inkcommons_recognizer::Ink;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

/// Source annotation of the converted InkML.
pub const SOURCE: &str = "inkcommons-volunteer-multiline";

/// Notice for the converted set.
pub const NOTICE: &str = "\
Handwritten multi-line texts contributed by InkCommons volunteers under the
Creative Commons Attribution 4.0 International licence (CC BY 4.0):
https://creativecommons.org/licenses/by/4.0/legalcode.en
Credit: InkCommons volunteers, and the credit names in the consent register.
Changes: converted from capture ZIPs to InkML; traces kept as captured.
The prompt list (data/prompts/multiline-v1.toml) is dedicated to the public
domain under CC0 1.0.
Handwriting is personal data. Keep this set private until the maintainer
approves its publication. For evaluation only: never for training.
";

fn check(valid: bool, what: &str) -> Result<()> {
    if valid {
        Ok(())
    } else {
        Err(format!("invalid multi-line capture: {what}").into())
    }
}

/// The corpus split of a prompt split.
fn corpus_split(prompt: &Prompt) -> &'static str {
    if prompt.split == "test" {
        "test"
    } else {
        "valid"
    }
}

/// One written sample, ready for output.
struct Sample {
    split: &'static str,
    session: String,
    sample: String,
    prompt: String,
    truth: String,
    expected: Option<usize>,
    lang: String,
    ink: Ink,
    input: &'static str,
    guides: Option<Value>,
    stroke_lines: Option<Vec<Vec<u32>>>,
    reading: Option<Value>,
    /// Absolute writing times (`startedAt`, `endedAt`), when recorded.
    times: Option<(String, String)>,
}

#[derive(Default)]
struct Counts {
    sessions: usize,
    unpublishable_sessions: usize,
    unpublishable: usize,
    unconfirmed: usize,
}

/// The optional `reading` of the Evaluate page: `text` (lines joined by
/// `\n`), `model` and `decoding`. Its scores are recomputed here from the
/// text, never copied.
pub(crate) fn reading(
    sample: &Value,
    truth: &str,
    free: bool,
) -> std::result::Result<Option<Value>, String> {
    let Some(r) = sample.get("reading") else {
        return Ok(None);
    };
    let text = r["text"].as_str().ok_or("reading: text")?;
    if !r["model"]["id"].is_string() || r.get("decoding").is_some_and(|d| !d.is_object()) {
        return Err("reading: model or decoding".into());
    }
    let s = multiline_score::score(truth, free, text);
    let mut lines = inkcommons_eval::metrics::Tally::default();
    s.lines.iter().for_each(|t| lines.add(*t));
    Ok(Some(json!({
        "text": text, "model": r["model"], "decoding": r.get("decoding"),
        "found": s.found,
        "line_cer": (!free).then(|| lines.rate()),
        "cer_breaks": s.with_breaks.rate(), "cer_no_breaks": s.without_breaks.rate(),
    })))
}

fn session(files: &BTreeMap<String, String>, counts: &mut Counts) -> Result<Vec<Sample>> {
    let text = files.get("manifest.json").ok_or("manifest.json missing")?;
    let key = hash(text)[..16].to_string();
    let m: Value = serde_json::from_str(text)?;
    let keys = [
        "version",
        "kind",
        "prompts",
        "language",
        "device",
        "input",
        "units",
        "contributor",
        "licence",
        "publishable",
        "writer",
        "confirmation",
        "samples",
    ];
    let object = m.as_object().ok_or("manifest is not an object")?;
    check(
        object.keys().all(|k| keys.contains(&k.as_str())),
        "manifest fields",
    )?;
    // The optional writer profile (ADR 0042) is checked, never copied into
    // the corpus.
    inkcommons_eval::writer_profile::of_manifest(object)?;
    check(
        m["version"] == 1 && m["kind"] == "multiline" && m["confirmation"] == "sample",
        "manifest version",
    )?;
    let language = m["language"]
        .as_str()
        .filter(|l| multiline_prompts::LANGUAGES.contains(l))
        .ok_or("invalid multi-line capture: language")?;
    check(
        matches!(
            m["device"].as_str(),
            Some("unspecified" | "phone" | "tablet" | "computer")
        ),
        "device",
    )?;
    let list = multiline_prompts::repository();
    let prompts = &m["prompts"];
    check(
        prompts.as_object().is_some_and(|o| o.len() == 3)
            && prompts["list"] == LIST_ID
            && prompts["version"] == list.version,
        "prompt list name or version",
    )?;
    check(
        prompts["sha256"] == hash(LIST).as_str(),
        "prompt list sha256 differs from this repository's list",
    )?;
    let Consent { publishable, .. } = consent(&m)?;
    let input = input_method(&m)?;
    let samples = m["samples"]
        .as_array()
        .filter(|s| !s.is_empty())
        .ok_or("invalid multi-line capture: samples")?;
    let refs = files.get("refs.tsv").ok_or("refs.tsv missing")?;
    let refs: Vec<&str> = refs.lines().collect();
    check(
        refs.len() == samples.len() && files.len() == samples.len() + 2,
        "file count",
    )?;
    counts.sessions += 1;
    if !publishable {
        counts.unpublishable_sessions += 1;
        counts.unpublishable += samples.len();
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for (i, s) in samples.iter().enumerate() {
        let id = format!("lines-{:04}", i + 1);
        let file = format!("{id}.inkml");
        let fail = |what: &str| format!("invalid multi-line capture: {id}: {what}");
        check(
            s.as_object().is_some_and(|o| {
                o.keys().all(|k| {
                    matches!(
                        k.as_str(),
                        "id" | "file"
                            | "prompt"
                            | "text"
                            | "lines"
                            | "lang"
                            | "confirmed"
                            | "pointerTypes"
                            | "pressure"
                            | "guides"
                            | "strokeLines"
                            | "reading"
                            | "startedAt"
                            | "endedAt"
                    )
                })
            }) && s["id"] == id.as_str()
                && s["file"] == file.as_str()
                && s["confirmed"].is_boolean(),
            "sample id",
        )?;
        let prompt_id = s["prompt"].as_str().ok_or_else(|| fail("prompt"))?;
        let prompt = list
            .get(prompt_id)
            .ok_or_else(|| fail(&format!("prompt {prompt_id} is not in the list")))?;
        let truth = prompt.truth();
        if prompt.language != language || s["lang"] != language {
            return Err(fail("lang differs from the session or prompt language").into());
        }
        if s["text"] != truth.as_str() {
            return Err(fail("text differs from the prompt").into());
        }
        let expected = prompt.expected_lines();
        if !s.get("lines").is_some_and(|n| *n == json!(expected)) {
            return Err(fail("lines differs from the prompt's line count").into());
        }
        check(
            refs[i] == format!("{id}\t{prompt_id}\t{}", escape(&truth)),
            "references",
        )?;
        let reading = reading(s, &truth, prompt.free).map_err(|e| fail(&e))?;
        let times = capture_times::sample(s).map_err(|e| fail(&e))?;
        if s["confirmed"] != true {
            counts.unconfirmed += 1;
            continue;
        }
        let xml = files.get(&file).ok_or("sample file missing")?;
        capture_times::inkml(xml, times.as_ref().map(|t| t.0.as_str())).map_err(|e| fail(&e))?;
        let doc = inkcommons_inkml::read(xml)?;
        for (kind, value) in [
            ("truth", truth.as_str()),
            ("source", "inkcommons-multiline-capture"),
            ("language", language),
            ("prompt", prompt_id),
        ] {
            if doc.annotation(kind) != Some(value) {
                return Err(fail(&format!("InkML {kind}")).into());
            }
        }
        let pointers = s["pointerTypes"]
            .as_array()
            .ok_or_else(|| fail("pointers"))?;
        check(
            !doc.ink.strokes.is_empty()
                && pointers.len() == doc.ink.strokes.len()
                && doc.ink.strokes.iter().all(|t| !t.points.is_empty()),
            "strokes",
        )?;
        pressure_matches(s, &doc.ink)?;
        let guides = guides(s)?;
        let stroke_lines = s
            .get("strokeLines")
            .map(|v| {
                multiline_prompts::stroke_lines(v, truth.split('\n').count(), doc.ink.strokes.len())
            })
            .transpose()
            .map_err(|e| fail(&e))?;
        out.push(Sample {
            split: corpus_split(prompt),
            session: key.clone(),
            sample: id,
            prompt: prompt_id.into(),
            truth,
            expected,
            lang: language.into(),
            ink: doc.ink,
            input,
            guides,
            stroke_lines,
            reading,
            times,
        });
    }
    Ok(out)
}

/// Convert every session into `out/valid/` and `out/test/`. Returns the
/// number of samples.
pub fn convert(inputs: &mut Inputs, out: &Path, source: Value) -> Result<usize> {
    let mut counts = Counts::default();
    let mut samples = Vec::new();
    let mut keys = BTreeSet::new();
    for files in sessions(inputs, "multiline")? {
        let manifest = files.get("manifest.json").ok_or("manifest.json missing")?;
        if !keys.insert(hash(manifest)) {
            return Err("the same capture session is in the input twice".into());
        }
        samples.extend(session(&files, &mut counts)?);
    }
    if counts.sessions == 0 {
        return Err("no multi-line capture in the input".into());
    }
    // Deterministic order, independent of file names and walk order.
    samples.sort_by(|a, b| (a.split, &a.session, &a.sample).cmp(&(b.split, &b.session, &b.sample)));
    fs::create_dir(out)?;
    let result = write(out, &samples, &counts, source, inputs);
    if result.is_err() {
        fs::remove_dir_all(out)?;
    }
    result
}

/// One row of a split's index.jsonl. Optional fields only when recorded.
/// `split` is the corpus split, from the prompt list (the capture's
/// manifest carries none).
fn index_row(s: &Sample, id: usize, name: &str) -> Value {
    let split = s.split;
    let mut row = json!({
        "id": id, "path": format!("{split}/{name}.inkml"), "split": split, "prompt": s.prompt,
        "truth": s.truth, "lines": s.expected, "lang": s.lang,
        "paper": s.guides.as_ref().and_then(|g| g.get("paper")),
        "strokes": s.ink.strokes.len(), "session": s.session, "input": s.input,
    });
    if let Some(guides) = &s.guides {
        row["guides"] = guides.clone();
    }
    if let Some(lines) = &s.stroke_lines {
        row["strokeLines"] = json!(lines);
    }
    if let Some(reading) = &s.reading {
        row["reading"] = reading.clone();
    }
    if let Some((start, end)) = &s.times {
        row["startedAt"] = json!(start);
        row["endedAt"] = json!(end);
    }
    row
}

fn write(
    out: &Path,
    samples: &[Sample],
    counts: &Counts,
    source: Value,
    inputs: &Inputs,
) -> Result<usize> {
    let mut indexes = BTreeMap::<&str, String>::new();
    let mut refs = BTreeMap::<&str, String>::new();
    let mut prompts = BTreeMap::<&str, usize>::new();
    let mut methods = BTreeMap::<&str, usize>::new();
    let mut langs = BTreeMap::<&str, usize>::new();
    let mut papers = BTreeMap::<&str, usize>::new();
    let mut with_stroke_lines = 0;
    // Samples are sorted by split, so identifiers are unique across splits.
    for (n, s) in samples.iter().enumerate() {
        let id = n + 1;
        let name = format!("{id:08}");
        let dir = out.join(s.split);
        if !indexes.contains_key(s.split) {
            fs::create_dir(&dir)?;
        }
        let document = inkcommons_inkml::write(
            &s.ink,
            &[
                ("truth", &s.truth),
                ("source", SOURCE),
                ("language", &s.lang),
                ("prompt", &s.prompt),
            ],
        );
        fs::write(dir.join(format!("{name}.inkml")), document)?;
        let row = index_row(s, id, &name);
        indexes
            .entry(s.split)
            .or_default()
            .push_str(&format!("{row}\n"));
        refs.entry(s.split).or_default().push_str(&format!(
            "{name}\t{}\t{}\n",
            s.prompt,
            escape(&s.truth)
        ));
        *prompts.entry(&s.prompt).or_default() += 1;
        *methods.entry(s.input).or_default() += 1;
        *langs.entry(&s.lang).or_default() += 1;
        let paper = s
            .guides
            .as_ref()
            .and_then(|g| g["paper"].as_str())
            .unwrap_or("absent");
        *papers.entry(paper).or_default() += 1;
        with_stroke_lines += usize::from(s.stroke_lines.is_some());
    }
    for (split, index) in &indexes {
        fs::write(out.join(split).join("index.jsonl"), index)?;
        fs::write(out.join(split).join("refs.tsv"), &refs[split])?;
    }
    fs::write(out.join("LICENSE"), NOTICE)?;
    let count = |split: &str| samples.iter().filter(|s| s.split == split).count();
    let list = multiline_prompts::repository();
    let manifest = json!({
        "version": 1,
        "kind": "multiline",
        "format": "multiline-capture",
        "dataset": source,
        "licence": LICENCE_ID,
        "licence_url": LICENCE_URL,
        "prompts": {"list": LIST_ID, "version": list.version, "sha256": hash(LIST)},
        "split": {"rule": "by-prompt-split-v1", "test": count("test"), "train": 0,
                  "valid": count("valid")},
        "sessions": counts.sessions,
        "samples": samples.len(),
        "excluded": {"unpublishable_sessions": counts.unpublishable_sessions,
                     "unpublishable_samples": counts.unpublishable,
                     "unconfirmed_samples": counts.unconfirmed},
        "prompt_counts": prompts,
        "input_methods": methods,
        "langs": langs,
        "papers": papers,
        "stroke_lines": with_stroke_lines,
        "index_sha256": indexes.iter().map(|(s, i)| (s.to_string(), hash(i))).collect::<BTreeMap<_, _>>(),
        "inputs_sha256": inputs.fingerprint()?,
    });
    fs::write(
        out.join("manifest.json"),
        serde_json::to_string_pretty(&manifest)? + "\n",
    )?;
    Ok(samples.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The French fixture session, with an edit.
    fn french(edit: impl FnOnce(&mut Value, &mut BTreeMap<String, String>)) -> Result<Vec<Sample>> {
        macro_rules! file {
            ($name:literal) => {
                (
                    $name.to_string(),
                    include_str!(concat!("../tests/data/multiline-capture/fr/", $name)).to_string(),
                )
            };
        }
        let mut files = BTreeMap::from([
            file!("manifest.json"),
            file!("refs.tsv"),
            file!("lines-0001.inkml"),
            file!("lines-0002.inkml"),
            file!("lines-0003.inkml"),
        ]);
        let mut m: Value = serde_json::from_str(&files["manifest.json"]).unwrap();
        edit(&mut m, &mut files);
        files.insert("manifest.json".into(), m.to_string());
        session(&files, &mut Counts::default())
    }

    #[test]
    fn the_fixture_session_converts_with_its_splits() {
        let samples = french(|_, _| {}).unwrap();
        let splits: Vec<(&str, &str)> = samples
            .iter()
            .map(|s| (s.prompt.as_str(), s.split))
            .collect();
        assert_eq!(
            splits,
            [("p01", "valid"), ("p09", "test"), ("p08", "valid")]
        );
        assert_eq!(samples[0].expected, Some(2));
        assert_eq!(samples[2].expected, None);
        // Unconfirmed samples are dropped.
        let samples = french(|m, _| m["samples"][1]["confirmed"] = json!(false)).unwrap();
        assert_eq!(samples.len(), 2);
    }

    #[test]
    fn samples_are_checked_against_the_prompt_list() {
        type Edit = fn(&mut Value, &mut BTreeMap<String, String>);
        let cases: [(&str, Edit); 12] = [
            ("text differs", |m, _| {
                m["samples"][0]["text"] = json!("Le jardin dort. La pluie tombe.")
            }),
            ("line count", |m, _| m["samples"][0]["lines"] = json!(3)),
            ("line count", |m, _| m["samples"][2]["lines"] = json!(2)),
            ("line count", |m, _| {
                m["samples"][0].as_object_mut().unwrap().remove("lines");
            }),
            ("lang", |m, _| m["samples"][0]["lang"] = json!("en")),
            ("lang", |m, _| m["language"] = json!("en")),
            // An English prompt in a French session.
            ("lang", |m, _| m["samples"][0]["prompt"] = json!("p17")),
            ("sha256", |m, _| {
                m["prompts"]["sha256"] = json!("0".repeat(64))
            }),
            ("version", |m, _| m["prompts"]["version"] = json!(2)),
            ("references", |_, f| {
                let refs = f["refs.tsv"].replacen("\\n", " ", 1);
                f.insert("refs.tsv".into(), refs);
            }),
            ("strokeLines", |m, _| {
                m["samples"][0]["strokeLines"][1] = json!([0])
            }),
            ("InkML truth", |_, f| {
                let ink = f["lines-0001.inkml"].replace("dort.\nLa", "dort. La");
                f.insert("lines-0001.inkml".into(), ink);
            }),
        ];
        for (why, edit) in cases {
            let err = match french(edit) {
                Ok(_) => panic!("{why}: accepted"),
                Err(e) => e.to_string(),
            };
            assert!(err.contains(why), "{why}: {err}");
        }
        let err = french(|m, _| m["samples"][0]["guides"]["paper"] = json!("dots"))
            .err()
            .unwrap();
        assert!(err.to_string().contains("guides"), "{err}");
        let err = french(|m, _| m["kind"] = json!("math")).err().unwrap();
        assert!(err.to_string().contains("manifest version"), "{err}");
    }

    #[test]
    fn writing_times_are_optional_checked_and_kept() {
        const START: &str = "2026-12-19T10:15:02.125Z";
        const END: &str = "2026-12-19T10:15:09.900Z";
        let stamp = |f: &mut BTreeMap<String, String>, time: &str| {
            let ink = f["lines-0001.inkml"].replace(
                "    </traceFormat>\n  </context>",
                &format!(
                    "    </traceFormat>\n    <timestamp xml:id=\"start\" timeString=\"{time}\"/>\n  </context>"
                ),
            );
            f.insert("lines-0001.inkml".into(), ink);
        };
        let samples = french(|m, f| {
            m["samples"][0]["startedAt"] = json!(START);
            m["samples"][0]["endedAt"] = json!(END);
            stamp(f, START);
        })
        .unwrap();
        assert_eq!(samples[0].times, Some((START.into(), END.into())));
        let row = index_row(&samples[0], 1, "00000001");
        assert_eq!(row["startedAt"], START);
        assert_eq!(row["endedAt"], END);
        assert!(index_row(&samples[1], 2, "00000002")
            .get("startedAt")
            .is_none());
        for (why, edit) in [
            (
                "both or neither",
                Box::new(|m: &mut Value, f: &mut BTreeMap<String, String>| {
                    m["samples"][0]["startedAt"] = json!(START);
                    stamp(f, START);
                }) as Box<dyn FnOnce(&mut Value, &mut BTreeMap<String, String>)>,
            ),
            (
                "before startedAt",
                Box::new(|m: &mut Value, f: &mut BTreeMap<String, String>| {
                    m["samples"][0]["startedAt"] = json!(END);
                    m["samples"][0]["endedAt"] = json!(START);
                    stamp(f, END);
                }),
            ),
            (
                "timestamp differs",
                Box::new(|m: &mut Value, f: &mut BTreeMap<String, String>| {
                    m["samples"][0]["startedAt"] = json!(START);
                    m["samples"][0]["endedAt"] = json!(END);
                    stamp(f, END);
                }),
            ),
            (
                "timestamp without startedAt",
                Box::new(|_: &mut Value, f: &mut BTreeMap<String, String>| stamp(f, START)),
            ),
        ] {
            let err = french(edit).err().unwrap().to_string();
            assert!(err.contains(why), "{why}: {err}");
        }
    }

    #[test]
    fn readings_are_rescored_from_their_text() {
        let truth = "Il neige.\nTout est blanc.";
        let r = json!({"reading": {"text": "Il neige.\nTout est blanc.", "cer_breaks": 0.5,
                                    "model": {"id": "a/b", "revision": "local"}}});
        let out = reading(&r, truth, false).unwrap().unwrap();
        assert_eq!(out["found"], 2);
        assert_eq!(out["cer_breaks"], 0.0);
        assert_eq!(out["line_cer"], 0.0);
        let merged =
            json!({"reading": {"text": "Il neige. Tout est blanc.", "model": {"id": "a/b"}}});
        let out = reading(&merged, truth, false).unwrap().unwrap();
        assert_eq!(out["found"], 1);
        assert!(out["cer_breaks"].as_f64().unwrap() > 0.0);
        assert_eq!(out["cer_no_breaks"], 0.0);
        assert!(reading(&json!({"reading": {"text": 1}}), truth, false).is_err());
        assert!(reading(&json!({"reading": {"text": ""}}), truth, false).is_err());
    }
}
