//! Read a local InkML line without writing to it.
use inkcommons_gesture::{compare, compare_candidate, compare_text, FrenchHand, Settings};
use inkcommons_inkml::{profile, read};
use inkcommons_recognizer::{CtcRecognizer, Options, Recognizer};
use std::{env, fs, path::Path};

const USAGE: &str = "usage: gesture [--settings JSON] FILE.inkml HAND (truth | best | recognize MODEL_DIR | dense MODEL_DIR | align MODEL_DIR TEXT)";

fn load(dir: &str) -> Result<CtcRecognizer, Box<dyn std::error::Error>> {
    Ok(CtcRecognizer::from_bytes(
        &fs::read(Path::new(dir).join("model.safetensors"))?,
        &fs::read(Path::new(dir).join("model.alphabet.txt"))?,
    )?)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args: Vec<_> = env::args().skip(1).collect();
    // Same JSON as the replay request: {"marks": {...}, "writer": {...}}.
    let settings: Settings = if args.first().is_some_and(|a| a == "--settings") {
        let json = args.get(1).ok_or(USAGE)?.clone();
        args.drain(..2);
        serde_json::from_str(&json)?
    } else {
        Settings::default()
    };
    let settings = &settings;
    let [path, name, selection, rest @ ..] = args.as_slice() else {
        return Err(USAGE.into());
    };
    let hand = FrenchHand::from_name(name).ok_or("unknown hand preset")?;
    let xml = fs::read_to_string(path)?;
    let report = match (selection.as_str(), rest) {
        ("truth", []) => {
            let (doc, profile) = profile::read(&xml)?;
            compare(
                &doc.ink,
                profile.truth.as_deref().ok_or("missing truth")?,
                &profile.truth_spans,
                hand,
                profile.seed.unwrap_or(7),
                settings,
            )?
        }
        ("best", []) => {
            let (doc, profile) = profile::read(&xml)?;
            let reading = profile.recognition.ok_or("missing recognition")?;
            if reading.partial {
                return Err("expected a final reading".into());
            }
            compare_candidate(
                &doc.ink,
                reading.best().ok_or("no candidate")?,
                hand,
                profile.seed.unwrap_or(7),
                settings,
            )?
        }
        ("align", [dir, text]) => {
            compare_text(&read(&xml)?.ink, text, &load(dir)?, hand, 7, settings)?
        }
        ("recognize" | "dense", [dir]) => {
            let ink = read(&xml)?.ink;
            let model = load(dir)?;
            let reading = model.recognize(&ink, &Options::default())?;
            let best = reading.best().ok_or("no candidate")?;
            if selection == "dense" {
                compare_text(&ink, &best.text, &model, hand, 7, settings)?
            } else {
                compare_candidate(&ink, best, hand, 7, settings)?
            }
        }
        _ => return Err(USAGE.into()),
    };
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}
