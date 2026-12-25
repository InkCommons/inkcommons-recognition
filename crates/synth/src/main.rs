//! Generate local, labelled synthetic InkML and images.
mod augment;
mod capture;
mod coherence;
mod config;
mod delayed;
mod documents;
mod formula;
mod images;
mod math;
mod multiline;
mod numeric;
mod order;
mod pages;
mod population;
mod prompts;
mod realism;
mod robust;
mod special;
mod style;
mod style_report;

use config::Config;
use fastrand::Rng;
use inkcommons_cursive::{
    export_inkml, layout_french_hand, layout_school_with_options, FrenchHand, FrenchStyle,
};
use inkcommons_eval::texts::{self, Source};
use inkcommons_inkml::profile;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const DEFAULT: &str = include_str!("../../../data/synth/default.toml");
pub(crate) const TEXTS: &str = include_str!("../../../data/texts.toml");
const RECIPE: &str = include_str!("../../../data/synth/recipe.toml");
const USAGE: &str = "inksynth --out data/generated/<name> [--config FILE] [--texts FILE | --tiny] [--seed N] [--limit N] [--exclude-nluk-tokens FILE] [--population FILE] [--read-model DIR]
inksynth images --out data/generated/<name> [same corpus options] [--lines 1..16] [--ruling seyes|lined|squared|small-squares|plain] [--capture clean|scan|photo] [--page-layout POPULATION.json]
inksynth build-texts --raw DIR --recipe FILE --out FILE [--config FILE]
inksynth build-special --texts FILE --exclude-nluk-tokens FILE --out FILE [--seed N]
inksynth math --out data/generated/<name> [--config FILE] [--seed N] [--limit N]
inksynth documents --out data/generated/<name> [--seed N] [--train N] [--valid N] [--test N] [--population FILE] [--page-layout FILE] [--render SPLIT,...]
inksynth pages --out data/generated/<name> [--seed N] [--dev N] [--test N]
inksynth math-capture --out NEW_DIR --prompts m01,m02 [options]
inksynth multiline-capture --out NEW_DIR --prompts p01,p09 [options]
inksynth numeric-texts --out DATA_DIR [--seed N | --extended]
inksynth long-number-texts --out DATA_DIR [--seed N]
inksynth population-profile --corpus DIR [--corpus DIR ...] --model DIR --out FILE [--created YYYY-MM]
inksynth style-sheet --config FILE [--config FILE ...] [--population FILE] --out FILE.svg [--writers N]
inksynth style-diversity --config FILE [--config FILE ...] [--population FILE] [--model DIR] --out FILE.json [--writers N]";

