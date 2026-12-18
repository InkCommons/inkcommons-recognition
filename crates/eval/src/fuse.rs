//! M7.7: online + offline fusion over the union of both N-best lists.
//!
//! ```text
//! inkrec fuse online.safetensors offline.safetensors corpus split|refs.tsv out \
//!     --n N --lm DIR [--letter-order] [--language LANG] [--limit K] [--png K]
//! inkrec fuse-score out [--lambda L] [--lm-weight W] [--word-bonus B] [--char-bonus C] [--hyps DIR]
//! inkrec fuse-grid DIR:GROUP=WEIGHT... --lambdas L,L,... --lm-weights W,W,...
//! inkrec render-calibrate corpus split
//! ```
//!
//! `fuse` decodes each sample once with each model and stores every term of
//! every candidate, so that `fuse-score` and `fuse-grid` can change weights
//! without decoding again. The online reader reads the ink in the `strokes`
//! mark order. The offline reader reads the original ink rendered clean by
//! [render_ink]. Both use beam width N, N candidates and the same LM terms.
//! A corpus is a frozen inksynth or PluColl NLUK v1 split (as for `batch`).
//! With `refs.tsv`, `id.inkml` files next to it are read in `--language`.
use crate::truth_order::TruthOrder;
use crate::{lm, sha256, CliResult as Result};
use inkcommons_eval::metrics::{Tally, Variant};
use inkcommons_inkml::profile;
use inkcommons_recognizer::decode::{BeamOptions, LanguageModel, LanguageTerms};
use inkcommons_recognizer::fusion::{self, FusionWeights, Hypothesis, View};
use inkcommons_recognizer::marks::{delayed_marks, MarkOrder};
use inkcommons_recognizer::offline::{
    render_ink, vertical_spread, OfflineRecognizer, RenderOptions,
};
use inkcommons_recognizer::preprocess::preprocess;
use inkcommons_recognizer::{CtcRecognizer, Ink};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Component, Path};
use std::time::Instant;

/// The M2.4d demo decoder: LM order four, weight 0.35, bonuses 1.5 and 1.0.
pub const DEMO: FusionWeights = FusionWeights {
    offline: 0.,
    lm_weight: 0.35,
    word_bonus: 1.5,
    char_bonus: 1.0,
};
const LM_ORDER: u8 = 4;

pub(crate) struct Sample {
    pub id: String,
    unit: String,
    pub truth: String,
    pub ink: Ink,
}

/// Group name, decoding language and samples.
pub(crate) type Groups = Vec<(String, String, Vec<Sample>)>;

