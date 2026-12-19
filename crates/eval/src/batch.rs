//! Evaluate one frozen inksynth or PluColl NLUK split in index order.
use crate::truth_order::TruthOrder;
use crate::{images, lm, sha256, CliResult as Result};
use inkcommons_inkml::profile;
use inkcommons_recognizer::decode::{
    BeamOptions, LanguageModel, Lexicon, OutputType, SymbolLm, NUMERIC_LOG_PROB,
};
use inkcommons_recognizer::marks::MarkOrder;
use inkcommons_recognizer::{offline::OfflineRecognizer, v2::ImageSource, CtcRecognizer, Options};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashSet};
use std::fmt::Write;
use std::fs;
use std::path::{Component, Path};
use std::time::Instant;

#[derive(Deserialize)]
struct Row {
    id: u64,
    path: String,
    hand: String,
    unit: String,
    reference_version: u32,
}

#[derive(Default)]
struct Tables {
    refs: String,
    hyps: String,
}

enum Reader {
    Ink(CtcRecognizer),
    Images(OfflineRecognizer, images::Corpus),
}

pub fn run(weights: &Path, corpus: &Path, split: &str, out: &Path, flags: &[&str]) -> Result<()> {
    // Stroke order switches come first and are recorded in run.json.
    let mut mark_order = MarkOrder::Off;
    let mut truth_order = None;
    let mut output_type = OutputType::Auto;
    let mut numeric_log_prob = NUMERIC_LOG_PROB;
    let mut symbol: Option<[&str; 6]> = None;
    // Exploration: test-time augmentation, e.g. `--tta sx1.3,sx0.87,sh0.15,sh-0.15`.
    let mut tta: Vec<(f32, f32)> = Vec::new();
    let mut tta_n = 4usize;
    let mut format_w = 0f64;
    let mut flags = flags;
    loop {
        flags = match flags {
            ["--mark-order", mode, rest @ ..] => {
                mark_order = match *mode {
                    "off" => MarkOrder::Off,
                    "strokes" => MarkOrder::Strokes,
                    "split" => MarkOrder::Split,
                    _ => return Err("expected --mark-order off, strokes or split".into()),
                };
                rest
            }
            ["--tta", spec, rest @ ..] => {
                for v in spec.split(',') {
                    let (k, x) = v.split_at(2);
                    let x: f32 = x.parse()?;
                    tta.push(match k {
                        "sx" => (x, 0.0),
                        "sh" => (1.0, x),
                        _ => return Err("expected --tta sxF|shF,...".into()),
                    });
                }
                rest
            }
            ["--format-prior", w, rest @ ..] => {
                format_w = w.parse()?;
                rest
            }
            ["--tta-n", n, rest @ ..] => {
                tta_n = n.parse()?;
                rest
            }
            ["--output-type", name, rest @ ..] => {
                output_type = OutputType::from_name(name).ok_or(
                    "expected --output-type auto, text, number, alphanumeric or inline-math",
                )?;
                rest
            }
            ["--symbol-lm", source, order, weight, word, char, mode, rest @ ..] => {
                symbol = Some([source, order, weight, word, char, mode]);
                rest
            }
            ["--numeric-log-prob", value, rest @ ..] => {
                numeric_log_prob = value.parse()?;
                rest
            }
            ["--school-order", rest @ ..] => {
                truth_order = Some(TruthOrder::School);
                rest
            }
            ["--letter-order", rest @ ..] => {
                truth_order = Some(TruthOrder::Letter);
                rest
            }
            _ => break,
        };
    }
    if !matches!(split, "train" | "valid" | "test") {
        return Err("expected train, valid or test".into());
    }
    let bytes = fs::read(weights)?;
    let alphabet = fs::read(weights.with_extension("alphabet.txt"))?;
    let data = fs::read(corpus.join("manifest.json"))?;
    let manifest: Value = serde_json::from_slice(&data)?;
    if manifest["version"] != 1 {
        return Err("expected a v1 manifest".into());
    }
    let nluk = manifest["converter"] == "inkcorpus";
    let reader = if manifest.get("images").is_some() {
        Reader::Images(
            OfflineRecognizer::from_bytes(&bytes, &alphabet)?,
            images::inspect(corpus, &manifest)?,
        )
    } else {
        Reader::Ink(CtcRecognizer::from_bytes(&bytes, &alphabet)?)
    };
    let languages: &[&str] = if nluk {
        let source = &manifest["sources"][0];
        if source["id"] != "plucoll"
            || source["protocol"]["id"] != "nluk-v1"
            || manifest["config"]["y_axis"] != "up"
        {
            return Err("expected PluColl NLUK v1 with upward Y".into());
        }
        if split == "test" {
            &["en", "nl"]
        } else {
            &["en"]
        }
    } else {
        &["fr", "en"]
    };
    // PluColl supplies no LM text. Bind external resources to the checked-in
    // synthetic training register, keeping the existing sidecar hash checks.
    // The special-word register (M2.6b) only respells words of that register
    // and records its hash, so it binds to the same resources.
    let special = sha256(include_bytes!("../../../data/texts-special.toml"));
    // The M2.7 numeric evaluation register shares no normalised prompt with
    // the prose register (inksynth numeric-texts), so prose resources apply.
    let numeric_eval =
        manifest["texts_sha256"] == sha256(include_bytes!("../../../data/texts-numeric-eval.toml"));
    let texts = if nluk || manifest["texts_sha256"] == json!(special) || numeric_eval {
        json!(sha256(include_bytes!("../../../data/texts.toml")))
    } else {
        manifest["texts_sha256"].clone()
    };

    let (width, extras) = match flags {
        [] => (1, &[][..]),
        ["--beam", width, rest @ ..] => (width.parse()?, rest),
        _ => return Err("expected --beam WIDTH".into()),
    };
    if !flags.is_empty() && width < 2 {
        return Err("expected beam width >= 2".into());
    }
    if let Some(parent) = out.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::create_dir(out)?;
    let mut timings = String::from("id\tlanguage\tunit\tns\n");
    let mut resources = BTreeMap::new();
    let mut symbol_resources = BTreeMap::new();
    let mut ids = HashSet::new();
    let mut tables = BTreeMap::<String, Tables>::new();
    let mut hashes = BTreeMap::new();
    let mut decoder_languages = BTreeMap::new();
    for &lang in languages {
        // The Dutch view tests the same English system out of domain.
        let decoder_lang = if nluk { "en" } else { lang };
        decoder_languages.insert(lang, decoder_lang);
        let mut beam = BeamOptions {
            width,
            numeric_log_prob,
            ..Default::default()
        };
        let lm;
        let lexicon;
        let extra_lexicon;
        let symbol_lm;
        if let Some([source, order, weight, word, char, mode]) = symbol {
            let order: u8 = order.parse()?;
            let text = match source.strip_prefix("prose:") {
                Some(dir) => lm::resource(dir, decoder_lang, Some(order), &texts)?.0,
                None => fs::read_to_string(source)?,
            };
            symbol_resources.insert(lang, sha256(text.as_bytes()));
            symbol_lm = LanguageModel::from_bytes(text.as_bytes())?;
            beam.symbol_lm = Some(SymbolLm {
                lm: &symbol_lm,
                order: order.into(),
                weight: weight.parse()?,
                word_bonus: word.parse()?,
                char_bonus: char.parse()?,
                numeric_class: match mode {
                    "class" => true,
                    "plain" => false,
                    _ => return Err("expected --symbol-lm ... class or plain".into()),
                },
            });
        }
        match extras {
            [] => (),
            ["--lm", dir, order, weight, bonus, rest @ ..] if rest.len() <= 1 => {
                let (text, hash) = lm::resource(dir, decoder_lang, Some(order.parse()?), &texts)?;
                resources.insert(lang, hash);
                lm = LanguageModel::from_bytes(text.as_bytes())?;
                beam.lm = Some(&lm);
                beam.lm_weight = weight.parse()?;
                beam.word_bonus = bonus.parse()?;
                if let [value] = rest {
                    beam.char_bonus = value.parse()?;
                }
            }
            ["--lexicon", dir, cost] => {
                let (text, hash) = lm::resource(dir, decoder_lang, None, &texts)?;
                resources.insert(lang, hash);
                lexicon = Lexicon::new(text.lines())?;
                beam.lexicon = Some(&lexicon);
                beam.unknown_word_penalty = Some(cost.parse()?);
            }
            _ => {
                return Err(
                    "expected --lm DIR ORDER WEIGHT WORD_BONUS [CHAR_BONUS] or --lexicon DIR COST"
                        .into(),
                )
            }
        }
        // Exploration: INKREC_LEXICON=DIR:COST adds DIR/LANG.lex as an open
        // lexicon next to the LM.
        if let Ok(spec) = std::env::var("INKREC_LEXICON") {
            let (dir, cost) = spec.rsplit_once(':').ok_or("DIR:COST")?;
            extra_lexicon = Lexicon::new(
                fs::read_to_string(Path::new(dir).join(format!("{decoder_lang}.lex")))?.lines(),
            )?;
            beam.lexicon = Some(&extra_lexicon);
            beam.unknown_word_penalty = Some(cost.parse()?);
        }
        let options = Options {
            languages: vec![decoder_lang.into()],
            max_candidates: 1,
            mark_order,
            output_type,
        };
        let group = format!("{split}/{lang}");
        let index = fs::read_to_string(corpus.join(&group).join("index.jsonl"))?;
        hashes.insert(lang, sha256(index.as_bytes()));
        if manifest["counts"][&group] != index.lines().count() || index.is_empty() {
            return Err(format!("incomplete index for {group}").into());
        }
        let mut record =
            |id: u64, unit: &str, truth: &str, hyp: &str, elapsed: u128| -> Result<()> {
                writeln!(timings, "{id}\t{lang}\t{unit}\t{elapsed}")?;
                for key in [String::new(), lang.into(), format!("{lang}/{unit}")] {
                    let t = tables.entry(key).or_default();
                    writeln!(t.refs, "{id}\t{truth}")?;
                    writeln!(t.hyps, "{id}\t{hyp}")?;
                }
                Ok(())
            };
        let model = match &reader {
            Reader::Ink(model) => model,
            Reader::Images(model, images) => {
                beam.max_candidates = options.max_candidates;
                for line in &images.groups[&group] {
                    ids.insert(line.id);
                    let rgb = line.rgb(corpus)?;
                    let image = ImageSource {
                        id: line.path.clone(),
                        revision: line.rgb_sha256.clone(),
                        width: line.width,
                        height: line.height,
                        orientation: 0,
                    };
                    let start = Instant::now();
                    let result = model.recognize(&rgb, &image, decoder_lang, beam)?;
                    let elapsed = start.elapsed().as_nanos();
                    let hyp = result.candidates.first().map_or("", |c| c.text.as_str());
                    record(line.id, "line", &line.text, hyp, elapsed)?;
                }
                continue;
            }
        };
        for line in index.lines() {
            let row: Row = serde_json::from_str(line)?;
            let path = Path::new(&row.path);
            if row.reference_version != 1
                || !matches!(row.unit.as_str(), "word" | "line")
                || !path.starts_with(&group)
                || !path.components().all(|c| matches!(c, Component::Normal(_)))
                || manifest["hands"][&row.hand] != split
                || !ids.insert(row.id)
            {
                return Err(format!("invalid index entry for sample {}", row.id).into());
            }
            let xml = fs::read_to_string(corpus.join(path))?;
            let (mut doc, annotations) = profile::read(&xml)?;
            if annotations.hand.as_ref() != Some(&row.hand)
                || annotations.language.as_deref() != Some(lang)
            {
                return Err(format!("profile/index mismatch for {}", row.path).into());
            }
            let truth = annotations.truth.ok_or("missing truth annotation")?;
            if let Some(kind) = truth_order {
                let order = kind
                    .order(&truth, &annotations.truth_spans, &doc.ink)
                    .ok_or_else(|| format!("no truth spans for {kind:?} order in {}", row.path))?;
                doc.ink = order.apply(&doc.ink);
            }
            if truth.contains(['\n', '\r']) {
                return Err("line break in reference".into());
            }
            if nluk {
                for stroke in &mut doc.ink.strokes {
                    for point in &mut stroke.points {
                        point.y = -point.y;
                    }
                }
            }
            let start = Instant::now();
            let hyp = if tta.is_empty() && format_w == 0. {
                let result = model.recognize_with_beam(&doc.ink, &options, beam)?;
                result.best().map_or(String::new(), |c| c.text.clone())
            } else {
                tta_read_with(model, &doc.ink, &options, beam, &tta, tta_n, format_w)?
                    .best()
                    .map_or(String::new(), |c| c.text.clone())
            };
            let elapsed = start.elapsed().as_nanos();
            let hyp = hyp.as_str();
            record(row.id, &row.unit, &truth, hyp, elapsed)?;
        }
    }

    fs::write(out.join("timings.tsv"), timings)?;
    for (group, t) in tables {
        let dir = out.join(group);
        fs::create_dir_all(&dir)?;
        fs::write(dir.join("refs.tsv"), t.refs)?;
        fs::write(dir.join("hyps.tsv"), t.hyps)?;
    }
    let run = json!({
        "inkrec": env!("CARGO_PKG_VERSION"), "decoder": if width == 1 { "greedy" } else { "beam" },
        "flags": flags, "max_candidates": 1, "resource_sha256": resources, "symbol_lm": symbol, "symbol_lm_sha256": symbol_resources, "split": split,
        "samples": ids.len(), "corpus": corpus, "manifest_sha256": sha256(&data),
        "index_sha256": hashes, "weights": weights, "model_sha256": sha256(&bytes),
        "alphabet_sha256": sha256(&alphabet), "flip_y": nluk,
        "decoder_languages": decoder_languages, "texts_sha256": texts,
        "mark_order": format!("{mark_order:?}").to_lowercase(), "school_order": truth_order == Some(TruthOrder::School),
        "truth_order": truth_order.map(|k| format!("{k:?}").to_lowercase()),
        "output_type": output_type.name(), "numeric_log_prob": numeric_log_prob
    });
    fs::write(out.join("run.json"), serde_json::to_vec_pretty(&run)?)?;
    Ok(())
}