#[derive(Default)]
struct Options {
    seed: Option<u64>,
    limit: Option<usize>,
    nluk: Option<PathBuf>,
    population: Option<PathBuf>,
    read_model: Option<PathBuf>,
    images: Option<images::Options>,
}

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1).peekable();
    if args.peek().map(String::as_str) == Some("build-texts") {
        return prompts::build(args.skip(1));
    }
    if args.peek().map(String::as_str) == Some("build-special") {
        return special::build(args.skip(1));
    }
    if args.peek().map(String::as_str) == Some("math-capture") {
        return capture::main(args.skip(1));
    }
    if args.peek().map(String::as_str) == Some("multiline-capture") {
        return multiline::main(args.skip(1));
    }
    if args.peek().map(String::as_str) == Some("documents") {
        return documents::main(args.skip(1));
    }
    if args.peek().map(String::as_str) == Some("pages") {
        return pages::main(args.skip(1));
    }
    if args.peek().map(String::as_str) == Some("math") {
        return math::main(args.skip(1));
    }
    if args.peek().map(String::as_str) == Some("numeric-texts") {
        return numeric::main(args.skip(1));
    }
    if args.peek().map(String::as_str) == Some("long-number-texts") {
        return numeric::long_main(args.skip(1));
    }
    if args.peek().map(String::as_str) == Some("population-profile") {
        return population::main(args.skip(1));
    }
    if args.peek().map(String::as_str) == Some("style-sheet") {
        return style_report::sheet_main(args.skip(1));
    }
    if args.peek().map(String::as_str) == Some("style-diversity") {
        return style_report::diversity_main(args.skip(1));
    }
    let mut out = None;
    let mut opts = Options::default();
    if args.next_if(|s| s == "images").is_some() {
        opts.images = Some(images::Options::default());
        opts.limit = Some(20);
    }
    let (mut config, mut texts, mut tiny) = (DEFAULT.to_owned(), None, false);
    while let Some(flag) = args.next() {
        let mut value = || args.next().ok_or(USAGE);
        match flag.as_str() {
            "--out" => out = Some(PathBuf::from(value()?)),
            "--config" => config = fs::read_to_string(value()?)?,
            "--texts" if !tiny => texts = Some(PathBuf::from(value()?)),
            "--tiny" if texts.is_none() => tiny = true,
            "--seed" => opts.seed = Some(value()?.parse()?),
            "--limit" => opts.limit = Some(value()?.parse()?),
            "--exclude-nluk-tokens" => opts.nluk = Some(PathBuf::from(value()?)),
            "--population" => opts.population = Some(PathBuf::from(value()?)),
            "--read-model" => opts.read_model = Some(PathBuf::from(value()?)),
            "--help" | "-h" => {
                println!("{USAGE}");
                return Ok(());
            }
            _ => opts.images.as_mut().ok_or(USAGE)?.set(&flag, value()?)?,
        }
    }
    let out = out.ok_or(USAGE)?;
    let count = generate(&out, &config, texts.as_deref(), tiny, opts)?;
    println!("{count} samples in {}", out.display());
    Ok(())
}

pub(crate) fn embedded_list(path: &str) -> std::io::Result<String> {
    let content = match path {
        "texts/fr-words.txt" => include_str!("../../../data/texts/fr-words.txt"),
        "texts/fr-lines.txt" => include_str!("../../../data/texts/fr-lines.txt"),
        "texts/en-words.txt" => include_str!("../../../data/texts/en-words.txt"),
        "texts/en-lines.txt" => include_str!("../../../data/texts/en-lines.txt"),
        _ => return Err(std::io::ErrorKind::NotFound.into()),
    };
    Ok(content.to_owned())
}

/// Engine revision pinned in the workspace manifest.
fn engine_commit() -> Result<String> {
    let workspace: toml::Table = toml::from_str(include_str!("../../../Cargo.toml"))?;
    Ok(
        workspace["workspace"]["dependencies"]["inkcommons-cursive"]["rev"]
            .as_str()
            .ok_or("missing engine rev")?
            .to_owned(),
    )
}

fn sha256(input: &str) -> String {
    hex::encode(Sha256::digest(input.as_bytes()))
}

// Every derivative of a base hand stays in the same split, across languages
// and writer seeds. The split RNG is independent of the corpus seed.
fn assignments(split_seed: u64) -> Vec<(FrenchHand, usize)> {
    let mut hands = FrenchHand::ALL;
    Rng::with_seed(split_seed).shuffle(&mut hands);
    hands
        .into_iter()
        .enumerate()
        .map(|(i, hand)| {
            let split = match i {
                0..=7 => 0, // train
                8 => 1,     // valid
                _ => 2,     // test
            };
            (hand, split)
        })
        .collect()
}

struct Bucket {
    count: usize,
    index: BufWriter<File>,
}