/// Samples of one group, with the language used for decoding.
pub(crate) fn corpus_groups(
    corpus: &Path,
    split: &str,
    truth_order: Option<TruthOrder>,
) -> Result<(Groups, Value)> {
    let data = fs::read(corpus.join("manifest.json"))?;
    let manifest: Value = serde_json::from_slice(&data)?;
    if manifest["version"] != 1 || !matches!(split, "train" | "valid" | "test") {
        return Err("expected a v1 manifest and train, valid or test".into());
    }
    let nluk = manifest["converter"] == "inkcorpus";
    if nluk && manifest["config"]["y_axis"] != "up" {
        return Err("expected PluColl NLUK v1 with upward Y".into());
    }
    let languages: &[&str] = match (nluk, split) {
        (true, "test") => &["en", "nl"],
        (true, _) => &["en"],
        _ => &["fr", "en"],
    };
    let mut groups = Vec::new();
    for &lang in languages {
        let group = format!("{split}/{lang}");
        let index = fs::read_to_string(corpus.join(&group).join("index.jsonl"))?;
        if manifest["counts"][&group] != index.lines().count() || index.is_empty() {
            return Err(format!("incomplete index for {group}").into());
        }
        let mut samples = Vec::new();
        for line in index.lines() {
            let row: Value = serde_json::from_str(line)?;
            // An M7.3 image corpus keeps the source ink of each line.
            let rel = if manifest.get("images").is_some() {
                &row["lines"][0]["inkml"]
            } else {
                &row["path"]
            };
            let rel = rel.as_str().ok_or("missing path")?;
            let path = Path::new(rel);
            if !path.starts_with(&group)
                || !path.components().all(|c| matches!(c, Component::Normal(_)))
                || manifest["hands"][row["hand"].as_str().unwrap_or("")] != split
            {
                return Err(format!("invalid index entry {rel}").into());
            }
            let (mut doc, ann) = profile::read(&fs::read_to_string(corpus.join(path))?)?;
            if ann.language.as_deref() != Some(lang) {
                return Err(format!("language mismatch in {rel}").into());
            }
            let truth = ann.truth.ok_or("missing truth annotation")?;
            if let Some(kind) = truth_order {
                let order = kind
                    .order(&truth, &ann.truth_spans, &doc.ink)
                    .ok_or_else(|| format!("no truth spans for {kind:?} order in {rel}"))?;
                doc.ink = order.apply(&doc.ink);
            }
            if nluk {
                for p in doc.ink.strokes.iter_mut().flat_map(|s| &mut s.points) {
                    p.y = -p.y;
                }
            }
            samples.push(Sample {
                id: row["id"].to_string(),
                unit: row["unit"].as_str().unwrap_or("").into(),
                truth,
                ink: doc.ink,
            });
        }
        // The Dutch view tests the same English system out of domain.
        let decoder = if nluk { "en" } else { lang };
        groups.push((group, decoder.to_string(), samples));
    }
    let texts = if nluk
        || manifest["texts_sha256"]
            == json!(sha256(include_bytes!("../../../data/texts-special.toml")))
    {
        json!(sha256(include_bytes!("../../../data/texts.toml")))
    } else {
        manifest["texts_sha256"].clone()
    };
    Ok((
        groups,
        json!({"manifest_sha256": sha256(&data), "texts_sha256": texts}),
    ))
}

/// `id<TAB>truth` with `id.inkml` next to the table.
fn loose_group(refs: &Path, lang: &str) -> Result<(Groups, Value)> {
    let table = fs::read_to_string(refs)?;
    let dir = refs.parent().ok_or("refs.tsv without a directory")?;
    let mut samples = Vec::new();
    for line in table.lines().filter(|l| !l.is_empty()) {
        let (id, truth) = line.split_once('\t').ok_or("expected id<TAB>text")?;
        if id.is_empty() || id.contains(['/', '\\']) || id.starts_with('.') {
            return Err("invalid sample id".into());
        }
        let ink =
            inkcommons_inkml::read(&fs::read_to_string(dir.join(format!("{id}.inkml")))?)?.ink;
        samples.push(Sample {
            id: id.into(),
            unit: "word".into(),
            truth: truth.into(),
            ink,
        });
    }
    let texts = json!(sha256(include_bytes!("../../../data/texts.toml")));
    Ok((
        vec![(lang.to_string(), lang.to_string(), samples)],
        json!({"refs_sha256": sha256(table.as_bytes()), "texts_sha256": texts}),
    ))
}

