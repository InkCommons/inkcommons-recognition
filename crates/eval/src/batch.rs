//! Evaluate one frozen inksynth or PluColl NLUK split in index order.
use crate::truth_order::TruthOrder;
use crate::{images, lm, sha256, CliResult as Result};
use inkcommons_eval::bowl_comparison::BowlComparison;
use inkcommons_inkml::profile::{self, Direction};
use inkcommons_recognizer::decode::{
    BeamOptions, LanguageModel, Lexicon, OutputType, SymbolLm, NUMERIC_LOG_PROB,
};
use inkcommons_recognizer::marks::MarkOrder;
use inkcommons_recognizer::{
    offline::OfflineRecognizer, v2::ImageSource, Augment, CtcRecognizer, Options, TTA_POOL,
};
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
    let mut compare_bowls = false;
    let mut mark_order = MarkOrder::Off;
    let mut truth_order = None;
    let mut output_type = OutputType::Auto;
    let mut numeric_log_prob = NUMERIC_LOG_PROB;
    let mut symbol: Option<[&str; 6]> = None;
    let mut augment: Vec<Augment> = Vec::new();
    let mut pool = TTA_POOL;
    let mut open_lexicon: Option<(&str, f32)> = None;
    let mut flags = flags;
    loop {
        flags = match flags {
            ["--compare-bowls", rest @ ..] => {
                compare_bowls = true;
                rest
            }
            ["--mark-order", mode, rest @ ..] => {
                mark_order = match *mode {
                    "off" => MarkOrder::Off,
                    "strokes" => MarkOrder::Strokes,
                    "split" => MarkOrder::Split,
                    _ => return Err("expected --mark-order off, strokes or split".into()),
                };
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
            ["--tta", spec, rest @ ..] => {
                augment = Augment::parse_list(spec)?;
                rest
            }
            ["--tta-pool", n, rest @ ..] => {
                pool = n.parse()?;
                if pool == 0 {
                    return Err("expected --tta-pool N >= 1".into());
                }
                rest
            }
            ["--open-lexicon", dir, penalty, rest @ ..] => {
                let penalty: f32 = penalty.parse()?;
                if !penalty.is_finite() || penalty < 0.0 {
                    return Err("expected --open-lexicon DIR PENALTY >= 0".into());
                }
                open_lexicon = Some((dir, penalty));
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
    if open_lexicon.is_some() && output_type != OutputType::Text {
        return Err("--open-lexicon applies to --output-type text only".into());
    }
    let (width, extras) = match flags {
        [] => (1, &[][..]),
        ["--beam", width, rest @ ..] => (width.parse()?, rest),
        _ => return Err("expected --beam WIDTH".into()),
    };
    if compare_bowls
        && (width < 2
            || !augment.is_empty()
            || !matches!(output_type, OutputType::Auto | OutputType::Text))
    {
        return Err(
            "--compare-bowls requires --beam WIDTH >= 2, auto or text output and no --tta".into(),
        );
    }
    if !flags.is_empty() && width < 2 {
        return Err("expected beam width >= 2".into());
    }
    let max_candidates = if compare_bowls { width.min(4) } else { 1 };
    let mut comparison = BowlComparison::default();
    let mut adjusted = String::new();
    let bytes = fs::read(weights)?;
    let alphabet = fs::read(weights.with_extension("alphabet.txt"))?;
    let data = fs::read(corpus.join("manifest.json"))?;
    let manifest: Value = serde_json::from_slice(&data)?;
    if manifest["version"] != 1 {
        return Err("expected a v1 manifest".into());
    }
    let nluk = manifest["converter"] == "inkcorpus";
    let reader = if manifest.get("images").is_some() {
        if compare_bowls {
            return Err("--compare-bowls requires online ink".into());
        }
        Reader::Images(
            OfflineRecognizer::from_bytes(&bytes, &alphabet)?,
            images::inspect(corpus, &manifest)?,
        )
    } else {
        Reader::Ink(CtcRecognizer::from_bytes(&bytes, &alphabet)?)
    };
    if !augment.is_empty() && matches!(reader, Reader::Images(..)) {
        return Err("--tta reads ink, not images".into());
    }
    let languages = if nluk {
        nluk_languages(&manifest, split)?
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

    if let Some(parent) = out.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::create_dir(out)?;
    let mut timings = String::from("id\tlanguage\tunit\tns\n");
    let mut resources = BTreeMap::new();
    let mut symbol_resources = BTreeMap::new();
    let mut open_resources = BTreeMap::new();
    let mut ids = HashSet::new();
    let mut tables = BTreeMap::<String, Tables>::new();
    let mut hashes = BTreeMap::new();
    let mut decoder_languages = BTreeMap::new();
    let mut directions = BTreeMap::new();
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
        let open;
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
        if let Some((dir, penalty)) = open_lexicon {
            if beam.lexicon.is_some() {
                return Err("use --open-lexicon or --lexicon, not both".into());
            }
            let (text, hash) = lm::resource(dir, decoder_lang, None, &texts)?;
            open_resources.insert(lang, hash);
            open = Lexicon::new(text.lines())?;
            beam.lexicon = Some(&open);
            beam.unknown_word_penalty = Some(penalty);
        }
        let options = Options {
            languages: vec![decoder_lang.into()],
            max_candidates,
            mark_order,
            output_type,
        };
        let group = format!("{split}/{lang}");
        let index = fs::read_to_string(corpus.join(&group).join("index.jsonl"))?;
        hashes.insert(lang, sha256(index.as_bytes()));
        if manifest["counts"][&group] != index.lines().count() || index.is_empty() {
            return Err(format!("incomplete index for {group}").into());
        }
        let mut record = |id: u64,
                          unit: &str,
                          direction: Option<Direction>,
                          truth: &str,
                          hyp: &str,
                          elapsed: u128|
         -> Result<()> {
            writeln!(timings, "{id}\t{lang}\t{unit}\t{elapsed}")?;
            if let Some(d) = direction {
                *directions.entry(d.as_str()).or_insert(0usize) += 1;
            }
            for key in table_keys(lang, unit, direction) {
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
                    record(line.id, "line", None, &line.text, hyp, elapsed)?;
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
            // The effective direction (ADR 0040): of the document, or of the groups
            // of a v2 profile when they all agree.
            let direction = annotations.sample_direction(doc.ink.strokes.len());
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
            let result = if augment.is_empty() {
                model.recognize_with_beam(&doc.ink, &options, beam)?
            } else {
                model.recognize_augmented(&doc.ink, &options, beam, &augment, pool)?
            };
            let elapsed = start.elapsed().as_nanos();
            let hyp = result.best().map_or("", |c| c.text.as_str());
            if compare_bowls {
                // Both beams see the same candidate limit. Keep the primary
                // hypotheses and timings untouched by the second pass.
                let reranked = model.recognize_with_bowls(&doc.ink, &options, beam)?;
                reranked.validate_for(&doc.ink)?;
                let alternative = reranked.best().map_or("", |c| c.text.as_str());
                comparison.record(&truth, hyp, alternative);
                writeln!(adjusted, "{}\t{alternative}", row.id)?;
            }
            record(row.id, &row.unit, direction, &truth, hyp, elapsed)?;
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
        "flags": flags, "max_candidates": max_candidates, "resource_sha256": resources, "symbol_lm": symbol, "symbol_lm_sha256": symbol_resources, "split": split,
        "samples": ids.len(), "corpus": corpus, "manifest_sha256": sha256(&data),
        "index_sha256": hashes, "weights": weights, "model_sha256": sha256(&bytes),
        "alphabet_sha256": sha256(&alphabet), "flip_y": nluk,
        "decoder_languages": decoder_languages, "texts_sha256": texts,
        "mark_order": format!("{mark_order:?}").to_lowercase(), "school_order": truth_order == Some(TruthOrder::School),
        "truth_order": truth_order.map(|k| format!("{k:?}").to_lowercase()),
        "output_type": output_type.name(), "numeric_log_prob": numeric_log_prob
    });
    // Keys added only when the options are used, so runs without them keep
    // their bytes.
    let mut run = run;
    if compare_bowls {
        fs::write(out.join("bowls.tsv"), adjusted)?;
        run["bowl_comparison"] = json!(comparison);
    }
    if !augment.is_empty() {
        run["tta"] = json!(augment.iter().map(|a| format!("{a:?}")).collect::<Vec<_>>());
        run["tta_pool"] = json!(pool);
    }
    if let Some((_, penalty)) = open_lexicon {
        run["open_lexicon_penalty"] = json!(penalty);
        run["open_lexicon_sha256"] = json!(open_resources);
    }
    // Samples per writing direction (ADR 0040), only when some carry one.
    if !directions.is_empty() {
        run["directions"] = json!(directions);
    }
    fs::write(out.join("run.json"), serde_json::to_vec_pretty(&run)?)?;
    Ok(())
}

/// Output tables a sample enters: all samples, its language, its language and
/// unit and, when all its strokes have the same direction (ADR 0040: the
/// document `direction`, or a v2 group value), that direction under
/// `direction/`. Samples without one stay out of those tables: absence means
/// unspecified, never `ltr`. So do samples whose groups differ.
fn table_keys(lang: &str, unit: &str, direction: Option<Direction>) -> Vec<String> {
    let mut keys = vec![String::new(), lang.into(), format!("{lang}/{unit}")];
    if let Some(d) = direction {
        keys.push(format!("direction/{d}"));
    }
    keys
}

/// Languages of a PluColl corpus written by inkcorpus: NLUK v1 (English, and
/// Dutch on the test split), its sessions view (M2.11: English train and
/// valid only, same writers, spellings and upward Y) or the M2.12 views
/// (English valid and test, `--plucoll-nluk-m212`), or the M2.13 views
/// (English valid and test, `--plucoll-nluk-m213`).
fn nluk_languages(manifest: &Value, split: &str) -> Result<&'static [&'static str]> {
    let source = &manifest["sources"][0];
    let protocol = source["protocol"]["id"].as_str().unwrap_or_default();
    if source["id"] != "plucoll"
        || !matches!(
            protocol,
            "nluk-v1" | "nluk-v1-sessions" | "nluk-v1-m212" | "nluk-v1-m213"
        )
        || manifest["config"]["y_axis"] != "up"
    {
        return Err("expected PluColl NLUK v1 with upward Y".into());
    }
    match (protocol, split) {
        ("nluk-v1", "test") => Ok(&["en", "nl"]),
        ("nluk-v1-sessions", "test") => Err("the PluColl sessions view has no test split".into()),
        _ => Ok(&["en"]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest(protocol: &str) -> Value {
        json!({"sources": [{"id": "plucoll", "protocol": {"id": protocol}}], "config": {"y_axis": "up"}})
    }

    #[test]
    fn direction_tables_only_for_annotated_samples() {
        assert_eq!(table_keys("fr", "word", None), ["", "fr", "fr/word"]);
        for (direction, key) in Direction::ALL.into_iter().zip([
            "direction/ltr",
            "direction/rtl",
            "direction/vertical-rl",
            "direction/vertical-lr",
        ]) {
            assert_eq!(
                table_keys("en", "line", Some(direction)),
                ["", "en", "en/line", key]
            );
        }
    }

    #[test]
    fn plucoll_views_read_their_languages() {
        assert_eq!(
            nluk_languages(&manifest("nluk-v1"), "test").unwrap(),
            &["en", "nl"]
        );
        assert_eq!(
            nluk_languages(&manifest("nluk-v1"), "valid").unwrap(),
            &["en"]
        );
        assert_eq!(
            nluk_languages(&manifest("nluk-v1-sessions"), "valid").unwrap(),
            &["en"]
        );
        assert!(nluk_languages(&manifest("nluk-v1-sessions"), "test").is_err());
        for split in ["valid", "test"] {
            for protocol in ["nluk-v1-m212", "nluk-v1-m213"] {
                assert_eq!(nluk_languages(&manifest(protocol), split).unwrap(), &["en"]);
            }
        }
        assert!(nluk_languages(&manifest("other"), "valid").is_err());
        let mut down = manifest("nluk-v1");
        down["config"]["y_axis"] = json!("down");
        assert!(nluk_languages(&down, "valid").is_err());
    }
}