fn generate(
    out: &Path,
    config: &str,
    register: Option<&Path>,
    tiny: bool,
    opts: Options,
) -> Result<usize> {
    let mut cfg: Config = toml::from_str(config)?;
    cfg.validate()?;
    if let Some(seed) = opts.seed {
        cfg.seed = seed;
    }
    if opts.images.is_some() {
        // Rotate the whole sheet, keeping each baseline on its ruling.
        cfg.word_probability = 0.;
        cfg.augmentation.rotation_deg = [0.; 2];
    }
    let nluk = opts.nluk.as_deref();
    let count = opts.limit.unwrap_or(cfg.samples).min(cfg.samples);
    if count == 0 {
        return Err("limit must be positive".into());
    }
    let input;
    let (texts, lists) = if let Some(path) = register {
        input = fs::read_to_string(path)?;
        (
            input.as_str(),
            texts::check_in(&input, path.parent().ok_or(USAGE)?),
        )
    } else if tiny {
        (RECIPE, texts::check(RECIPE))
    } else {
        (TEXTS, texts::check_with(TEXTS, embedded_list))
    };
    let mut lists = lists.map_err(|e| e.join("\n"))?;
    if let Some(path) = nluk {
        texts::exclude_nluk_tokens(&mut lists, &fs::read_to_string(path)?)?;
    }
    let held_out_removed = training_pools(&mut lists)?;
    let population = match &opts.population {
        Some(path) => Some(population::Population::read(&fs::read(path)?)?),
        None => None,
    };
    if cfg.style.as_ref().is_some_and(|s| s.needs_population()) && population.is_none() {
        return Err("this style source needs --population FILE".into());
    }
    if cfg.style.is_none() && population.is_some() {
        return Err("--population needs a [style] section".into());
    }
    // The model that reads every sample back for the coherence checks.
    let reader = match (&cfg.coherence, &opts.read_model) {
        (Some(_), Some(dir)) => {
            let weights = fs::read(dir.join("model.safetensors"))?;
            let model = inkcommons_recognizer::CtcRecognizer::from_bytes(
                &weights,
                &fs::read(dir.join("model.alphabet.txt"))?,
            )?;
            Some((model, hex::encode(Sha256::digest(&weights))))
        }
        (Some(_), None) => return Err("a [coherence] section needs --read-model DIR".into()),
        (None, Some(_)) => return Err("--read-model needs a [coherence] section".into()),
        (None, None) => None,
    };
    let options = inkcommons_recognizer::Options::default();
    let read = |ink: &inkcommons_recognizer::Ink| {
        reader
            .as_ref()
            .and_then(|(m, _)| m.recognize_greedy(ink, &options).ok())
            .and_then(|r| r.candidates.first().map(|c| c.text.clone()))
            .unwrap_or_default()
    };
    let checker = cfg.coherence.as_ref().map(|thresholds| Checker {
        thresholds,
        read: &read,
    });
    let mut tally = coherence::Tally::default();
    // A capital first letter may only use capitals the register already has.
    let capitals: BTreeSet<char> = lists
        .source
        .iter()
        .flat_map(|s| s.splits())
        .flat_map(|(_, p)| p.words.iter().chain(&p.lines))
        .flat_map(|t| t.chars())
        .filter(|c| c.is_uppercase())
        .collect();
    let engine = engine_commit()?;
    let mut rng = Rng::with_seed(cfg.seed);
    let mut image_rng = Rng::with_seed(!cfg.seed);
    let mut block = Vec::new();
    let mut split_hands = BTreeMap::new();
    for (hand, split) in assignments(cfg.split_seed) {
        for source in &lists.source {
            block.push((hand, split, source));
            split_hands.insert(hand.name(), source.splits()[split].0);
        }
    }
    // Reserve the directory before writing. Never merge with stale shards.
    if let Some(parent) = out.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::create_dir(out).map_err(|e| format!("{}: {e}", out.display()))?;
    let mut buckets = BTreeMap::new();
    for id in 0..count {
        if id % block.len() == 0 {
            rng.shuffle(&mut block);
        }
        let (hand, split, source) = block[id % block.len()];
        let register = Register {
            source,
            tiny,
            capitals: &capitals,
            style: cfg.style.as_ref(),
            population: population.as_ref(),
            check: checker.as_ref(),
        };
        let group = format!("{}/{}", source.splits()[split].0, source.language);
        let bucket = match buckets.entry(group.clone()) {
            std::collections::btree_map::Entry::Occupied(e) => e.into_mut(),
            std::collections::btree_map::Entry::Vacant(e) => {
                let dir = out.join(&group);
                fs::create_dir_all(&dir)?;
                e.insert(Bucket {
                    count: 0,
                    index: BufWriter::new(File::create(dir.join("index.jsonl"))?),
                })
            }
        };
        let shard = bucket.count / cfg.shard_size;
        let dir = format!("{group}/{shard:05}");
        if bucket.count % cfg.shard_size == 0 {
            fs::create_dir(out.join(&dir))?;
        }
        let stem = format!("{dir}/{id:08}");
        let first = sample(&cfg, hand, split, &register, &mut rng, None)?;
        let mut row = if let Some(images) = &opts.images {
            // Independent stream keeps the first line and split assignment
            // identical when changing page length or capture parameters.
            let page_seed = image_rng.u64(..);
            let mut extra = Rng::with_seed(page_seed);
            let mut lines = vec![first.xml];
            for _ in 1..images.lines {
                lines.push(
                    sample(
                        &cfg,
                        hand,
                        split,
                        &register,
                        &mut extra,
                        Some(first.writer_seed),
                    )?
                    .xml,
                );
            }
            let mut record = images.write(out, &stem, image_rng.u64(..), &lines)?;
            record["page_seed"] = json!(page_seed);
            record
        } else {
            let path = format!("{stem}.inkml");
            fs::write(out.join(&path), first.xml)?;
            json!({"path": path, "unit": first.unit, "reference_version": 1})
        };
        row["id"] = json!(id);
        row["hand"] = json!(hand.name());
        row["writer"] = json!(first.writer);
        if let Some(variants) = &first.variants {
            row["variants"] = json!(variants);
        }
        if let Some(outcome) = &first.outcome {
            tally.add(outcome);
        }
        writeln!(bucket.index, "{row}")?;
        bucket.count += 1;
    }
    let mut counts = BTreeMap::new();
    for (group, mut bucket) in buckets {
        bucket.index.flush()?;
        counts.insert(group, bucket.count);
    }
    let mut manifest = json!({
        "version": 1, "generator": env!("CARGO_PKG_VERSION"), "engine_commit": engine,
        "config_sha256": sha256(config), "texts_sha256": sha256(texts), "tiny": tiny,
        "config": cfg, "samples": count, "counts": counts, "hands": split_hands,
        "books": if tiny { &[][..] } else { lists.book.as_slice() },
        "split_algorithm": "fastrand shuffle FrenchHand::ALL with split_seed, 8/1/1 train/valid/test",
        "sources": lists.source.iter().map(|s| json!({"id": s.id, "language": s.language,
            "url": s.url, "licence": s.licence, "licence_url": s.licence_url, "checked": s.checked})).collect::<Vec<_>>(),
    });
    manifest["held_out_removed"] = json!(held_out_removed);
    if let Some(style) = &cfg.style {
        manifest["style"] = json!({
            "sampler": "crates/synth/src/style.rs", "source": style.source,
            "population_sha256": population.as_ref().map(|p| &p.sha256),
            "writer": "a fresh writer per word or line (per page for images), drawn from the sample seed",
        });
    }
    if let (Some(t), Some((_, sha))) = (&cfg.coherence, &reader) {
        manifest["coherence"] = tally.record(t, sha);
    }
    if let Some(path) = nluk {
        manifest["exclude_nluk_tokens"] = json!({"path": path, "sha256": texts::NLUK_SHA256});
    }
    if let Some(images) = opts.images {
        let records: Vec<_> = counts
            .keys()
            .map(|group| format!("{group}/index.jsonl"))
            .collect();
        manifest["images"] = json!({"format": "inksynth-regions-0", "options": images,
            "records": records,
            "cargo_lock_sha256": sha256(include_str!("../../../Cargo.lock"))});
    }
    fs::write(out.join("LICENSE"), include_str!("../../../LICENSE"))?;
    fs::write(
        out.join("manifest.json"),
        serde_json::to_string_pretty(&manifest)?,
    )?;
    Ok(count)
}