pub fn run(
    online: &Path,
    offline: &Path,
    corpus: &Path,
    split: &str,
    out: &Path,
    flags: &[&str],
) -> Result<()> {
    let (mut n, mut lm_dir, mut letter, mut language, mut limit, mut png) =
        (0usize, None, false, None, usize::MAX, 0usize);
    let mut rest = flags;
    while let [flag, tail @ ..] = rest {
        rest = match (*flag, tail) {
            ("--n", [v, tail @ ..]) => {
                n = v.parse()?;
                tail
            }
            ("--lm", [v, tail @ ..]) => {
                lm_dir = Some(*v);
                tail
            }
            ("--letter-order", tail) => {
                letter = true;
                tail
            }
            ("--language", [v, tail @ ..]) => {
                language = Some(*v);
                tail
            }
            ("--limit", [v, tail @ ..]) => {
                limit = v.parse()?;
                tail
            }
            ("--png", [v, tail @ ..]) => {
                png = v.parse()?;
                tail
            }
            _ => return Err(format!("unexpected argument {flag}").into()),
        };
    }
    let lm_dir = lm_dir.ok_or("expected --lm DIR")?;
    if n == 0 {
        return Err("expected --n N with N >= 1".into());
    }
    let truth_order = letter.then_some(TruthOrder::Letter);
    let (groups, inputs) = if split.ends_with(".tsv") {
        if letter {
            return Err("--letter-order needs truth spans from a corpus".into());
        }
        loose_group(&corpus.join(split), language.ok_or("expected --language")?)?
    } else {
        corpus_groups(corpus, split, truth_order)?
    };

    let online_bytes = (
        fs::read(online)?,
        fs::read(online.with_extension("alphabet.txt"))?,
    );
    let offline_bytes = (
        fs::read(offline)?,
        fs::read(offline.with_extension("alphabet.txt"))?,
    );
    let online_model = CtcRecognizer::from_bytes(&online_bytes.0, &online_bytes.1)?;
    let offline_model = OfflineRecognizer::from_bytes(&offline_bytes.0, &offline_bytes.1)?;
    let config = online_model.feature_config();
    let render = RenderOptions::default();

    fs::create_dir_all(out.parent().unwrap_or(Path::new(".")))?;
    fs::create_dir(out)?;
    if png > 0 {
        fs::create_dir(out.join("png"))?;
    }
    let mut candidates = String::from(
        "group\tid\ttext\tonline_rank\toffline_rank\tonline\toffline\tlm\twords\tchars\n",
    );
    let mut refs = String::from("group\tid\tunit\ttruth\n");
    let mut timings =
        String::from("group\tid\tonline_ns\trender_ns\toffline_ns\toffline_beam_ns\tfuse_ns\twidth\theight\tscale\n");
    let mut resources = BTreeMap::new();
    let mut rendered = 0;
    for (group, decoder, samples) in groups {
        let (text, hash) = lm::resource(lm_dir, &decoder, Some(LM_ORDER), &inputs["texts_sha256"])?;
        resources.insert(decoder.clone(), hash);
        let lm = LanguageModel::from_bytes(text.as_bytes())?;
        let beam = BeamOptions {
            width: n,
            max_candidates: n,
            lm: Some(&lm),
            lm_order: LM_ORDER.into(),
            lm_weight: DEMO.lm_weight,
            word_bonus: DEMO.word_bonus,
            char_bonus: DEMO.char_bonus,
            ..Default::default()
        };
        for sample in samples.iter().take(limit) {
            let start = Instant::now();
            let order = delayed_marks(&sample.ink, MarkOrder::Strokes);
            let reordered;
            let source = if order.is_identity() {
                &sample.ink
            } else {
                reordered = order.apply(&sample.ink);
                &reordered
            };
            let features = preprocess(source, config)?;
            let on_lp = online_model.log_probs(&features.rows)?;
            let on_best = online_model.alphabet().n_best(&on_lp, beam)?;
            let online_ns = start.elapsed().as_nanos();

            let start = Instant::now();
            let raster = render_ink(&sample.ink, render)?;
            let render_ns = start.elapsed().as_nanos();
            let start = Instant::now();
            let off_lp = offline_model.log_probs(
                &raster.rgb,
                raster.width as usize,
                raster.height as usize,
            )?;
            let offline_ns = start.elapsed().as_nanos();
            let start = Instant::now();
            let off_best = offline_model.alphabet().n_best(&off_lp, beam)?;
            let offline_beam_ns = start.elapsed().as_nanos();

            let start = Instant::now();
            let texts = |l: Vec<(String, f64)>| l.into_iter().map(|(t, _)| t).collect::<Vec<_>>();
            let (on_texts, off_texts) = (texts(on_best), texts(off_best));
            let hyps = fusion::union(
                View {
                    alphabet: online_model.alphabet(),
                    log_probs: &on_lp,
                    n_best: &on_texts,
                },
                View {
                    alphabet: offline_model.alphabet(),
                    log_probs: &off_lp,
                    n_best: &off_texts,
                },
                Some(&lm),
                LM_ORDER.into(),
            )?;
            let fuse_ns = start.elapsed().as_nanos();

            for h in &hyps {
                let rank = |r: Option<usize>| r.map_or("-".to_string(), |r| r.to_string());
                writeln!(
                    candidates,
                    "{group}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                    sample.id,
                    h.text,
                    rank(h.online_rank),
                    rank(h.offline_rank),
                    h.online,
                    h.offline,
                    h.language.lm,
                    h.language.words,
                    h.language.chars
                )?;
            }
            writeln!(
                refs,
                "{group}\t{}\t{}\t{}",
                sample.id, sample.unit, sample.truth
            )?;
            writeln!(
                timings,
                "{group}\t{}\t{online_ns}\t{render_ns}\t{offline_ns}\t{offline_beam_ns}\t{fuse_ns}\t{}\t{}\t{}",
                sample.id, raster.width, raster.height, raster.scale
            )?;
            if rendered < png {
                rendered += 1;
                let name = format!("{}-{}.png", group.replace('/', "-"), sample.id);
                save_png(&out.join("png").join(name), &raster)?;
            }
        }
    }
    if candidates.contains(['\r']) || refs.lines().any(|l| l.split('\t').count() != 4) {
        return Err("tab or line break in a text".into());
    }
    fs::write(out.join("candidates.tsv"), candidates)?;
    fs::write(out.join("refs.tsv"), refs)?;
    fs::write(out.join("timings.tsv"), timings)?;
    let run = json!({
        "inkrec": env!("CARGO_PKG_VERSION"), "corpus": corpus, "split": split,
        "inputs": inputs, "n": n, "beam_width": n, "lm_order": LM_ORDER,
        "decoder": {"lm_weight": DEMO.lm_weight, "word_bonus": DEMO.word_bonus, "char_bonus": DEMO.char_bonus},
        "lm_sha256": resources, "online_mark_order": "strokes", "truth_order": letter.then_some("letter"),
        "online_sha256": sha256(&online_bytes.0), "online_alphabet_sha256": sha256(&online_bytes.1),
        "offline_sha256": sha256(&offline_bytes.0), "offline_alphabet_sha256": sha256(&offline_bytes.1),
        "render": {"spread_px": render.spread_px, "pen_width_px": render.pen_width_px},
        "limit": (limit != usize::MAX).then_some(limit),
    });
    fs::write(out.join("run.json"), serde_json::to_vec_pretty(&run)?)?;
    Ok(())
}

