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
//! M7.7c: a source may override `renders`, `spread_jitter` and
//! `pen_width_px`, and add a slant `shear` and a horizontal `x_scale`, applied
//! to a copy of the ink ([distort]). Their draws follow the M7.7b draws, so
//! a source without overrides renders exactly as in M7.7b.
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
    /// M7.7c overrides for this source. Unset fields use the `[data]`
    /// values, and a source without overrides draws exactly as in M7.7b.
    renders: Option<u32>,
    spread_jitter: Option<[f32; 2]>,
    pen_width_px: Option<[f32; 2]>,
    /// Slant: `x -= k * y` with k uniform in this range (tangent of the
    /// shear angle, y pointing down). Drawn after the M7.7b draws.
    shear: Option<[f32; 2]>,
    /// Horizontal scale, log-uniform in this range. Drawn after `shear`.
    x_scale: Option<[f32; 2]>,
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
    /// Geometry applied to a copy of the ink before rendering (M7.7c).
    pub shear: f32,
    pub x_scale: f32,
}

/// Source-level ranges, after applying the overrides.
struct Ranges {
    spread_jitter: [f32; 2],
    pen_width_px: [f32; 2],
    shear: Option<[f32; 2]>,
    x_scale: Option<[f32; 2]>,
}

fn log_uniform([lo, hi]: [f32; 2], draws: &mut Draws) -> f64 {
    let (lo, hi) = (f64::from(lo), f64::from(hi));
    (lo.ln() + draws.unit() * (hi.ln() - lo.ln())).exp()
}

impl Data {
    fn ranges(&self, src: Option<&Source>) -> Ranges {
        Ranges {
            spread_jitter: src
                .and_then(|s| s.spread_jitter)
                .unwrap_or(self.spread_jitter),
            pen_width_px: src
                .and_then(|s| s.pen_width_px)
                .unwrap_or(self.pen_width_px),
            shear: src.and_then(|s| s.shear),
            x_scale: src.and_then(|s| s.x_scale),
        }
    }

    /// Draws for a source without overrides, as in M7.7b.
    #[cfg(test)]
    pub fn jitter(&self, draws: &mut Draws) -> Jitter {
        self.jitter_with(&self.ranges(None), draws)
    }

    fn jitter_with(&self, ranges: &Ranges, draws: &mut Draws) -> Jitter {
        let factor = log_uniform(ranges.spread_jitter, draws);
        let [pa, pb] = ranges.pen_width_px.map(f64::from);
        let pen = pa + draws.unit() * (pb - pa);
        let scan = draws.unit() < self.scan_share;
        let shear = ranges
            .shear
            .map_or(0., |[a, b]| f64::from(a) + draws.unit() * f64::from(b - a));
        let x_scale = ranges.x_scale.map_or(1., |r| log_uniform(r, draws));
        Jitter {
            options: RenderOptions {
                spread_px: (f64::from(self.spread_px) * factor) as f32,
                pen_width_px: pen as f32,
            },
            scan,
            shear: shear as f32,
            x_scale: x_scale as f32,
        }
    }

