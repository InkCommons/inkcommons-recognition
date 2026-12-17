//! Generate local, labelled synthetic InkML without reading any handwriting.
mod augment;
mod config;
mod prompts;

use config::Config;
use fastrand::Rng;
use inkcommons_cursive::{export_inkml, layout_french_hand, FrenchHand, FrenchStyle};
use inkcommons_eval::texts::{self, Source};
use inkcommons_inkml::profile;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const DEFAULT: &str = include_str!("../../../data/synth/default.toml");
const TEXTS: &str = include_str!("../../../data/texts.toml");
const RECIPE: &str = include_str!("../../../data/synth/recipe.toml");
const USAGE: &str = "inksynth --out data/generated/<name> [--config FILE] [--texts FILE | --tiny] [--seed N] [--limit N] [--exclude-nluk-tokens FILE]
inksynth build-texts --raw DIR --recipe FILE --out FILE [--config FILE]";

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1).peekable();
    if args.peek().map(String::as_str) == Some("build-texts") {
        return prompts::build(args.skip(1));
    }
    let (mut out, mut seed, mut limit) = (None, None, None);
    let mut nluk = None;
    let (mut config, mut texts, mut tiny) = (DEFAULT.to_owned(), None, false);
    while let Some(flag) = args.next() {
        let mut value = || args.next().ok_or(USAGE);
        match flag.as_str() {
            "--out" => out = Some(PathBuf::from(value()?)),
            "--config" => config = fs::read_to_string(value()?)?,
            "--texts" if !tiny => texts = Some(PathBuf::from(value()?)),
            "--tiny" if texts.is_none() => tiny = true,
            "--seed" => seed = Some(value()?.parse()?),
            "--limit" => limit = Some(value()?.parse()?),
            "--exclude-nluk-tokens" => nluk = Some(PathBuf::from(value()?)),
            "--help" | "-h" => {
                println!("{USAGE}");
                return Ok(());
            }
            _ => return Err(USAGE.into()),
        }
    }
    let out = out.ok_or(USAGE)?;
    let count = generate(
        &out,
        &config,
        texts.as_deref(),
        tiny,
        seed,
        limit,
        nluk.as_deref(),
    )?;
    println!("{count} samples in {}", out.display());
    Ok(())
}

fn embedded_list(path: &str) -> std::io::Result<String> {
    let content = match path {
        "texts/fr-words.txt" => include_str!("../../../data/texts/fr-words.txt"),
        "texts/fr-lines.txt" => include_str!("../../../data/texts/fr-lines.txt"),
        "texts/en-words.txt" => include_str!("../../../data/texts/en-words.txt"),
        "texts/en-lines.txt" => include_str!("../../../data/texts/en-lines.txt"),
        _ => return Err(std::io::ErrorKind::NotFound.into()),
    };
    Ok(content.to_owned())
}

fn sha256(input: &str) -> String {
    format!("{:x}", Sha256::digest(input.as_bytes()))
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
    seed: Option<u64>,
    limit: Option<usize>,
    nluk: Option<&Path>,
) -> Result<usize> {
    let mut cfg: Config = toml::from_str(config)?;
    cfg.validate()?;
    if let Some(seed) = seed {
        cfg.seed = seed;
    }
    let count = limit.unwrap_or(cfg.samples).min(cfg.samples);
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
    let workspace: toml::Table = toml::from_str(include_str!("../../../Cargo.toml"))?;
    let engine = workspace["workspace"]["dependencies"]["inkcommons-cursive"]["rev"]
        .as_str()
        .unwrap();
    let mut rng = Rng::with_seed(cfg.seed);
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
        let path = format!("{dir}/{id:08}.inkml");
        let (xml, writer, unit) = sample(&cfg, hand, split, source, tiny, &mut rng)?;
        fs::write(out.join(&path), xml)?;
        let row = json!({"id": id, "path": path, "writer": writer, "hand": hand.name(),
                         "unit": unit, "reference_version": 1});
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
    if let Some(path) = nluk {
        manifest["exclude_nluk_tokens"] = json!({"path": path, "sha256": texts::NLUK_SHA256});
    }
    fs::write(out.join("LICENSE"), include_str!("../../../LICENSE"))?;
    fs::write(
        out.join("manifest.json"),
        serde_json::to_string_pretty(&manifest)?,
    )?;
    Ok(count)
}

fn sample(
    cfg: &Config,
    hand: FrenchHand,
    split: usize,
    source: &Source,
    tiny: bool,
    rng: &mut Rng,
) -> Result<(String, String, &'static str)> {
    let (_, pool) = source.splits()[split];
    let (unit, prompts) = if rng.f64() < cfg.word_probability {
        ("word", &pool.words)
    } else {
        ("line", &pool.lines)
    };
    let text = if tiny {
        &prompts[0]
    } else {
        rng.choice(prompts).unwrap()
    };
    // Give each hand a separate, reproducible pool of parameter seeds.
    let mut pool_rng = Rng::with_seed(cfg.seed.wrapping_add(hand as u64));
    let writer_seed = pool_rng
        .u64(..)
        .wrapping_add(rng.u64(0..cfg.writers_per_hand as u64));
    let writer_id = format!("{}-{writer_seed}", hand.name());
    let writer = cfg.writer(writer_seed);
    let seed = rng.u64(..);
    let (style, width) = cfg
        .tablet
        .as_ref()
        .map(|t| augment::style(t, writer_seed))
        .unwrap_or((FrenchStyle::default(), 1.0));
    let mut points = layout_french_hand(text, seed, &writer.pen(hand), &style, hand)
        .map_err(|e| format!("{text:?}: {e:?}"))?;
    let aug_seed = rng.u64(..);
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
        p.source = Some(source.to_string());
    })?;
    Ok((xml, writer_id, unit))
}
