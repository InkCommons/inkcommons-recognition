//! M7.7b: render ink corpora clean and cache `rgb-strip-v1` features.
//!
//! ```text
//! inkrec render-features recipe.toml root out
//! ```
//!
//! Reads the `[data]` table of an M7.7b recipe (`ml/recipes/m7.7b.toml`).
//! Paths in it are relative to `root`. Each training sample is drawn
//! `renders_per_sample` times by [render_ink] with a pen width drawn
//! uniformly in `pen_width_px` and a target spread `spread_px` scaled by a
//! log-uniform factor in `spread_jitter`. A share `scan_share` of the
//! renders goes through a plain-paper scan model (see [scan]). Validation
//! views are rendered once with [RenderOptions::default], as at recognition
//! time, so they match `inkrec fuse` exactly.
//!
//! Every draw comes from a counter-based generator keyed by the seed, the
//! source, the sample and the render, so the cache does not depend on the
//! processing order. The binary layout is the one of `image-features`: one
//! UTF-8 header line per sample (frame count, tab, text, LF) followed by 64
//! little-endian F32 values per frame. Training samples whose text contains
//! a scalar outside the alphabet are an error. Renders too short for CTC
//! (fewer frames than labels plus repeats) are dropped and counted.
use crate::fuse::corpus_groups;
use crate::{sha256, CliResult as Result};
use inkcommons_recognizer::offline::{image_features, render_ink, RenderOptions, SPREAD_PX};
use inkcommons_recognizer::Ink;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io::{BufWriter, Write};
use std::path::Path;