fn save_png(path: &Path, raster: &inkcommons_recognizer::offline::Raster) -> Result<()> {
    let mut encoder = png::Encoder::new(fs::File::create(path)?, raster.width, raster.height);
    encoder.set_color(png::ColorType::Rgb);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(&raster.rgb)?;
    writer.finish()?;
    Ok(())
}

/// Candidates and references of one `fuse` output, by group then sample.
pub struct Decoded {
    pub groups: BTreeMap<String, Vec<(String, String, Vec<Hypothesis>)>>,
}

pub fn load(dir: &Path) -> Result<Decoded> {
    let mut hyps: BTreeMap<(String, String), Vec<Hypothesis>> = BTreeMap::new();
    let table = fs::read_to_string(dir.join("candidates.tsv"))?;
    for line in table.lines().skip(1) {
        let f: Vec<&str> = line.split('\t').collect();
        let [group, id, text, on_rank, off_rank, on, off, lm, words, chars] = f[..] else {
            return Err(format!("bad candidate row: {line}").into());
        };
        let rank = |s: &str| -> Result<Option<usize>> {
            Ok(if s == "-" { None } else { Some(s.parse()?) })
        };
        hyps.entry((group.into(), id.into()))
            .or_default()
            .push(Hypothesis {
                text: text.into(),
                online_rank: rank(on_rank)?,
                offline_rank: rank(off_rank)?,
                online: on.parse()?,
                offline: off.parse()?,
                language: LanguageTerms {
                    lm: lm.parse()?,
                    words: words.parse()?,
                    chars: chars.parse()?,
                },
            });
    }
    let mut groups: BTreeMap<String, Vec<_>> = BTreeMap::new();
    for line in fs::read_to_string(dir.join("refs.tsv"))?.lines().skip(1) {
        let f: Vec<&str> = line.split('\t').collect();
        let [group, id, _unit, truth] = f[..] else {
            return Err(format!("bad reference row: {line}").into());
        };
        let list = hyps.remove(&(group.into(), id.into())).unwrap_or_default();
        groups
            .entry(group.into())
            .or_default()
            .push((id.to_string(), truth.to_string(), list));
    }
    if !hyps.is_empty() {
        return Err("candidates without a reference".into());
    }
    Ok(Decoded { groups })
}