/// Leave the texts of held-out test and dev prompts out of the training
/// pools, as drawn (`inkcommons_eval::heldout`). The registered lists and
/// their other splits stay byte-identical. Returns the number removed.
fn training_pools(lists: &mut texts::Texts) -> Result<usize> {
    let removed = inkcommons_eval::heldout::remove_from_training(lists);
    if lists
        .source
        .iter()
        .any(|s| s.train.words.is_empty() || s.train.lines.is_empty())
    {
        return Err("empty training pool after removing held-out texts".into());
    }
    Ok(removed)
}

struct Sample {
    xml: String,
    writer: String,
    writer_seed: u64,
    unit: &'static str,
    variants: Option<Vec<&'static str>>,
    /// Coherence checks, when the configuration has a [coherence] section.
    outcome: Option<coherence::Outcome>,
}

/// Prompt source of a sample, and the capitals its register already has.
struct Register<'a> {
    source: &'a Source,
    tiny: bool,
    capitals: &'a BTreeSet<char>,
    style: Option<&'a style::StyleConfig>,
    population: Option<&'a population::Population>,
    check: Option<&'a Checker<'a>>,
}

/// Coherence checks of a corpus: thresholds and the model that reads back.
struct Checker<'a> {
    thresholds: &'a coherence::Thresholds,
    read: &'a dyn Fn(&inkcommons_recognizer::Ink) -> String,
}

