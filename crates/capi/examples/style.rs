//! The native reference of style profile parity tests (InkCommons.jl): the
//! same results as `inkcommons_style_profile`, `inkcommons_style_population`
//! and `inkcommons_synthesize` with a profile, computed with direct calls to
//! `crates/graphometry` and the Cursive engine instead of the C interface.
//!
//!     style profile MODEL_DIR CREATED FILE.inkml...
//!     style population CREATED PROFILE.json... [--compare PROFILE.json...]
//!     style synthesize PROFILE.json SEED TEXT
//!
//! `profile` reads each InkML file's ink, its `truth` as the text and its
//! `language`, aligns the text to the ink and prints `{version, profile,
//! alignment}`. `population` prints `{version, population, writers, export,
//! comparisons}`. `synthesize` writes one line with the fitted profile and
//! prints its InkML document.
use inkcommons_cursive::export_inkml;
use inkcommons_graphometry::align::{self, Thresholds};
use inkcommons_graphometry::engine::fit;
use inkcommons_graphometry::population;
use inkcommons_graphometry::profile::{self, InputCounts, Options, Role, Sample, SampleMeta};
use inkcommons_inkml::profile as inkml_profile;
use inkcommons_recognizer::CtcRecognizer;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::{env, fs, path::Path};

const USAGE: &str = "usage: style profile MODEL_DIR CREATED FILE.inkml... | \
    style population CREATED PROFILE.json... [--compare PROFILE.json...] | \
    style synthesize PROFILE.json SEED TEXT";

type Error = Box<dyn std::error::Error>;

fn read_json(path: &str) -> Result<Value, Error> {
    Ok(serde_json::from_str(&fs::read_to_string(path)?)?)
}

fn build(dir: &str, created: &str, files: &[String]) -> Result<Value, Error> {
    let model = CtcRecognizer::from_bytes(
        &fs::read(Path::new(dir).join("model.safetensors"))?,
        &fs::read(Path::new(dir).join("model.alphabet.txt"))?,
    )?;
    let mut inks = Vec::new();
    let mut texts = Vec::new();
    let mut languages = Vec::new();
    let mut letters = Vec::new();
    let mut alignment: BTreeMap<&str, usize> = BTreeMap::new();
    for file in files {
        let (doc, annotations) = inkml_profile::read(&fs::read_to_string(file)?)?;
        let text = annotations.truth.ok_or("missing truth")?;
        let (outcome, aligned) = match align::align(&model, &doc.ink, &text, Thresholds::default())
        {
            Ok(a) => (a.method.as_str(), Some(a.letters)),
            Err(e) => (e.as_str(), None),
        };
        *alignment.entry(outcome).or_default() += 1;
        inks.push(doc.ink);
        texts.push(text);
        languages.push(annotations.language);
        letters.push(aligned);
    }
    let samples: Vec<Sample<'_>> = (0..inks.len())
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
        files: samples.len(),
        excluded: BTreeMap::new(),
        forced_alignment: letters.iter().any(Option::is_some),
    };
    let opts = Options {
        created: created.into(),
        ..Options::default()
    };
    let profile = profile::build(&samples, &counts, &opts);
    Ok(json!({"version": 1, "profile": profile, "alignment": alignment}))
}

fn pool(created: &str, args: &[String]) -> Result<Value, Error> {
    let split = args
        .iter()
        .position(|a| a == "--compare")
        .unwrap_or(args.len());
    let profiles = args[..split]
        .iter()
        .map(|p| read_json(p))
        .collect::<Result<Vec<_>, _>>()?;
    let others = args[(split + 1).min(args.len())..]
        .iter()
        .map(|p| read_json(p))
        .collect::<Result<Vec<_>, _>>()?;
    let refs: Vec<&Value> = profiles.iter().collect();
    let pooled = population::pool(&refs, created)?;
    let comparisons: Vec<Value> = others
        .iter()
        .map(|w| Value::Object(population::compare(&pooled, w)))
        .collect();
    Ok(json!({
        "version": 1,
        "population": pooled.profile,
        "writers": pooled.writers,
        "export": population::export(&pooled).ok(),
        "comparisons": comparisons,
    }))
}

fn synthesize(profile: &str, seed: &str, text: &str) -> Result<String, Error> {
    let seed: u64 = seed.parse()?;
    let points = fit(&read_json(profile)?)
        .write(text, seed)
        .map_err(|e| format!("{e:?}"))?;
    Ok(
        export_inkml(text, &points, inkcommons::PROFILE_HAND, seed, "fr")
            .map_err(|e| format!("{e:?}"))?,
    )
}

fn main() -> Result<(), Error> {
    let args: Vec<String> = env::args().skip(1).collect();
    match args.as_slice() {
        [mode, dir, created, files @ ..] if mode == "profile" && !files.is_empty() => {
            println!("{}", serde_json::to_string(&build(dir, created, files)?)?);
        }
        [mode, created, rest @ ..] if mode == "population" && !rest.is_empty() => {
            println!("{}", serde_json::to_string(&pool(created, rest)?)?);
        }
        [mode, profile, seed, text] if mode == "synthesize" => {
            print!("{}", synthesize(profile, seed, text)?);
        }
        _ => return Err(USAGE.into()),
    }
    Ok(())
}