fn exact(truth: &str, text: &str) -> bool {
    Variant::Strict.normalize(truth) == Variant::Strict.normalize(text)
}

/// Totals for one group under one ranking.
#[derive(Default, Clone, Copy)]
pub struct Summary {
    pub samples: usize,
    pub cer: Tally,
    pub wer: Tally,
    pub exact: usize,
    pub top4: usize,
}

/// The reading each system outputs for one sample, best first.
pub fn ranking(system: &str, hyps: &[Hypothesis], weights: FusionWeights) -> Vec<String> {
    let mut list: Vec<Hypothesis> = match system {
        "online" => hyps
            .iter()
            .filter(|h| h.online_rank.is_some())
            .cloned()
            .collect(),
        "offline" => hyps
            .iter()
            .filter(|h| h.offline_rank.is_some())
            .cloned()
            .collect(),
        _ => hyps.to_vec(),
    };
    match system {
        // The beam's own order, i.e. online terms only.
        "online" => list.sort_by_key(|h| h.online_rank),
        "offline" => list.sort_by_key(|h| h.offline_rank),
        _ => weights.rank(&mut list),
    }
    list.into_iter().map(|h| h.text).collect()
}

pub fn summarize(
    samples: &[(String, String, Vec<Hypothesis>)],
    system: &str,
    weights: FusionWeights,
) -> Summary {
    let mut s = Summary::default();
    for (_, truth, hyps) in samples {
        let ranked = ranking(system, hyps, weights);
        let best = ranked.first().map_or("", String::as_str);
        let (c, w) = Variant::Strict.score(truth, best);
        s.samples += 1;
        s.cer.add(c);
        s.wer.add(w);
        s.exact += usize::from(exact(truth, best));
        s.top4 += usize::from(ranked.iter().take(4).any(|t| exact(truth, t)));
    }
    s
}

fn weights_from<'a>(flags: &[&'a str]) -> Result<(FusionWeights, Option<&'a str>)> {
    let mut w = DEMO;
    let mut hyps = None;
    let mut rest = flags;
    while let [flag, value, tail @ ..] = rest {
        match *flag {
            "--lambda" => w.offline = value.parse()?,
            "--lm-weight" => w.lm_weight = value.parse()?,
            "--word-bonus" => w.word_bonus = value.parse()?,
            "--char-bonus" => w.char_bonus = value.parse()?,
            "--hyps" => hyps = Some(*value),
            _ => return Err(format!("unexpected argument {flag}").into()),
        }
        rest = tail;
    }
    if !rest.is_empty() {
        return Err("expected flag value pairs".into());
    }
    Ok((w, hyps))
}

