//! Style profiles through the C interface (ADR 0048): a thin layer over
//! `crates/graphometry` (ADR 0043). It aligns each sample's text to its ink
//! with the shared `text_align` and the engine's text model, builds the
//! individual profile, and pools individual profiles into a population.
//! Profiles are passed through as JSON, unchanged, so that changes of the
//! graphometry crate reach hosts without a change of this interface.
use crate::engine::{Engine, Failure};
use crate::ink::Input;
use inkcommons_graphometry::align::{self, Thresholds};
use inkcommons_graphometry::population;
use inkcommons_graphometry::profile::{self, InputCounts, Options, Role, Sample, SampleMeta};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// Most samples in one profile request, and most profiles in one population.
pub const MAX_SAMPLES: usize = 10_000;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SampleInput {
    ink: Input,
    /// The text written, aligned to the ink.
    text: String,
    /// BCP 47 language of the text, counted in `input.languages`.
    language: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProfileRequest {
    #[allow(dead_code)]
    version: u32,
    /// The samples of one writer.
    samples: Vec<SampleInput>,
    /// Month of creation, `YYYY-MM`.
    created: String,
    /// Bootstrap seed (default 1).
    seed: Option<u64>,
    /// Bootstrap draws (default 200).
    bootstrap: Option<usize>,
    /// Input files counted in `input.files` (default: one per sample).
    files: Option<usize>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PopulationRequest {
    #[allow(dead_code)]
    version: u32,
    /// Individual profiles, one per writer.
    profiles: Vec<Value>,
    /// Month of creation, `YYYY-MM`.
    created: String,
    /// Individual profiles to compare with the population.
    #[serde(default)]
    compare: Vec<Value>,
}

fn month(created: &str) -> Result<(), Failure> {
    let b = created.as_bytes();
    let ok = b.len() == 7
        && b[..4].iter().all(u8::is_ascii_digit)
        && b[4] == b'-'
        && matches!(
            &created[5..],
            "01" | "02" | "03" | "04" | "05" | "06" | "07" | "08" | "09" | "10" | "11" | "12"
        );
    if ok {
        Ok(())
    } else {
        Err(Failure::Request(format!(
            "created must be a month YYYY-MM, got {created:?}"
        )))
    }
}

/// `{version, profile, alignment}`: the profile and how many samples each
/// alignment method linked (`ctc`, `stroke-gaps`) or left unaligned
/// (`low_confidence`, `failed`).
pub fn build(engine: Option<&Engine>, r: ProfileRequest) -> Result<Vec<u8>, Failure> {
    let model = engine.and_then(Engine::text_model).ok_or_else(|| {
        Failure::Request("a style profile needs an engine with a text model".into())
    })?;
    month(&r.created)?;
    if r.samples.is_empty() || r.samples.len() > MAX_SAMPLES {
        return Err(Failure::Request(format!(
            "expected 1 to {MAX_SAMPLES} samples, got {}",
            r.samples.len()
        )));
    }
    let n = r.samples.len();
    let (mut inks, mut letters, mut texts, mut languages) = (
        Vec::with_capacity(n),
        Vec::with_capacity(n),
        Vec::with_capacity(n),
        Vec::with_capacity(n),
    );
    let mut alignment: BTreeMap<&str, usize> = BTreeMap::new();
    for (i, s) in r.samples.into_iter().enumerate() {
        if s.text.trim().is_empty() {
            return Err(Failure::Request(format!("sample {} has no text", i + 1)));
        }
        let ink = s
            .ink
            .ink()
            .map_err(|e| Failure::Failed(format!("sample {}: {e}", i + 1)))?;
        let (outcome, aligned) = match align::align(model, &ink, &s.text, Thresholds::default()) {
            Ok(a) => (a.method.as_str(), Some(a.letters)),
            Err(e) => (e.as_str(), None),
        };
        *alignment.entry(outcome).or_default() += 1;
        inks.push(ink);
        letters.push(aligned);
        texts.push(s.text);
        languages.push(s.language);
    }
    let samples: Vec<Sample<'_>> = (0..n)
        .map(|i| Sample {
            ink: &inks[i],
            text: Some(&texts[i]),
            letters: letters[i].as_deref(),
            role: Role::Training,
            meta: SampleMeta {
                language: languages[i].clone(),
                ..SampleMeta::default()
            },
        })
        .collect();
    let counts = InputCounts {
        files: r.files.unwrap_or(samples.len()),
        excluded: BTreeMap::new(),
        forced_alignment: letters.iter().any(Option::is_some),
    };
    let defaults = Options::default();
    let opts = Options {
        seed: r.seed.unwrap_or(defaults.seed),
        bootstrap: r.bootstrap.unwrap_or(defaults.bootstrap),
        created: r.created.clone(),
        ..defaults
    };
    let profile = profile::build(&samples, &counts, &opts);
    serde_json::to_vec(&json!({"version": 1, "profile": profile, "alignment": alignment}))
        .map_err(|e| Failure::Failed(e.to_string()))
}

/// `{version, population, writers, export, comparisons}`: the pooled
/// population (`scope: population`), the writers behind each element, the
/// export (`null` below [population::MIN_WRITERS] writers) and one
/// comparison per profile of `compare`.
pub fn pool(r: PopulationRequest) -> Result<Vec<u8>, Failure> {
    month(&r.created)?;
    if r.profiles.len() > MAX_SAMPLES || r.compare.len() > MAX_SAMPLES {
        return Err(Failure::Request(format!("at most {MAX_SAMPLES} profiles")));
    }
    let refs: Vec<&Value> = r.profiles.iter().collect();
    let pooled = population::pool(&refs, &r.created).map_err(Failure::Request)?;
    let comparisons: Vec<Value> = r
        .compare
        .iter()
        .map(|w| Value::Object(population::compare(&pooled, w)))
        .collect();
    let export = population::export(&pooled).ok();
    serde_json::to_vec(&json!({
        "version": 1,
        "population": pooled.profile,
        "writers": pooled.writers,
        "export": export,
        "comparisons": comparisons,
    }))
    .map_err(|e| Failure::Failed(e.to_string()))
}