/// Test-time augmentation (exploration): read the line as written and under
/// each `(x stretch, shear)` variant, pool the `n` best texts of every
/// reading, and keep the text with the best mean CTC log likelihood over
/// all readings plus the decoder's language terms.
pub(crate) fn tta_read(
    model: &CtcRecognizer,
    ink: &inkcommons_recognizer::Ink,
    options: &Options,
    beam: inkcommons_recognizer::decode::BeamOptions<'_>,
    variants: &[(f32, f32)],
    n: usize,
) -> Result<inkcommons_recognizer::Recognition> {
    tta_read_with(model, ink, options, beam, variants, n, 0.)
}

/// Digit grouping (exploration): +1 per well-grouped number (1 to 3 digits
/// then groups of exactly 3, separated by single spaces), -1 per number
/// with spaces between digit groups that break that rule.
pub(crate) fn format_score(text: &str) -> f64 {
    let mut score = 0.;
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if !chars[i].is_ascii_digit()
            || (i > 0
                && (chars[i - 1].is_ascii_digit() || chars[i - 1] == ',' || chars[i - 1] == '.'))
        {
            i += 1;
            continue;
        }
        let mut groups = vec![0usize];
        let mut j = i;
        while j < chars.len() {
            if chars[j].is_ascii_digit() {
                *groups.last_mut().unwrap() += 1;
                j += 1;
            } else if chars[j] == ' ' && j + 1 < chars.len() && chars[j + 1].is_ascii_digit() {
                groups.push(0);
                j += 1;
            } else {
                break;
            }
        }
        if groups.len() > 1 {
            let ok = (1..=3).contains(&groups[0]) && groups[1..].iter().all(|&g| g == 3);
            score += if ok { 1. } else { -1. };
        } else if groups[0] >= 5 && !(j < chars.len() && matches!(chars[j], '-' | '/')) {
            // A long digit run with no grouping: a lost group space.
            score -= 0.5;
        }
        i = j.max(i + 1);
    }
    score
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn tta_read_with(
    model: &CtcRecognizer,
    ink: &inkcommons_recognizer::Ink,
    options: &Options,
    beam: inkcommons_recognizer::decode::BeamOptions<'_>,
    variants: &[(f32, f32)],
    n: usize,
    format_w: f64,
) -> Result<inkcommons_recognizer::Recognition> {
    let points = ink.strokes.iter().flat_map(|s| &s.points);
    let (mut cx, mut cy, mut count) = (0f32, 0f32, 0f32);
    for p in points {
        cx += p.x;
        cy += p.y;
        count += 1.;
    }
    let (cx, cy) = (cx / count.max(1.), cy / count.max(1.));
    let mut inks = vec![ink.clone()];
    for &(sx, sh) in variants {
        let mut v = ink.clone();
        for s in &mut v.strokes {
            for p in &mut s.points {
                p.x = cx + sx * (p.x - cx) + sh * (p.y - cy);
            }
        }
        inks.push(v);
    }
    let many = Options {
        max_candidates: n,
        ..options.clone()
    };
    let mut texts = std::collections::BTreeSet::new();
    let mut probs = Vec::new();
    let mut readings = Vec::new();
    for v in &inks {
        let r = model.recognize_with_beam(v, &many, beam)?;
        texts.extend(r.candidates.iter().map(|c| c.text.clone()));
        probs.push(model.line_log_probs(v, options)?);
        readings.push(r);
    }
    let alphabet = model.alphabet();
    let mut best = (f64::NEG_INFINITY, String::new());
    for t in texts {
        let mut optical = 0.;
        for lp in &probs {
            optical += alphabet.ctc_score(lp, &t)?;
        }
        let s = optical / probs.len() as f64
            + beam.score_parts(&t).total()
            + format_w * format_score(&t);
        if s > best.0 {
            best = (s, t);
        }
    }
    // The reading that proposed the text, with it first: its spans index the
    // same strokes and points as the plain ink.
    let mut out = readings
        .into_iter()
        .find(|r| r.candidates.iter().any(|c| c.text == best.1))
        .expect("a reading proposed it");
    let k = out
        .candidates
        .iter()
        .position(|c| c.text == best.1)
        .unwrap();
    let chosen = out.candidates.remove(k);
    out.candidates.insert(0, chosen);
    out.candidates.truncate(options.max_candidates.max(1));
    Ok(out)
}