#[derive(Deserialize)]
struct Recipe {
    data: Data,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Data {
    features: String,
    renderer: String,
    seed: u64,
    spread_px: f32,
    spread_jitter: [f32; 2],
    pen_width_px: [f32; 2],
    renders_per_sample: u32,
    scan_share: f64,
    alphabet: String,
    train: Vec<Source>,
    validation: Vec<View>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Source {
    corpus: String,
    split: String,
    /// Expected Y flip: PluColl NLUK v1 has upward Y. Checked, not applied
    /// here; the corpus reader flips NLUK ink as `inkrec fuse` does.
    #[serde(default)]
    flip_y: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct View {
    name: String,
    corpus: String,
    group: String,
}

/// SplitMix64 finaliser.
fn mix(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// A counter-based stream: the same key always gives the same draws.
pub struct Draws {
    state: u64,
}

impl Draws {
    pub fn new(key: &[u64]) -> Self {
        let state = key.iter().fold(0x6d37_3762_u64, |s, &k| mix(s ^ k));
        Self { state }
    }

    /// Uniform in [0, 1).
    pub fn unit(&mut self) -> f64 {
        self.state = self.state.wrapping_add(1);
        (mix(self.state) >> 11) as f64 / (1u64 << 53) as f64
    }

    /// Uniform in [-1, 1).
    fn signed(&mut self) -> f64 {
        2. * self.unit() - 1.
    }
}

/// Render settings for one training render.
#[derive(Debug, PartialEq)]
pub struct Jitter {
    pub options: RenderOptions,
    pub scan: bool,
}

impl Data {
    pub fn jitter(&self, draws: &mut Draws) -> Jitter {
        let [lo, hi] = self.spread_jitter.map(f64::from);
        let factor = (lo.ln() + draws.unit() * (hi.ln() - lo.ln())).exp();
        let [pa, pb] = self.pen_width_px.map(f64::from);
        let pen = pa + draws.unit() * (pb - pa);
        let scan = draws.unit() < self.scan_share;
        Jitter {
            options: RenderOptions {
                spread_px: (f64::from(self.spread_px) * factor) as f32,
                pen_width_px: pen as f32,
            },
            scan,
        }
    }

    fn check(&self) -> Result<()> {
        let [lo, hi] = self.spread_jitter;
        let [pa, pb] = self.pen_width_px;
        if self.features != "rgb-strip-v1"
            || self.renderer != "inkcommons_recognizer::offline::render_ink"
            || self.spread_px != SPREAD_PX
            || !(0. < lo && lo <= 1. && 1. <= hi)
            || !(0. < pa && pa <= pb)
            || !(0. ..=1.).contains(&self.scan_share)
            || self.renders_per_sample == 0
            || self.train.is_empty()
            || self.validation.is_empty()
        {
            return Err("unsupported [data] settings".into());
        }
        Ok(())
    }
}

/// The M7.3 `scan` capture on plain paper, without its ±1° rotation (the
/// strip features fit the slope): paper stock and ink colour drawn from the
/// M7.3 lists, paper grain 3 ± 1.5, row banding ±2, one binomial blur pass,
/// then sensor noise of 4 × [0.75, 1.25]. `rgb` is a clean [render_ink]
/// raster; its ink coverage is recovered from the red channel.
pub fn scan(rgb: &[u8], width: usize, draws: &mut Draws) -> Vec<u8> {
    const STOCK: [[f64; 3]; 3] = [[249., 248., 244.], [248., 244., 227.], [241., 246., 250.]];
    const INKS: [[f64; 3]; 5] = [
        [25., 32., 49.],
        [29., 55., 147.],
        [47., 42., 110.],
        [20., 79., 79.],
        [37., 32., 31.],
    ];
    let pick = |n: usize, d: &mut Draws| ((d.unit() * n as f64) as usize).min(n - 1);
    let stock = STOCK[pick(3, draws)];
    let ink = INKS[pick(5, draws)];
    let grain = 3. + 1.5 * draws.signed();
    let noise = 4. * (0.75 + 0.25 * draws.signed());
    let mut pixels = Vec::with_capacity(rgb.len());
    for row in rgb.chunks_exact(3 * width) {
        let stripe = 2. * draws.signed();
        for p in row.chunks_exact(3) {
            let alpha = ((249. - f64::from(p[0])) / (249. - 25.)).clamp(0., 1.);
            let g = grain * draws.signed();
            for k in 0..3 {
                let value = (1. - alpha) * (stock[k] + g) + alpha * ink[k];
                pixels.push((value + stripe).round().clamp(0., 255.) as u8);
            }
        }
    }
    let mut tmp = vec![0; pixels.len()];
    blur(&pixels, &mut tmp, 3);
    blur(&tmp, &mut pixels, 3 * width);
    for p in &mut pixels {
        *p = (f64::from(*p) + noise * draws.signed())
            .round()
            .clamp(0., 255.) as u8;
    }
    pixels
}

// As in M7.3: [1 2 1] / 4 along one axis, edges repeated.
fn blur(src: &[u8], dst: &mut [u8], step: usize) {
    for (i, p) in dst.iter_mut().enumerate() {
        let a = if i < step { src[i] } else { src[i - step] };
        let b = src.get(i + step).copied().unwrap_or(src[i]);
        *p = ((u16::from(a) + 2 * u16::from(src[i]) + u16::from(b) + 2) / 4) as u8;
    }
}

/// Frames needed by CTC for `text`: one per scalar plus one per repeat.
fn needed(text: &str) -> usize {
    let c: Vec<char> = text.chars().collect();
    c.len() + c.windows(2).filter(|w| w[0] == w[1]).count()
}

/// Render, optionally scan, and write one sample. Returns false if the
/// render is too short for CTC.
fn write_sample(
    out: &mut impl Write,
    ink: &Ink,
    text: &str,
    jitter: &Jitter,
    draws: &mut Draws,
) -> Result<bool> {
    let raster = render_ink(ink, jitter.options)?;
    let (w, h) = (raster.width as usize, raster.height as usize);
    let rgb = if jitter.scan {
        scan(&raster.rgb, w, draws)
    } else {
        raster.rgb
    };
    let frames = image_features(&rgb, w, h)?;
    if frames.len() < needed(text) || frames.len() > 1024 {
        return Ok(false);
    }
    writeln!(out, "{}\t{text}", frames.len())?;
    for x in frames.as_flattened() {
        out.write_all(&x.to_le_bytes())?;
    }
    Ok(true)
}

pub fn run(recipe: &Path, root: &Path, out: &Path) -> Result<()> {
    let source = fs::read_to_string(recipe)?;
    let data = toml::from_str::<Recipe>(&source)?.data;
    data.check()?;
    let alphabet_bytes = fs::read(root.join(&data.alphabet))?;
    let alphabet = std::str::from_utf8(&alphabet_bytes)?;
    let labels: Vec<&str> = alphabet.lines().collect();
    if labels.last() != Some(&"<blank>")
        || labels[..labels.len() - 1]
            .iter()
            .any(|l| l.chars().count() != 1)
    {
        return Err("expected one scalar per line and a final <blank>".into());
    }
    let scalars: HashSet<char> = labels[..labels.len() - 1]
        .iter()
        .filter_map(|l| l.chars().next())
        .collect();
    let known = |t: &str| t.chars().all(|c| scalars.contains(&c));

    fs::create_dir(out)?;
    let mut inputs = BTreeMap::new();
    let mut counts = BTreeMap::new();
    let mut dropped = BTreeMap::new();

    let file = out.join("train.bin");
    let mut buf = BufWriter::new(fs::File::create(&file)?);
    let mut scans = 0usize;
    for (s, src) in data.train.iter().enumerate() {
        let corpus = root.join(&src.corpus);
        let (groups, info) = corpus_groups(&corpus, &src.split, None)?;
        let manifest: Value = serde_json::from_slice(&fs::read(corpus.join("manifest.json"))?)?;
        if (manifest["converter"] == "inkcorpus") != src.flip_y {
            return Err(format!("flip_y does not match {}", src.corpus).into());
        }
        inputs.insert(format!("{}:{}", src.corpus, src.split), info);
        for (group, _, samples) in groups {
            let key = format!("{}:{group}", src.corpus);
            let (mut kept, mut short) = (0usize, 0usize);
            for (i, sample) in samples.iter().enumerate() {
                if !known(&sample.truth) {
                    return Err(format!(
                        "{key} sample {} has a scalar outside the alphabet",
                        sample.id
                    )
                    .into());
                }
                for r in 0..data.renders_per_sample {
                    let mut draws = Draws::new(&[data.seed, s as u64, i as u64, u64::from(r)]);
                    let jitter = data.jitter(&mut draws);
                    scans += usize::from(jitter.scan);
                    if write_sample(&mut buf, &sample.ink, &sample.truth, &jitter, &mut draws)? {
                        kept += 1;
                    } else {
                        short += 1;
                    }
                }
            }
            counts.insert(format!("train/{key}"), kept);
            dropped.insert(format!("train/{key}"), short);
        }
    }
    buf.flush()?;
    drop(buf);
    let mut hashes = BTreeMap::new();
    hashes.insert("train".to_string(), sha256(&fs::read(&file)?));

    // Validation: one clean default render per sample, in view order.
    let file = out.join("valid.bin");
    let mut buf = BufWriter::new(fs::File::create(&file)?);
    let mut views = Vec::new();
    for view in &data.validation {
        let corpus = root.join(&view.corpus);
        let split = view.group.split('/').next().unwrap_or("");
        if split != "valid" {
            return Err("validation views must come from valid splits".into());
        }
        let (groups, info) = corpus_groups(&corpus, split, None)?;
        let (_, _, samples) = groups
            .into_iter()
            .find(|(g, _, _)| *g == view.group)
            .ok_or_else(|| format!("no group {} in {}", view.group, view.corpus))?;
        inputs.insert(format!("{}:{split}", view.corpus), info);
        let clean = Jitter {
            options: RenderOptions::default(),
            scan: false,
        };
        let (mut kept, mut short) = (0usize, 0usize);
        for sample in &samples {
            if !known(&sample.truth) {
                return Err(format!(
                    "{} sample {} has a scalar outside the alphabet",
                    view.name, sample.id
                )
                .into());
            }
            if write_sample(
                &mut buf,
                &sample.ink,
                &sample.truth,
                &clean,
                &mut Draws::new(&[0]),
            )? {
                kept += 1;
            } else {
                short += 1;
            }
        }
        views.push(
            json!({"name": view.name, "corpus": view.corpus, "group": view.group,
            "samples": kept, "dropped": short}),
        );
    }
    buf.flush()?;
    drop(buf);
    hashes.insert("valid".to_string(), sha256(&fs::read(&file)?));
    fs::write(out.join("alphabet.txt"), &alphabet_bytes)?;

    let manifest: Value = json!({
        "inkrec": env!("CARGO_PKG_VERSION"), "features": "rgb-strip-v1",
        "recipe_sha256": sha256(source.as_bytes()), "alphabet_sha256": sha256(&alphabet_bytes),
        "seed": data.seed, "renders_per_sample": data.renders_per_sample,
        "spread_px": data.spread_px, "spread_jitter": data.spread_jitter,
        "pen_width_px": data.pen_width_px, "scan_share": data.scan_share, "scans": scans,
        "inputs": inputs, "counts": counts, "dropped": dropped, "validation": views,
        "sha256": hashes,
    });
    fs::write(
        out.join("manifest.json"),
        serde_json::to_vec_pretty(&manifest)?,
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use inkcommons_recognizer::{Point, Stroke};

    fn data() -> Data {
        Data {
            features: "rgb-strip-v1".into(),
            renderer: "inkcommons_recognizer::offline::render_ink".into(),
            seed: 77,
            spread_px: SPREAD_PX,
            spread_jitter: [0.8, 1.25],
            pen_width_px: [1.9, 3.3],
            renders_per_sample: 3,
            scan_share: 0.25,
            alphabet: String::new(),
            train: vec![],
            validation: vec![],
        }
    }

    #[test]
    fn draws_are_keyed_and_jitter_stays_in_range() {
        let d = data();
        let a = d.jitter(&mut Draws::new(&[77, 0, 5, 1]));
        assert_eq!(a, d.jitter(&mut Draws::new(&[77, 0, 5, 1])));
        assert_ne!(a, d.jitter(&mut Draws::new(&[77, 0, 5, 2])));
        let mut scans = 0;
        for i in 0..4000 {
            let j = d.jitter(&mut Draws::new(&[77, 1, i, 0]));
            let factor = j.options.spread_px / SPREAD_PX;
            assert!((0.8 - 1e-6..=1.25 + 1e-6).contains(&factor), "{factor}");
            assert!((1.9..=3.3).contains(&j.options.pen_width_px));
            scans += usize::from(j.scan);
        }
        assert!((900..1100).contains(&scans), "{scans}");
        let mut u = Draws::new(&[1]);
        assert!((0..1000).map(|_| u.unit()).all(|x| (0. ..1.).contains(&x)));
    }

    #[test]
    fn scan_keeps_ink_dark_and_paper_light_and_features_valid() {
        let ink = Ink {
            strokes: vec![Stroke {
                points: [(0., 0.), (40., 0.), (40., 30.), (0., 30.)]
                    .iter()
                    .map(|&(x, y)| Point::new(x, y))
                    .collect(),
            }],
        };
        let r = render_ink(&ink, RenderOptions::default()).unwrap();
        let w = r.width as usize;
        let s = scan(&r.rgb, w, &mut Draws::new(&[3]));
        assert_eq!(s.len(), r.rgb.len());
        assert_ne!(s, r.rgb);
        let at = |p: &[u8], x: f32, y: f32| p[3 * (y as usize * w + x as usize)];
        // A stroke pixel stays darker than the corner of the paper.
        let [x, y] = r.origin;
        assert!(at(&s, x, y) + 60 < at(&s, 0., 0.));
        let clean = image_features(&r.rgb, w, r.height as usize).unwrap();
        let noisy = image_features(&s, w, r.height as usize).unwrap();
        assert_eq!(clean.len(), noisy.len());
        let mass = |f: &[[f32; 64]]| f.iter().flatten().sum::<f32>();
        assert!((mass(&clean) - mass(&noisy)).abs() < 0.25 * mass(&clean));
        assert_eq!(needed("bonne"), 6);
        assert_eq!(needed(""), 0);
    }
}