/// Oracle, online, offline and fused scores per group.
pub fn score(dir: &Path, flags: &[&str]) -> Result<()> {
    let (weights, hyps_dir) = weights_from(flags)?;
    let decoded = load(dir)?;
    println!("group\tsystem\tsamples\tchar_errors\tchars\tcer\tword_errors\twords\twer\texact\ttop4\toracle");
    for (group, samples) in &decoded.groups {
        let oracle = |keep: &dyn Fn(&Hypothesis) -> bool| {
            samples
                .iter()
                .filter(|(_, truth, hyps)| hyps.iter().any(|h| keep(h) && exact(truth, &h.text)))
                .count()
        };
        let oracles = [
            ("online", oracle(&|h| h.online_rank.is_some())),
            ("offline", oracle(&|h| h.offline_rank.is_some())),
            ("fused", oracle(&|_| true)),
        ];
        for (system, in_list) in oracles {
            let s = summarize(samples, system, weights);
            println!(
                "{group}\t{system}\t{}\t{}\t{}\t{:.4}\t{}\t{}\t{:.4}\t{}\t{}\t{in_list}",
                s.samples,
                s.cer.errors,
                s.cer.reference,
                s.cer.rate(),
                s.wer.errors,
                s.wer.reference,
                s.wer.rate(),
                s.exact,
                s.top4
            );
            if let Some(out) = hyps_dir {
                let dir = Path::new(out).join(group).join(system);
                fs::create_dir_all(&dir)?;
                let (mut r, mut h) = (String::new(), String::new());
                for (id, truth, hyps) in samples {
                    let ranked = ranking(system, hyps, weights);
                    writeln!(r, "{id}\t{truth}")?;
                    writeln!(h, "{id}\t{}", ranked.first().map_or("", String::as_str))?;
                }
                fs::write(dir.join("refs.tsv"), r)?;
                fs::write(dir.join("hyps.tsv"), h)?;
            }
        }
    }
    println!("\ngroup\tcategory\tsamples\tonline_exact\tfused_exact\tfixed\tbroken\toffline_exact_where_online_wrong");
    for (group, samples) in &decoded.groups {
        for (category, keep) in CATEGORIES {
            let mut row = [0usize; 6];
            for (_, truth, hyps) in samples.iter().filter(|(_, t, _)| keep(t)) {
                let top = |system| {
                    ranking(system, hyps, weights)
                        .first()
                        .is_some_and(|t| exact(truth, t))
                };
                let (on, fu, off) = (top("online"), top("fused"), top("offline"));
                for (i, v) in [true, on, fu, !on && fu, on && !fu, !on && off]
                    .into_iter()
                    .enumerate()
                {
                    row[i] += usize::from(v);
                }
            }
            let [n, on, fu, fixed, broken, off] = row;
            println!("{group}\t{category}\t{n}\t{on}\t{fu}\t{fixed}\t{broken}\t{off}");
        }
    }
    Ok(())
}

