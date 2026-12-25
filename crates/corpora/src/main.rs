//! Convert a local, approved release. No network access or archive extraction.
mod detexify;
mod iam;
mod input;
mod math_capture;
mod multiline_capture;
mod output;
mod unipen;

use inkcommons_eval::manifest;
use input::Inputs;
use output::{Corpus, Point, Sample};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::Path;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const USAGE: &str =
    "inkcorpus convert --format unipen|iam-ondb|detexify|math-capture|multiline-capture --input DIR --dataset ID --out NEW_DIR
    [--official-splits] [--language TAG] [--y-axis up|down] [--test-fixtures] [--plucoll-nluk | --plucoll-nluk-sessions | --plucoll-nluk-m212 | --plucoll-nluk-m213]";

fn hash(bytes: impl AsRef<[u8]>) -> String {
    hex::encode(Sha256::digest(bytes))
}

fn approval(register: &str, id: &str, format: &str) -> Result<Value> {
    let checked = manifest::check(register).map_err(|errors| errors.join("\n"))?;
    let entry = checked
        .dataset
        .iter()
        .find(|d| d.id == id && d.status == "approved")
        .ok_or_else(|| format!("{id} is not approved in data/datasets.toml"))?;
    if !matches!(
        (id, format),
        ("unipen" | "plucoll", "unipen")
            | ("iam-ondb", "iam-ondb")
            | ("detexify-data", "detexify")
            | ("inkcommons-volunteer-math", "math-capture")
            | ("inkcommons-volunteer-multiline", "multiline-capture")
    ) {
        return Err("unsupported dataset/format combination".into());
    }
    Ok(json!({"id": id, "url": entry.url, "licence": entry.licence,
              "licence_url": entry.licence_url, "checked": entry.checked,
              "register_sha256": hash(register)}))
}

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        Some("convert") => (),
        Some("--help" | "-h") => {
            println!("{USAGE}");
            return Ok(());
        }
        _ => return Err(USAGE.into()),
    }
    let (mut format, mut input, mut dataset, mut out) = (None, None, None, None);
    let (mut language, mut axis) = (None, None);
    let (mut nluk, mut sessions, mut m212, mut m213) = (false, false, false, false);
    let (mut fixtures, mut official) = (false, false);
    while let Some(flag) = args.next() {
        let mut value = || args.next().ok_or(USAGE);
        match flag.as_str() {
            "--format" => format = Some(value()?),
            "--input" => input = Some(value()?),
            "--dataset" => dataset = Some(value()?),
            "--out" => out = Some(value()?),
            "--language" => language = Some(value()?),
            "--y-axis" => axis = Some(value()?),
            "--test-fixtures" => fixtures = true,
            "--plucoll-nluk" => nluk = true,
            "--plucoll-nluk-sessions" => (nluk, sessions) = (true, true),
            "--plucoll-nluk-m212" => (nluk, m212) = (true, true),
            "--plucoll-nluk-m213" => (nluk, m213) = (true, true),
            "--official-splits" => official = true,
            _ => return Err(USAGE.into()),
        }
    }
    let id = dataset.as_deref().ok_or(USAGE)?;
    let format = format.as_deref().ok_or(USAGE)?;
    let input = Path::new(input.as_deref().ok_or(USAGE)?);
    let out = Path::new(out.as_deref().ok_or(USAGE)?);
    let (default_language, default_axis) = match format {
        "unipen" => ("und", "up"),
        "iam-ondb" => ("en", "down"),
        // Isolated symbols with their own layout: no text options apply.
        "detexify" if !(official || nluk) && language.is_none() && axis.is_none() => {
            ("und", "down")
        }
        "math-capture" if !(official || nluk) && language.is_none() && axis.is_none() => {
            ("und", "down")
        }
        "multiline-capture" if !(official || nluk) && language.is_none() && axis.is_none() => {
            ("und", "down")
        }
        _ => return Err(USAGE.into()),
    };
    let axis = axis.as_deref().unwrap_or(default_axis);
    if !matches!(axis, "up" | "down") {
        return Err(USAGE.into());
    }
    if nluk
        && ([sessions, m212, m213].iter().filter(|v| **v).count() > 1
            || id != "plucoll"
            || axis != "up"
            || official
            || language.is_some())
    {
        return Err(USAGE.into());
    }
    let language = language.as_deref().unwrap_or(default_language);
    // Resolve the current register in the build checkout, independent of cwd.
    let package = Path::new(env!("CARGO_MANIFEST_DIR"));
    let (mut source, mut inputs) = if fixtures {
        if id != format!("fixture-{format}")
            || input.canonicalize()? != package.join("tests/data").join(format).canonicalize()?
        {
            return Err(
                "--test-fixtures requires the matching bundled fixture id and directory".into(),
            );
        }
        (
            json!({"id":id,"licence":"MIT","synthetic":true}),
            Inputs::fixtures(format),
        )
    } else {
        let register = fs::read_to_string(package.join("../../data/datasets.toml"))?;
        let source = approval(&register, id, format)?;
        (source, Inputs::open(input)?)
    };

    if format == "detexify" {
        let n = detexify::convert(&mut inputs, out, source)?;
        println!("{n} samples in {}", out.display());
        return Ok(());
    }
    if format == "math-capture" {
        let n = math_capture::convert(&mut inputs, out, source)?;
        println!("{n} formulas in {}", out.display());
        return Ok(());
    }
    if format == "multiline-capture" {
        let n = multiline_capture::convert(&mut inputs, out, source)?;
        println!("{n} multi-line samples in {}", out.display());
        return Ok(());
    }
    let mut corpus = Corpus::new(out, id, format, language, axis, official, &mut inputs)?;
    let result = match format {
        "unipen" if sessions => {
            unipen::plucoll::convert_sessions(&mut inputs, &mut corpus, &mut source)
        }
        "unipen" if m212 => unipen::plucoll::convert_m212(&mut inputs, &mut corpus, &mut source),
        "unipen" if m213 => unipen::plucoll::convert_m213(&mut inputs, &mut corpus, &mut source),
        "unipen" if nluk => unipen::plucoll::convert(&mut inputs, &mut corpus, &mut source),
        "unipen" => unipen::convert(&mut inputs, &mut corpus),
        _ => iam::convert(&mut inputs, &mut corpus),
    }
    .and_then(|()| corpus.finish(source, &inputs));
    match result {
        Ok(n) => println!("{n} samples in {}", out.display()),
        Err(e) => {
            // Only a directory newly reserved by this invocation can reach here.
            fs::remove_dir_all(out)?;
            return Err(e);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn approval_requires_a_valid_review_and_matching_format() {
        // An in-memory policy example only. Never edit the repository register.
        let register = r#"
            [[dataset]]
            id = "unipen"
            name = "Synthetic policy example"
            url = "https://example.org"
            mode = "online"
            languages = ["und"]
            status = "approved"
            licence = "MIT"
            licence_url = "https://example.org/license"
            checked = "2026-12-17"
            access = "local"
            writers = "2"
            samples = "2"
            uses = {training="allowed", evaluation="allowed", commercial="allowed"}
            reviewer = "example"
        "#;
        assert!(approval(register, "unipen", "unipen").is_ok());
        assert!(approval(register, "unipen", "iam-ondb").is_err());
        for status in ["candidate", "reviewing", "rejected"] {
            assert!(approval(&register.replace("approved", status), "unipen", "unipen").is_err());
        }
        assert!(approval(
            &register.replace("reviewer = \"example\"", ""),
            "unipen",
            "unipen"
        )
        .is_err());
    }

    #[test]
    fn linked_writers_cannot_cross_official_splits() {
        let base =
            Path::new("../../data/generated").join(format!("corpora-link-{}", std::process::id()));
        fs::create_dir_all(&base).unwrap();
        fs::write(
            base.join("writer-keys.tsv"),
            "invented-1 same\ninvented-2 same\n",
        )
        .unwrap();
        for file in ["one.dat", "two.dat", "device.inc", "splits.tsv"] {
            fs::copy(Path::new("tests/data/unipen").join(file), base.join(file)).unwrap();
        }
        let mut inputs = Inputs::open(&base).unwrap();
        assert!(inputs.read("../outside.inc").is_err());
        let out = base.join("out");
        let mut corpus = Corpus::new(
            &out,
            "fixture-unipen",
            "unipen",
            "und",
            "up",
            true,
            &mut inputs,
        )
        .unwrap();
        let err = unipen::convert(&mut inputs, &mut corpus).unwrap_err();
        assert!(err.to_string().contains("writer overlap"));
        assert!(!out.join("manifest.json").exists());
        fs::remove_dir_all(base).unwrap();
    }
}