/// Seed of attempt `k` of a sample, from its first seed (k = 0 keeps it).
fn attempt_seed(seed: u64, k: usize) -> u64 {
    if k == 0 {
        seed
    } else {
        let mut rng = Rng::with_seed(seed ^ (k as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15));
        rng.u64(..)
    }
}

/// The draws of a sample from the corpus stream, made once whatever the
/// number of attempts, so a corpus has the prompts of earlier versions.
struct Drawn<'a> {
    unit: &'static str,
    text: &'a str,
    writer_seed: u64,
    aug_seed: u64,
}

fn sample(
    cfg: &Config,
    hand: FrenchHand,
    split: usize,
    register: &Register,
    rng: &mut Rng,
    same_writer: Option<u64>,
) -> Result<Sample> {
    let (_, pool) = register.source.splits()[split];
    let (unit, prompts) = if rng.f64() < cfg.word_probability {
        ("word", &pool.words)
    } else {
        ("line", &pool.lines)
    };
    let text = if register.tiny {
        &prompts[0]
    } else {
        rng.choice(prompts).unwrap()
    };
    // Give each hand a separate, reproducible pool of parameter seeds.
    let mut pool_rng = Rng::with_seed(cfg.seed.wrapping_add(hand as u64));
    let writer_seed = same_writer.unwrap_or_else(|| {
        pool_rng
            .u64(..)
            .wrapping_add(rng.u64(0..cfg.writers_per_hand as u64))
    });
    let seed = rng.u64(..);
    // A styled writer is fresh per sample (its seed derived from the layout
    // seed) or shared by a page. Drawing it takes nothing from `rng`, so a
    // styled corpus has the prompts of the unstyled corpus of the same seed.
    let style_seed = same_writer.unwrap_or(seed.rotate_left(29) ^ 0x7374_796c_6564);
    // Layout does not draw from `rng`, so drawing this seed now keeps every
    // corpus identical to earlier generator versions.
    let aug_seed = rng.u64(..);
    let drawn = Drawn {
        unit,
        text,
        writer_seed,
        aug_seed,
    };
    let Some(check) = register.check else {
        let styled = register
            .style
            .map(|s| style::draw(s, register.population, style_seed));
        return Ok(attempt(cfg, hand, register, &drawn, seed, styled)?.0);
    };
    // Draw again (new layout seed, new styled writer) until the sample is
    // coherent; after the last attempt a styled sample falls back to a
    // school hand with the neutral profile, an unstyled one to its first
    // attempt. The first attempt is the sample of an unchecked corpus.
    let t = check.thresholds;
    let mut outcome = coherence::Outcome::default();
    for k in 0..=t.max_attempts {
        let last = k == t.max_attempts;
        let seed_k = attempt_seed(
            seed,
            if last && register.style.is_none() {
                0
            } else {
                k
            },
        );
        let styled = register.style.map(|s| {
            if last {
                style::school(attempt_seed(style_seed, k))
            } else {
                style::draw(s, register.population, attempt_seed(style_seed, k))
            }
        });
        let (mut s, laid, ink, text) =
            attempt(cfg, hand, register, &drawn, seed_k, styled.clone())?;
        let neutral = styled.as_ref().map(|w| {
            (
                w.layout_neutral(&text, seed_k).unwrap_or_default(),
                w.stretch(),
            )
        });
        let mut m = coherence::measure(
            &text,
            &laid,
            neutral.as_ref().map(|(p, s)| (p.as_slice(), *s)),
        );
        m.read_cer = Some(coherence::cer(&text, &(check.read)(&ink)));
        let failed = m.failed(t);
        if failed.is_empty() || last {
            outcome.fallback = last;
            outcome.measures = m;
            let record = outcome.record();
            s.xml = profile::update(&s.xml, |p| {
                let mut source: serde_json::Value =
                    serde_json::from_str(p.source.as_deref().unwrap_or("{}")).unwrap_or_default();
                source["coherence"] = record;
                p.source = Some(source.to_string());
            })?;
            s.outcome = Some(outcome);
            return Ok(s);
        }
        outcome.rejected.push(failed);
    }
    unreachable!("the last attempt always returns")
}