type Category = (&'static str, fn(&str) -> bool);

/// Reference categories for the helps and hurts table. They overlap.
const CATEGORIES: [Category; 4] = [
    ("all", |_| true),
    ("capital", |t| t.chars().any(char::is_uppercase)),
    ("accent", |t| {
        t.chars().any(inkcommons_eval::marks::accented)
    }),
    ("plain", |t| {
        !t.chars()
            .any(|c| c.is_uppercase() || inkcommons_eval::marks::accented(c))
    }),
];

/// Weighted strict CER of the fused ranking over a fixed grid. The best
/// point has the lowest weighted CER. Ties go to the smaller λ, then to the
/// LM weight closest to the demo's 0.35, then to the smaller LM weight.
pub fn grid(flags: &[&str]) -> Result<()> {
    let mut views = Vec::new();
    let (mut lambdas, mut lm_weights) = (vec![], vec![]);
    let list =
        |v: &str| -> Result<Vec<f32>> { v.split(',').map(|x| Ok(x.parse::<f32>()?)).collect() };
    let mut rest = flags;
    while let [flag, tail @ ..] = rest {
        rest = match (*flag, tail) {
            ("--lambdas", [v, tail @ ..]) => {
                lambdas = list(v)?;
                tail
            }
            ("--lm-weights", [v, tail @ ..]) => {
                lm_weights = list(v)?;
                tail
            }
            (spec, tail) => {
                let (path, weight) = spec.rsplit_once('=').ok_or("expected DIR:GROUP=WEIGHT")?;
                let (dir, group) = path.rsplit_once(':').ok_or("expected DIR:GROUP=WEIGHT")?;
                let samples = load(Path::new(dir))?
                    .groups
                    .remove(group)
                    .ok_or_else(|| format!("no group {group} in {dir}"))?;
                views.push((path.to_string(), weight.parse::<f64>()?, samples));
                tail
            }
        };
    }
    if views.is_empty() || lambdas.is_empty() || lm_weights.is_empty() {
        return Err("expected views, --lambdas and --lm-weights".into());
    }
    let total: f64 = views.iter().map(|(_, w, _)| w).sum();
    print!("lambda\tlm_weight\tweighted_cer");
    for (name, _, _) in &views {
        print!("\t{name}");
    }
    println!();
    let mut best: Option<(f64, f32, f32)> = None;
    for &lambda in &lambdas {
        for &lm_weight in &lm_weights {
            let weights = FusionWeights {
                offline: lambda,
                lm_weight,
                ..DEMO
            };
            let mut weighted = 0.;
            let mut row = String::new();
            for (_, w, samples) in &views {
                let s = summarize(samples, "fused", weights);
                weighted += w / total * s.cer.rate();
                write!(row, "\t{:.4}", s.cer.rate())?;
            }
            println!("{lambda}\t{lm_weight}\t{weighted:.6}{row}");
            let key = |(c, l, w): (f64, f32, f32)| {
                ((c * 1e9).round() as i64, l, (w - DEMO.lm_weight).abs(), w)
            };
            let candidate = (weighted, lambda, lm_weight);
            if best.is_none_or(|b| {
                key(candidate).partial_cmp(&key(b)) == Some(std::cmp::Ordering::Less)
            }) {
                best = Some(candidate);
            }
        }
    }
    let (c, l, w) = best.unwrap();
    println!("selected\tlambda={l}\tlm_weight={w}\tweighted_cer={c:.6}");
    Ok(())
}

/// Median of `scale × spread` over an M7.3 line corpus: the spread in pixels
/// of the training renders, used as [RenderOptions::spread_px].
pub fn calibrate(corpus: &Path, split: &str) -> Result<()> {
    let mut values = Vec::new();
    for lang in ["fr", "en"] {
        let index = fs::read_to_string(corpus.join(split).join(lang).join("index.jsonl"))?;
        for line in index.lines() {
            let row: Value = serde_json::from_str(line)?;
            let scale = row["scale"].as_f64().ok_or("missing scale")?;
            let rel = row["lines"][0]["inkml"].as_str().ok_or("missing inkml")?;
            let rel = Path::new(rel);
            if !rel.components().all(|c| matches!(c, Component::Normal(_))) {
                return Err("invalid path".into());
            }
            let ink = inkcommons_inkml::read(&fs::read_to_string(corpus.join(rel))?)?.ink;
            let spread = vertical_spread(&ink).ok_or("empty ink")?;
            values.push(scale * f64::from(spread));
        }
    }
    values.sort_by(f64::total_cmp);
    let q = |p: f64| values[((values.len() - 1) as f64 * p).round() as usize];
    println!(
        "lines\t{}\nspread_px_p10\t{:.3}\nspread_px_median\t{:.3}\nspread_px_p90\t{:.3}",
        values.len(),
        q(0.1),
        q(0.5),
        q(0.9)
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn h(
        text: &str,
        on: Option<usize>,
        off: Option<usize>,
        online: f64,
        offline: f64,
    ) -> Hypothesis {
        Hypothesis {
            text: text.into(),
            online_rank: on,
            offline_rank: off,
            online,
            offline,
            language: LanguageTerms::default(),
        }
    }

    #[test]
    fn systems_rank_their_own_lists_and_fusion_ranks_the_union() {
        let hyps = vec![
            h("chat", Some(0), Some(1), -1.0, -6.0),
            h("chot", Some(1), None, -1.5, -9.0),
            h("Chat", None, Some(0), -2.0, -0.5),
        ];
        assert_eq!(ranking("online", &hyps, DEMO), ["chat", "chot"]);
        assert_eq!(ranking("offline", &hyps, DEMO), ["Chat", "chat"]);
        let fused = FusionWeights {
            offline: 1.,
            ..DEMO
        };
        assert_eq!(ranking("fused", &hyps, fused)[0], "Chat");
        assert_eq!(ranking("fused", &hyps, DEMO)[0], "chat");
        let samples = vec![("1".to_string(), "Chat".to_string(), hyps)];
        let s = summarize(&samples, "fused", fused);
        assert_eq!((s.exact, s.top4, s.cer.errors), (1, 1, 0));
        let s = summarize(&samples, "online", fused);
        assert_eq!((s.exact, s.top4, s.cer.errors), (0, 0, 1));
    }
}