    fn check(&self) -> Result<()> {
        let valid = |r: &Ranges| {
            let [lo, hi] = r.spread_jitter;
            let [pa, pb] = r.pen_width_px;
            0. < lo
                && lo <= 1.
                && 1. <= hi
                && 0. < pa
                && pa <= pb
                && r.shear.is_none_or(|[a, b]| -1. <= a && a <= b && b <= 1.)
                && r.x_scale.is_none_or(|[a, b]| 0. < a && a <= 1. && 1. <= b)
        };
        if self.features != "rgb-strip-v1"
            || self.renderer != "inkcommons_recognizer::offline::render_ink"
            || self.spread_px != SPREAD_PX
            || !valid(&self.ranges(None))
            || self
                .train
                .iter()
                .any(|s| !valid(&self.ranges(Some(s))) || s.renders == Some(0))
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

/// A sheared and horizontally scaled copy: `x' = x_scale * (x - shear * y)`.
/// The source ink is never modified.
pub fn distort(ink: &Ink, shear: f32, x_scale: f32) -> Ink {
    let mut copy = ink.clone();
    for p in copy.strokes.iter_mut().flat_map(|s| &mut s.points) {
        p.x = x_scale * (p.x - shear * p.y);
    }
    copy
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
    let raster = if jitter.shear == 0. && jitter.x_scale == 1. {
        render_ink(ink, jitter.options)?
    } else {
        render_ink(&distort(ink, jitter.shear, jitter.x_scale), jitter.options)?
    };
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
        let ranges = data.ranges(Some(src));
        let renders = src.renders.unwrap_or(data.renders_per_sample);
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
                for r in 0..renders {
                    let mut draws = Draws::new(&[data.seed, s as u64, i as u64, u64::from(r)]);
                    let jitter = data.jitter_with(&ranges, &mut draws);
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
            shear: 0.,
            x_scale: 1.,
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
        "sources": data.train.iter().map(|s| json!({"corpus": s.corpus, "split": s.split,
            "renders": s.renders, "spread_jitter": s.spread_jitter, "pen_width_px": s.pen_width_px,
            "shear": s.shear, "x_scale": s.x_scale})).collect::<Vec<_>>(),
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

    fn source(overrides: bool) -> Source {
        Source {
            corpus: "c".into(),
            split: "train".into(),
            flip_y: false,
            renders: overrides.then_some(9),
            spread_jitter: overrides.then_some([0.7, 1.4]),
            pen_width_px: overrides.then_some([1.6, 3.6]),
            shear: overrides.then_some([-0.3, 0.3]),
            x_scale: overrides.then_some([0.85, 1.15]),
        }
    }

    #[test]
    fn sources_without_overrides_draw_as_m77b_and_overrides_stay_in_range() {
        let mut d = data();
        let plain = source(false);
        for i in 0..200 {
            let key = [77, 0, i, 1];
            let m77b = d.jitter(&mut Draws::new(&key));
            let m77c = d.jitter_with(&d.ranges(Some(&plain)), &mut Draws::new(&key));
            assert_eq!(m77b, m77c);
            assert_eq!((m77c.shear, m77c.x_scale), (0., 1.));
        }
        let real = source(true);
        let ranges = d.ranges(Some(&real));
        let (mut sheared, mut wide) = (0, 0);
        for i in 0..2000 {
            let key = [77, 2, i, 4];
            let j = d.jitter_with(&ranges, &mut Draws::new(&key));
            // The first draws are shared with M7.7b; only the ranges differ.
            assert_eq!(j.scan, d.jitter(&mut Draws::new(&key)).scan);
            let factor = j.options.spread_px / SPREAD_PX;
            assert!((0.7 - 1e-6..=1.4 + 1e-6).contains(&factor));
            assert!((1.6..=3.6).contains(&j.options.pen_width_px));
            assert!((-0.3..=0.3).contains(&j.shear));
            assert!((0.85 - 1e-6..=1.15 + 1e-6).contains(&j.x_scale));
            sheared += usize::from(j.shear.abs() > 0.15);
            wide += usize::from(j.x_scale > 1.07);
        }
        // P(|shear| > 0.15) = 0.5; P(x_scale > 1.07) = ln(1.15 / 1.07) / ln(1.15 / 0.85) = 0.24.
        assert!(
            (900..1100).contains(&sheared) && (380..580).contains(&wide),
            "{sheared} {wide}"
        );
        d.train = vec![real];
        d.validation = vec![View {
            name: "v".into(),
            corpus: "c".into(),
            group: "valid/en".into(),
        }];
        assert!(d.check().is_ok());
        d.train[0].shear = Some([0.4, -0.4]);
        assert!(d.check().is_err());
        d.train[0].shear = None;
        d.train[0].renders = Some(0);
        assert!(d.check().is_err());
    }

    #[test]
    fn distort_shears_a_copy_and_keeps_the_ink() {
        let ink = Ink {
            strokes: vec![Stroke {
                points: vec![Point::new(0., 0.), Point::new(0., 10.)],
            }],
        };
        let before = ink.clone();
        let d = distort(&ink, 0.2, 1.5);
        assert_eq!(ink, before);
        assert_eq!(
            (d.strokes[0].points[1].x, d.strokes[0].points[1].y),
            (-3., 10.)
        );
        assert_eq!(d.strokes[0].points[0].x, 0.);
    }
}