/// One attempt at a sample: its InkML, the laid-out points (letter indices
/// exact, before augmentation), the final ink and the text written.
fn attempt(
    cfg: &Config,
    hand: FrenchHand,
    register: &Register,
    drawn: &Drawn,
    seed: u64,
    styled: Option<style::StyledWriter>,
) -> Result<(
    Sample,
    Vec<inkcommons_cursive::PenPoint>,
    inkcommons_recognizer::Ink,
    String,
)> {
    let Register {
        source, capitals, ..
    } = *register;
    let Drawn {
        unit,
        text,
        writer_seed,
        aug_seed,
    } = *drawn;
    let (writer_seed, writer_id) = match &styled {
        Some(w) => (
            w.seed,
            format!(
                "{}-{}",
                w.record["sampler"].as_str().unwrap_or("styled"),
                w.seed
            ),
        ),
        None => (writer_seed, format!("{}-{writer_seed}", hand.name())),
    };
    let writer = cfg.writer(writer_seed);
    let (style, width) = match (&styled, &cfg.tablet) {
        (Some(w), _) => (w.french, 1.0),
        (None, Some(t)) => augment::style(t, writer_seed),
        (None, None) => (FrenchStyle::default(), 1.0),
    };
    let mut plan = cfg.robustness.as_ref().map(|r| r.plan(aug_seed));
    let mut delayed = cfg.delayed.as_ref().map(|d| d.plan(aug_seed));
    let shapes = delayed.as_ref().and_then(|d| d.features);
    let pen = writer.pen(hand);
    let layout = |text: &str, print: bool| {
        let spelling = numeric::pen_text(&source.id, text, seed);
        let text = spelling.as_ref();
        if let Some(w) = &styled {
            w.layout(text, seed)
        } else if print {
            layout_school_with_options(text, seed, &pen, &style, &robust::print_features())
        } else if let Some(features) = &shapes {
            layout_school_with_options(text, seed, &pen, &style, features)
                .or_else(|_| layout_french_hand(text, seed, &pen, &style, hand))
        } else {
            layout_french_hand(text, seed, &pen, &style, hand)
        }
    };
    let print = plan.as_ref().is_some_and(|p| p.print);
    let mut text = text.to_owned();
    let mut points = None;
    if let Some(plan) = plan.as_mut() {
        let capital = plan.text(&text, capitals);
        // A capital the hand cannot write leaves the prompt unchanged.
        match layout(&capital, print) {
            Ok(p) if plan.capital => {
                text = capital;
                points = Some(p);
            }
            _ => plan.capital = false,
        }
    }
    let text = text.as_str();
    let mut points = match points {
        Some(p) => p,
        None => layout(text, print).map_err(|e| format!("{text:?}: {e:?}"))?,
    };
    let laid = points.clone();
    if let (Some(plan), Some(d)) = (delayed.as_mut(), &cfg.delayed) {
        if print {
            plan.features = None; // print-like letters take precedence
        }
        points = plan.apply(text, points, d);
    }
    if let (Some(plan), Some(r)) = (plan.as_mut(), &cfg.robustness) {
        points = plan.lift(points, r);
    }
    let mut noise = Rng::with_seed(aug_seed);
    let aug = cfg.augmentation(&mut noise);
    let elastic = cfg
        .tablet
        .as_ref()
        .map(|t| augment::deform(&mut points, width, t, &mut noise));
    let mut points = augment::augment(points, writer.size, &aug, &mut noise);
    if let Some(t) = &cfg.tablet {
        augment::clock(&mut points, aug.rate_hz, t, &mut noise);
    }
    if let Some(plan) = plan.as_mut() {
        points = plan.capture(points);
    }
    let (ink, _) = inkcommons_graphometry::engine::ink_of(&points, 1.0);
    let xml = export_inkml(text, &points, hand.name(), seed, &source.language)
        .map_err(|e| format!("{text:?}: {e:?}"))?;
    // The profile API validates the engine's spans and changes provenance
    // only. It never re-encodes the trace data.
    let xml = profile::update(&xml, |p| {
        let mut source = json!({
            "engine": p.source, "text_source": source.id, "unit": unit,
            "writer": writer_id, "writer_seed": writer_seed, "parameters": writer,
            "augmentation_seed": aug_seed, "augmentation": aug
        });
        if let Some(elastic) = elastic {
            source["tablet"] = json!({
                "width": width, "elastic": elastic, "defer_marks": style.defer_marks,
                "lift_before_rounds": style.lift_before_rounds
            });
        }
        if let Some(plan) = &plan {
            source["robustness"] = plan.record(aug_seed);
        }
        if let Some(d) = &delayed {
            source["delayed"] = d.record();
        }
        if let Some(w) = &styled {
            source["style"] = w.record.clone();
        }
        p.source = Some(source.to_string());
    })?;
    let sample = Sample {
        xml,
        writer: writer_id,
        writer_seed,
        unit,
        variants: match (&plan, &delayed) {
            (None, None) => None,
            (p, d) => Some(
                p.iter()
                    .flat_map(|p| p.variants())
                    .chain(d.iter().flat_map(|d| d.variants()))
                    .collect(),
            ),
        },
        outcome: None,
    };
    Ok((sample, laid, ink, text.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use inkcommons_eval::heldout;

    /// Every prose register a corpus may be drawn from: the embedded default
    /// and the committed `data/texts*.toml` registers.
    fn registers() -> Vec<(String, texts::Texts)> {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let mut out = vec![(
            "embedded data/texts.toml".to_string(),
            texts::check_with(TEXTS, embedded_list).unwrap(),
        )];
        let mut paths: Vec<_> = fs::read_dir(&data)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| {
                let name = p.file_name().unwrap().to_string_lossy();
                name.starts_with("texts") && name.ends_with(".toml")
            })
            .collect();
        paths.sort();
        for path in paths {
            let lists = texts::check_in(&fs::read_to_string(&path).unwrap(), &data)
                .unwrap_or_else(|e| panic!("{}: {}", path.display(), e.join("\n")));
            out.push((path.display().to_string(), lists));
        }
        out
    }

    #[test]
    fn no_held_out_prompt_text_is_drawn_for_training() {
        let mut total = 0;
        for (name, mut lists) in registers() {
            let removed = training_pools(&mut lists).unwrap();
            total += removed;
            for source in &lists.source {
                for text in source.train.words.iter().chain(&source.train.lines) {
                    // The place names the list and prompt id, never the text.
                    if let Some(place) = heldout::place(text) {
                        panic!(
                            "{name}/{}: a training prompt is the text of {place}",
                            source.id
                        );
                    }
                }
            }
        }
        // The default French word pool held five held-out single words.
        assert!(total >= 5, "{total}");
    }

    #[test]
    fn held_out_removal_keeps_the_other_splits() {
        let mut lists = texts::check_with(TEXTS, embedded_list).unwrap();
        let before: Vec<_> = lists
            .source
            .iter()
            .map(|s| {
                (
                    s.train.words.len(),
                    s.valid.words.clone(),
                    s.test.words.clone(),
                )
            })
            .collect();
        let removed = training_pools(&mut lists).unwrap();
        let held_in_train: usize = before.iter().map(|b| b.0).sum::<usize>()
            - lists
                .source
                .iter()
                .map(|s| s.train.words.len())
                .sum::<usize>();
        assert!(held_in_train <= removed && removed > 0);
        for (s, (_, valid, test)) in lists.source.iter().zip(before) {
            assert_eq!(s.valid.words, valid);
            assert_eq!(s.test.words, test);
        }
    }

    /// The M2.12 random-prior configuration and its thresholds.
    fn checked_config() -> (Config, coherence::Thresholds) {
        let cfg: Config =
            toml::from_str(include_str!("../../../data/synth/m212/random.toml")).unwrap();
        cfg.validate().unwrap();
        let t = cfg.coherence.clone().unwrap();
        (cfg, t)
    }

    #[test]
    fn incoherent_samples_are_drawn_again_then_fall_back_to_a_school_hand() {
        let (cfg, t) = checked_config();
        let lists = texts::check_with(TEXTS, embedded_list).unwrap();
        let capitals = BTreeSet::new();
        // Reads nothing: a read-back CER of 1, every attempt fails.
        let blind = |_: &inkcommons_recognizer::Ink| String::new();
        let checker = Checker {
            thresholds: &t,
            read: &blind,
        };
        let register = Register {
            source: &lists.source[0],
            tiny: false,
            capitals: &capitals,
            style: cfg.style.as_ref(),
            population: None,
            check: Some(&checker),
        };
        let hand = FrenchHand::Traditionnelle;
        let (mut a, mut b) = (Rng::with_seed(3), Rng::with_seed(3));
        let s = sample(&cfg, hand, 0, &register, &mut a, None).unwrap();
        let o = s.outcome.as_ref().unwrap();
        assert_eq!(o.rejected.len(), t.max_attempts);
        assert!(o.rejected.iter().all(|f| f.contains(&"read_cer")));
        assert!(o.fallback);
        let (_, p) = profile::read(&s.xml).unwrap();
        let meta: serde_json::Value = serde_json::from_str(&p.source.unwrap()).unwrap();
        assert_eq!(meta["style"]["sampler"], "school");
        assert_eq!(meta["coherence"]["attempts"], t.max_attempts + 1);
        // Same prompt and the same draws from the corpus stream as without
        // checks, so every pool keeps its pairing with the control.
        let plain = Register {
            check: None,
            ..register
        };
        let u = sample(&cfg, hand, 0, &plain, &mut b, None).unwrap();
        assert_eq!(
            profile::read(&u.xml).unwrap().1.truth,
            profile::read(&s.xml).unwrap().1.truth
        );
        assert_eq!(a.u64(..), b.u64(..));
    }

    #[test]
    fn a_coherent_sample_is_the_unchecked_one() {
        let (cfg, mut t) = checked_config();
        t.max_read_cer = 1.0;
        let lists = texts::check_with(TEXTS, embedded_list).unwrap();
        let capitals = BTreeSet::new();
        let blind = |_: &inkcommons_recognizer::Ink| String::new();
        let checker = Checker {
            thresholds: &t,
            read: &blind,
        };
        let register = Register {
            source: &lists.source[0],
            tiny: false,
            capitals: &capitals,
            style: cfg.style.as_ref(),
            population: None,
            check: Some(&checker),
        };
        let plain = Register {
            check: None,
            ..register
        };
        let mut tally = coherence::Tally::default();
        for seed in 0..20 {
            let hand = FrenchHand::Traditionnelle;
            let s = sample(&cfg, hand, 0, &register, &mut Rng::with_seed(seed), None).unwrap();
            let u = sample(&cfg, hand, 0, &plain, &mut Rng::with_seed(seed), None).unwrap();
            let o = s.outcome.as_ref().unwrap();
            tally.add(o);
            if o.rejected.is_empty() {
                assert_eq!(s.writer, u.writer, "seed {seed}");
                let (_, p) = profile::read(&s.xml).unwrap();
                let meta: serde_json::Value = serde_json::from_str(&p.source.unwrap()).unwrap();
                assert_eq!(meta["coherence"]["attempts"], 1);
            }
        }
        let record = tally.record(&t, "model");
        assert_eq!(record["samples"], 20);
        assert!(
            record["rejection_rate"].as_f64().unwrap() <= 0.2,
            "{record}"
        );
    }
}
