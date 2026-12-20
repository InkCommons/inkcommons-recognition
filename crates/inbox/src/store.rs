//! Read access to filed captures for the page: list, detail and ink as SVG.
//!
//! A capture is named by an *id*, never by a path: the name of its folder
//! under `captures/`, followed by `~<key>` when the folder holds several
//! captures. The key is the stem of a ZIP in the folder, or `extracted` for
//! the files of a capture ZIP extracted in the folder itself (filed by hand
//! before `inkinbox`). The server only ever opens a source found by listing
//! the folder, never a name taken from the request. Folders and files must be
//! real (not symbolic links). A ZIP listed in `SHA256SUMS` must match it.
//! Every capture is checked again with the intake rules before anything in
//! it is shown.
use crate::capture::{self, Capture, Kind};
use crate::ingest::{self, Context};
use crate::zip;
use inkcommons_recognizer::Ink;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

/// Key of the files of a capture extracted in its folder.
pub const EXTRACTED: &str = "extracted";

fn plain(s: &str) -> bool {
    (1..=100).contains(&s.len())
        && !s.starts_with('.')
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
        && !s.contains("..")
}

/// A capture id: a plain folder name, optionally `~` and a plain key.
pub fn valid_id(id: &str) -> bool {
    match id.split_once('~') {
        Some((folder, key)) => plain(folder) && plain(key),
        None => plain(id),
    }
}

/// A sample id as written by the pages: `word-NNNN`, `formula-NNNN`,
/// `lines-NNNN` or `line-NNNN`.
pub fn valid_sample(id: &str) -> bool {
    let digits = id
        .strip_prefix("word-")
        .or_else(|| id.strip_prefix("formula-"))
        .or_else(|| id.strip_prefix("lines-"))
        .or_else(|| id.strip_prefix("line-"));
    digits.is_some_and(|d| (4..=6).contains(&d.len()) && d.bytes().all(|b| b.is_ascii_digit()))
}

/// Where a capture's bytes are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// A ZIP in the folder, with the SHA-256 recorded in `SHA256SUMS` if any.
    Zip {
        name: String,
        listed: Option<String>,
    },
    /// Capture files extracted in the folder.
    Extracted,
    /// One raw InkML file with a generated manifest, or (`derived`) filed by
    /// hand with a CONSENT.md and no manifest (see [`crate::raw`]).
    Raw { file: String, derived: bool },
}

impl Source {
    fn key(&self) -> String {
        match self {
            Source::Zip { name, .. } => name.trim_end_matches(".zip").to_string(),
            Source::Extracted => EXTRACTED.to_string(),
            Source::Raw { file, .. } => file.trim_end_matches(".inkml").to_string(),
        }
    }
}

fn is_file(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_file())
}

fn is_dir(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_dir())
}

/// The captures in a folder, in name order.
pub fn sources(dir: &Path) -> Vec<Source> {
    let mut listed = BTreeMap::new();
    for line in fs::read_to_string(dir.join("SHA256SUMS"))
        .unwrap_or_default()
        .lines()
    {
        if let Some((sum, name)) = line.split_once("  ") {
            if sum.len() == 64 && sum.bytes().all(|b| b.is_ascii_hexdigit()) {
                listed.insert(name.to_string(), sum.to_string());
            }
        }
    }
    let mut out = Vec::new();
    let mut names: Vec<String> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    for name in &names {
        if name.ends_with(".zip") && ingest::stored_name(name) == *name && is_file(&dir.join(name))
        {
            out.push(Source::Zip {
                name: name.clone(),
                listed: listed.get(name).cloned(),
            });
        }
    }
    if is_file(&dir.join("manifest.json")) && is_file(&dir.join("refs.tsv")) {
        out.push(Source::Extracted);
    } else if out.is_empty() {
        if let Some((file, derived)) = crate::raw::detect(dir, &names) {
            out.push(Source::Raw { file, derived });
        }
    }
    out
}

fn id_of(folder: &str, source: &Source, count: usize) -> String {
    if count == 1 {
        folder.to_string()
    } else {
        format!("{folder}~{}", source.key())
    }
}

/// A filed capture, read and checked.
pub struct Loaded {
    pub id: String,
    /// The capture's folder.
    pub dir: PathBuf,
    /// Where the analysis of this capture is cached: `analysis/<key>/`.
    pub analysis_dir: PathBuf,
    pub source: Source,
    /// SHA-256 of the ZIP, or of the extracted files (name, length and bytes
    /// of each, in name order).
    pub sha256: String,
    /// The ZIP's SHA-256 matched one recorded in `SHA256SUMS`.
    pub verified: bool,
    /// Listed in `own_captures`: the maintainer's own ink, private.
    pub own: bool,
    pub files: BTreeMap<String, Vec<u8>>,
    pub capture: Capture,
    pub manifest: Value,
}

impl Loaded {
    /// The manifest entry of a sample.
    pub fn entry(&self, sample: &str) -> Option<&Value> {
        self.manifest["samples"]
            .as_array()?
            .iter()
            .find(|s| s["id"] == sample)
    }

    /// The ink of a sample, parsed with the repository's InkML reader.
    pub fn ink(&self, sample: &str) -> Result<Ink, String> {
        let file = format!("{sample}.inkml");
        let bytes = self.files.get(&file).ok_or("no such sample")?;
        let text = std::str::from_utf8(bytes).map_err(|_| "InkML is not UTF-8")?;
        Ok(inkcommons_inkml::read(text)
            .map_err(|e| format!("{sample}: {e}"))?
            .ink)
    }

    pub fn sample_ids(&self) -> Vec<String> {
        self.capture.samples.iter().map(|s| s.id.clone()).collect()
    }
}

/// The folder and source of a capture id, found by listing the folder.
pub fn resolve(ctx: &Context, id: &str) -> Result<(PathBuf, Source), String> {
    if !valid_id(id) {
        return Err("invalid capture id".into());
    }
    let (folder, key) = match id.split_once('~') {
        Some((f, k)) => (f, Some(k)),
        None => (id, None),
    };
    let dir = ctx.captures().join(folder);
    if !is_dir(&dir) {
        return Err("no such capture".into());
    }
    let all = sources(&dir);
    let found = match key {
        None if all.len() == 1 => all.into_iter().next(),
        None => None,
        Some(k) if all.len() > 1 => all.into_iter().find(|s| s.key() == k),
        Some(_) => None,
    };
    found
        .map(|s| (dir, s))
        .ok_or_else(|| "no such capture".into())
}

/// Read the capture files extracted in a folder: only the names a capture
/// ZIP may hold, regular files only, within the ZIP limits.
fn extracted(dir: &Path, ctx: &Context) -> Result<BTreeMap<String, Vec<u8>>, String> {
    let mut files = BTreeMap::new();
    let mut total = 0u64;
    for entry in fs::read_dir(dir).map_err(|e| e.to_string())?.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !zip::expected_name(&name) || !is_file(&entry.path()) {
            continue;
        }
        if files.len() >= ctx.limits.max_entries {
            return Err("too many files".into());
        }
        let bytes = ingest::read_limited(&entry.path(), ctx.limits.max_entry as u64)?;
        total += bytes.len() as u64;
        if total > ctx.limits.max_zip {
            return Err("capture too large".into());
        }
        files.insert(name, bytes);
    }
    Ok(files)
}

fn digest_files(files: &BTreeMap<String, Vec<u8>>) -> String {
    let mut h = Sha256::new();
    for (name, bytes) in files {
        h.update((name.len() as u64).to_le_bytes());
        h.update(name.as_bytes());
        h.update((bytes.len() as u64).to_le_bytes());
        h.update(bytes);
    }
    format!("{:x}", h.finalize())
}

/// Read and check one capture.
pub fn open(ctx: &Context, id: &str) -> Result<Loaded, String> {
    let (dir, source) = resolve(ctx, id)?;
    let folder = id.split('~').next().unwrap_or(id);
    let listed_own = ctx.own_captures.iter().any(|o| o == id || o == folder);
    if let Source::Raw { file, derived } = &source {
        let p = crate::raw::load(&dir, file, *derived, listed_own)?;
        return Ok(Loaded {
            id: id.to_string(),
            analysis_dir: dir.join("analysis").join(source.key()),
            dir,
            source,
            sha256: p.sha256,
            verified: p.verified,
            own: p.own,
            files: p.files,
            capture: p.capture,
            manifest: p.manifest,
        });
    }
    let (files, sha256, verified) = match &source {
        Source::Zip { name, listed } => {
            let bytes = ingest::read_limited(&dir.join(name), ctx.limits.max_zip)?;
            let sum = format!("{:x}", Sha256::digest(&bytes));
            if listed.as_ref().is_some_and(|l| *l != sum) {
                return Err("the ZIP changed since it was filed (SHA-256 mismatch)".into());
            }
            (zip::read(&bytes, &ctx.limits)?, sum, listed.is_some())
        }
        Source::Extracted => {
            let files = extracted(&dir, ctx)?;
            let sum = digest_files(&files);
            (files, sum, false)
        }
        Source::Raw { .. } => unreachable!("read above"),
    };
    let mut capture = capture::parse(&files).map_err(|e| format!("invalid capture: {e}"))?;
    let own = listed_own;
    if own {
        // The maintainer's own ink: private evaluation and training, never published.
        capture.evaluation = true;
        capture.training = true;
    }
    let manifest: Value = serde_json::from_slice(&files["manifest.json"])
        .map_err(|e| format!("manifest.json: {e}"))?;
    Ok(Loaded {
        id: id.to_string(),
        analysis_dir: dir.join("analysis").join(source.key()),
        dir,
        source,
        sha256,
        verified,
        own,
        files,
        capture,
        manifest,
    })
}

fn uses(c: &Capture) -> Value {
    json!({"evaluation": c.evaluation, "training": c.training})
}

/// Every capture under `captures/`, with what the intake log says about it
/// and its key dates (`dates::of`), sorted on a date column (`dates::SORTS`;
/// unknown dates last). Folders without a capture `inkinbox` can read are
/// listed with `readable: false`.
pub fn list(ctx: &Context, sort: &str, descending: bool) -> Vec<Value> {
    let entries = ingest::read_log(ctx);
    let received = crate::dates::received_index(&entries);
    let registry = crate::registry::load(&ctx.private_root).unwrap_or_default();
    let log: BTreeMap<String, Value> = entries
        .into_iter()
        .filter(|e| e["status"] == "accepted")
        .filter_map(|e| Some((e["sha256"].as_str()?.to_string(), e)))
        .collect();
    let mut folders: Vec<(String, PathBuf)> = fs::read_dir(ctx.captures())
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| (e.file_name().to_string_lossy().into_owned(), e.path()))
        .filter(|(name, path)| plain(name) && is_dir(path))
        .collect();
    folders.sort_by(|a, b| b.0.cmp(&a.0));
    let mut rows = Vec::new();
    for (folder, dir) in folders {
        let all = sources(&dir);
        if all.is_empty() {
            rows.push(json!({"id": folder, "readable": false, "dates": {}}));
            continue;
        }
        for source in &all {
            let id = id_of(&folder, source, all.len());
            let opened = open(ctx, &id);
            let dates = opened
                .as_ref()
                .map(|l| crate::dates::of(l, &received, &registry))
                .unwrap_or_else(|_| json!({}));
            let analysed = dir
                .join("analysis")
                .join(source.key())
                .join("results.json")
                .exists();
            let logged = match source {
                Source::Zip {
                    listed: Some(sum), ..
                } => log.get(sum),
                _ => None,
            };
            let own = ctx.own_captures.iter().any(|o| *o == id || *o == folder);
            let mut row = match (source, &opened) {
                (Source::Raw { .. }, Ok(l)) => json!({
                    "id": id, "readable": true, "kind": l.capture.kind.as_str(),
                    "set": "raw InkML", "samples": 1, "uses": uses(&l.capture),
                    "input": l.capture.input, "analysed": analysed, "own": l.own,
                    "raw": true, "lines": l.manifest["lines"],
                }),
                (Source::Raw { .. }, Err(_)) => json!({"id": id, "readable": false}),
                (_, _) => match logged {
                    Some(e) => json!({
                        "id": id, "readable": true, "kind": e["kind"], "set": e["set"],
                        "list": e["list"], "samples": e["samples"], "uses": e["uses"],
                        "input": e["input"], "analysed": analysed, "own": own,
                    }),
                    None => json!({
                        "id": id, "readable": true, "analysed": analysed, "legacy": true, "own": own,
                    }),
                },
            };
            row["dates"] = dates;
            // The writer's later correction of the input method, with the original.
            if let Some(c) = opened
                .as_ref()
                .ok()
                .and_then(|l| crate::registry::corrected(&registry, &l.id, &l.sha256, "input"))
            {
                row["input"] = json!(c.value);
                row["input_recorded"] = json!(c.original);
            }
            rows.push(row);
        }
    }
    let column = if crate::dates::SORTS.contains(&sort) {
        sort
    } else {
        "received"
    };
    crate::dates::sort(&mut rows, column, descending);
    rows
}

/// [`meta`] with the input method corrected by the writer, if any.
pub fn corrected_meta(l: &Loaded, registry: &crate::registry::Registry) -> Value {
    let mut m = meta(l);
    if let Some(c) = crate::registry::corrected(registry, &l.id, &l.sha256, "input") {
        m["input"]["method"] = json!(c.value);
        m["input"]["recorded"] = json!(c.original);
        m["input"]["corrected"] = json!({"at": c.at, "note": c.note});
    }
    m
}

/// Metadata of a capture for the page. No path, no contributor name.
pub fn meta(l: &Loaded) -> Value {
    let c = &l.capture;
    let m = &l.manifest;
    let samples = m["samples"].as_array().cloned().unwrap_or_default();
    let x_heights: Vec<f64> = samples
        .iter()
        .filter_map(|s| s["guides"]["xHeight"].as_f64())
        .collect();
    let guides = json!({
        "samples": samples.iter().filter(|s| s.get("guides").is_some()).count(),
        "x_height": if x_heights.is_empty() { Value::Null } else {
            json!([x_heights.iter().cloned().fold(f64::INFINITY, f64::min),
                   x_heights.iter().cloned().fold(f64::NEG_INFINITY, f64::max)])
        },
    });
    let mut pointers: BTreeMap<String, u64> = BTreeMap::new();
    for s in &samples {
        for p in s["pointerTypes"].as_array().into_iter().flatten() {
            *pointers
                .entry(p.as_str().unwrap_or("?").to_string())
                .or_default() += 1;
        }
    }
    // The same counts with pen pressure taken into account: strokes reported
    // as `mouse` with a pen's pressure count as `pen` (capture::pen_pressure).
    let mut pen_aware = pointers.clone();
    let moved = c.pen_as_mouse as u64;
    if moved > 0 {
        *pen_aware.entry("mouse".into()).or_default() -= moved;
        *pen_aware.entry("pen".into()).or_default() += moved;
        pen_aware.retain(|_, n| *n > 0);
    }
    let mut output_types: BTreeMap<String, u64> = BTreeMap::new();
    for s in &samples {
        if let Some(t) = s["outputType"].as_str() {
            *output_types.entry(t.to_string()).or_default() += 1;
        }
    }
    json!({
        "id": l.id,
        "kind": c.kind.as_str(),
        "list": c.list,
        "set": c.set_name(),
        "language": c.language,
        "device": c.device,
        "input": {"method": c.input, "guessed": c.guessed},
        "licence": m["licence"]["id"].as_str(),
        "publishable": c.publishable,
        "uses": uses(c),
        "credit": c.credit,
        "split": c.split,
        // Optional writer profile (ADR 0042): null when not asked.
        "writer": c.writer.as_ref().map(|w| w.to_json()),
        "prompts": m.get("prompts"),
        "draw": m.get("draw").map(|d| json!({"pool": d["pool"], "category": d["category"], "count": d["count"]})),
        "run": c.run.as_ref().map(|r| json!({"set": r.set, "count": r.count, "exact": r.exact, "cer": r.cer})),
        "pressure": c.pressure.map(|(a, b)| json!({"min": a, "max": b})),
        "guides": guides,
        // As the browser reported them, then pen-pressure aware.
        "pointer_strokes": pointers,
        "pointer_strokes_pen_aware": pen_aware,
        "pen_as_mouse_strokes": c.pen_as_mouse,
        "output_types": output_types,
        "counts": {
            "samples": c.samples.len(),
            "confirmed": c.confirmed(),
            "strokes": c.samples.iter().map(|s| s.strokes).sum::<usize>(),
        },
        "sha256": l.sha256,
        "source": match &l.source {
            Source::Zip { .. } => "zip",
            Source::Extracted => "extracted",
            Source::Raw { derived: false, .. } => "raw-inkml",
            Source::Raw { derived: true, .. } => "raw-inkml-derived",
        },
        "lines": m.get("lines"),
        // A session run (docs/data/session-capture.md): its session and place.
        "session": session_link(&l.dir),
        "verified": l.verified,
        "own": l.own,
    })
}

/// The session a filed run belongs to (`SESSION.json`, written at ingest):
/// id, run directory, its place and the run count. Null for other captures.
fn session_link(dir: &Path) -> Value {
    let Some(link) = fs::read(dir.join("SESSION.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
    else {
        return Value::Null;
    };
    json!({"id": link["session"], "run": link["run"], "index": link["index"], "runs": link["runs"],
        "removed": link["removed"]})
}

/// One sample for the page: prompt, reference, stored readings.
pub fn sample(l: &Loaded, s: &capture::Sample) -> Value {
    let e = l.entry(&s.id).cloned().unwrap_or(Value::Null);
    let math = l.capture.kind == Kind::Math;
    let reading = |r: &Value| {
        if r.is_null() {
            return Value::Null;
        }
        let latex = r["latex"].as_str().filter(|_| math);
        json!({
            "math": latex.map(|t| crate::formula::view(t, None)),
            // Words readings have text and CER; maths readings (Evaluate maths) LaTeX and TER.
            "text": r.get("text").unwrap_or(&r["latex"]),
            "cer": r.get("cer").unwrap_or(&r["ter"]),
            "errors": r["errors"],
            "model": r["model"]["revision"].as_str().map(|v| v.chars().take(12).collect::<String>()),
            "output_type": r["outputType"],
        })
    };
    json!({
        "id": s.id,
        "prompt": s.prompt,
        "reference": s.text,
        "confirmed": s.confirmed,
        "corrected": e["corrected"],
        "strokes": s.strokes,
        "category": e["category"],
        "output_type": e["outputType"],
        "pointer": e["pointerTypes"][0],
        "reading": reading(&e["reading"]),
        "adapted_reading": reading(&e["adaptedReading"]),
        "kind": l.capture.kind.as_str(),
        "lines": e["lines"],
        // Multi-line: the prompt's split and the writer's stroke-to-line truth.
        "split": s.split,
        "stroke_lines": e.get("strokeLines"),
        "lang": e.get("lang"),
        "model_shown": e.get("model_shown"),
        // When it was written: UTC ISO 8601, shown in local time by the page.
        "started_at": e.get("startedAt"),
        "ended_at": e.get("endedAt"),
        // Maths: the reference as MathML, the list's LaTeX and the tokens.
        "math": math.then(|| {
            crate::formula::view(
                &s.text,
                crate::formula::written(&l.manifest["prompts"], &s.prompt).as_deref(),
            )
        }),
    })
}

/// Body x-height of the writing, in ink units, from the ink itself: half the
/// typical body stroke height (the median stroke height weighted by ink
/// length, as `segment_lines` does, so words outweigh dots and accents).
/// The pad guides are not used: on ruled paper their x-height describes the
/// ruling, often several times the writing. None for ink without a stroke
/// height.
pub fn x_height(ink: &Ink) -> Option<f32> {
    let mut strokes: Vec<(f32, f32)> = ink
        .strokes
        .iter()
        .filter_map(|s| {
            let pts: Vec<_> = s
                .points
                .iter()
                .filter(|p| p.x.is_finite() && p.y.is_finite())
                .collect();
            let (y0, y1) = pts
                .iter()
                .fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.y), b.max(p.y)));
            let length: f32 = pts
                .windows(2)
                .map(|w| (w[1].x - w[0].x).hypot(w[1].y - w[0].y))
                .sum();
            (pts.len() > 1 && y1 > y0).then_some((y1 - y0, length.max(1e-6)))
        })
        .collect();
    strokes.sort_by(|a, b| a.0.total_cmp(&b.0));
    let half = strokes.iter().map(|s| s.1).sum::<f32>() / 2.0;
    let mut acc = 0.0;
    strokes
        .iter()
        .find(|s| {
            acc += s.1;
            acc >= half
        })
        .map(|s| s.0 * 0.5)
}

/// View box and base stroke width. The width follows the writing, not the
/// page: 0.07 of the body x-height, so a full page and a single word look
/// alike in a card and in the enlarged view. Pressure, when drawn, only
/// modulates it (±40 %, on the page).
fn frame(ink: &Ink) -> ([f32; 4], f32) {
    let points = ink.strokes.iter().flat_map(|s| &s.points);
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for p in points {
        if p.x.is_finite() && p.y.is_finite() {
            x0 = x0.min(p.x);
            y0 = y0.min(p.y);
            x1 = x1.max(p.x);
            y1 = y1.max(p.y);
        }
    }
    if x0 > x1 {
        (x0, y0, x1, y1) = (0.0, 0.0, 1.0, 1.0);
    }
    let size = (x1 - x0).max(y1 - y0).max(1.0);
    let pad = size * 0.06;
    let width = match x_height(ink) {
        Some(xh) => (0.07 * xh).clamp(0.3, (size / 40.0).max(0.3)),
        None => size / 90.0 + 1.0,
    };
    (
        [x0 - pad, y0 - pad, x1 - x0 + 2.0 * pad, y1 - y0 + 2.0 * pad],
        width,
    )
}

/// The ink as SVG. Strokes use `currentColor`, so the page sets the ink
/// colour from its theme; there is no colour in the markup.
pub fn svg(ink: &Ink) -> String {
    let ([x, y, w, h], width) = frame(ink);
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"{x:.1} {y:.1} {w:.1} {h:.1}\" \
         fill=\"none\" stroke=\"currentColor\" stroke-width=\"{width:.2}\" stroke-linecap=\"round\" \
         stroke-linejoin=\"round\">"
    );
    for stroke in &ink.strokes {
        let pts: Vec<String> = stroke
            .points
            .iter()
            .filter(|p| p.x.is_finite() && p.y.is_finite())
            .map(|p| format!("{:.1},{:.1}", p.x, p.y))
            .collect();
        match pts.len() {
            0 => {}
            1 => out.push_str(&format!(
                "<circle cx=\"{}\" r=\"{:.2}\" fill=\"currentColor\" stroke=\"none\"/>",
                pts[0].replacen(',', "\" cy=\"", 1),
                width
            )),
            _ => out.push_str(&format!("<polyline points=\"{}\"/>", pts.join(" "))),
        }
    }
    out.push_str("</svg>");
    out
}

/// The ink as JSON for the page to draw and replay: the view box, the stroke
/// width and every stroke as `[x, y, t, p]` points in pen order. `t` is in
/// milliseconds from the first timed point and `p` the pressure from 0 to 1;
/// each is null when the trace has no such channel. `timed` is true only when
/// every point has a time.
pub fn ink_json(ink: &Ink) -> serde_json::Value {
    let (view_box, width) = frame(ink);
    let t0 = ink
        .strokes
        .iter()
        .flat_map(|s| &s.points)
        .filter_map(|p| p.t.filter(|t| t.is_finite()))
        .fold(f32::MAX, f32::min);
    let round = |v: f32| (v * 10.0).round() / 10.0;
    let mut timed = true;
    let mut pressure = false;
    let strokes: Vec<serde_json::Value> = ink
        .strokes
        .iter()
        .map(|s| {
            let points: Vec<serde_json::Value> = s
                .points
                .iter()
                .filter(|p| p.x.is_finite() && p.y.is_finite())
                .map(|p| {
                    let t = p.t.filter(|t| t.is_finite()).map(|t| round(t - t0));
                    let f = p
                        .pressure
                        .filter(|f| f.is_finite())
                        .map(|f| f.clamp(0.0, 1.0));
                    timed &= t.is_some();
                    pressure |= f.is_some_and(|f| f > 0.0);
                    serde_json::json!([round(p.x), round(p.y), t, f])
                })
                .collect();
            serde_json::Value::Array(points)
        })
        .collect();
    let any = strokes
        .iter()
        .any(|s| s.as_array().is_some_and(|a| !a.is_empty()));
    serde_json::json!({
        "viewBox": view_box.map(round),
        "width": (width * 100.0).round() / 100.0,
        "x_height": x_height(ink).map(|v| (v * 100.0).round() / 100.0),
        "timed": timed && any,
        "pressure": pressure,
        "strokes": strokes,
    })
}

/// True for a words capture.
pub fn is_words(l: &Loaded) -> bool {
    l.capture.kind == Kind::Words
}

#[cfg(test)]
mod tests {
    use super::*;
    use inkcommons_recognizer::{Point, Stroke};

    #[test]
    fn ids_are_single_plain_segments() {
        for ok in ["2026-12-19-words-symbols", "2026-12-18", "a.b_c-2"] {
            assert!(valid_id(ok), "{ok}");
        }
        for bad in [
            "", "..", "../x", "a/b", "a\\b", ".hidden", "a..b", "a b", "é", "%2e%2e",
        ] {
            assert!(!valid_id(bad), "{bad}");
        }
        assert!(valid_sample("word-0001") && valid_sample("formula-0040"));
        assert!(valid_sample("lines-0002"));
        for bad in [
            "word-1",
            "word-00a1",
            "../word-0001",
            "manifest",
            "word-0001.inkml",
        ] {
            assert!(!valid_sample(bad), "{bad}");
        }
    }

    #[test]
    fn svg_has_one_polyline_per_stroke_and_numbers_only() {
        let p = |x, y| Point {
            x,
            y,
            t: None,
            pressure: None,
        };
        let ink = Ink {
            strokes: vec![
                Stroke {
                    points: vec![p(0.0, 0.0), p(10.0, 5.0)],
                },
                Stroke {
                    points: vec![p(3.0, 3.0)],
                },
            ],
        };
        let s = svg(&ink);
        assert_eq!(s.matches("<polyline").count(), 1);
        assert_eq!(s.matches("<circle").count(), 1);
        assert!(s.starts_with("<svg") && s.ends_with("</svg>"));
        assert!(svg(&Ink::default()).contains("viewBox"));
        assert!(s.contains("currentColor"));
        assert!(!s.contains('#'), "no colour literal in the ink: {s}");
    }

    #[test]
    fn json_keeps_order_time_and_pressure() {
        let p = |x, y, t, f| Point {
            x,
            y,
            t,
            pressure: f,
        };
        let ink = Ink {
            strokes: vec![
                Stroke {
                    points: vec![
                        p(0.0, 0.0, Some(1000.0), Some(0.5)),
                        p(10.0, 5.0, Some(1016.0), Some(0.7)),
                    ],
                },
                Stroke {
                    points: vec![p(3.0, 3.0, Some(1400.0), None)],
                },
            ],
        };
        let j = ink_json(&ink);
        assert_eq!(j["timed"], true);
        assert_eq!(j["pressure"], true);
        assert_eq!(j["strokes"][0][0], serde_json::json!([0.0, 0.0, 0.0, 0.5]));
        assert_eq!(j["strokes"][0][1][2], 16.0);
        assert_eq!(j["strokes"][1][0][2], 400.0);
        assert!(j["strokes"][1][0][3].is_null());

        let untimed = Ink {
            strokes: vec![Stroke {
                points: vec![p(0.0, 0.0, None, None), p(1.0, 1.0, None, None)],
            }],
        };
        let j = ink_json(&untimed);
        assert_eq!(j["timed"], false);
        assert_eq!(j["pressure"], false);
        assert!(j["strokes"][0][1][2].is_null());
        assert_eq!(ink_json(&Ink::default())["timed"], false);
    }

    /// Synthetic writing: `lines` lines of `words` zigzag words, x-height
    /// `xh`, lines `gap` x-heights apart, with or without pressure.
    fn page(lines: usize, words: usize, xh: f32, gap: f32, pressure: Option<f32>) -> Ink {
        let mut strokes = Vec::new();
        for l in 0..lines {
            let base = l as f32 * gap * xh + xh;
            for w in 0..words {
                let x0 = w as f32 * 6.0 * xh;
                let points = (0..=8)
                    .map(|k| Point {
                        x: x0 + k as f32 * 0.5 * xh,
                        y: if k % 2 == 0 { base } else { base - xh },
                        t: Some((l * 1000 + w * 100 + k) as f32),
                        pressure: pressure.map(|p| p * (0.5 + 0.5 * (k % 3) as f32 / 2.0)),
                    })
                    .collect();
                strokes.push(Stroke { points });
                // An i-dot: a tiny stroke that must not set the scale.
                strokes.push(Stroke {
                    points: vec![
                        Point {
                            x: x0,
                            y: base - 1.8 * xh,
                            t: None,
                            pressure: None,
                        },
                        Point {
                            x: x0 + 0.05 * xh,
                            y: base - 1.75 * xh,
                            t: None,
                            pressure: None,
                        },
                    ],
                });
            }
        }
        Ink { strokes }
    }

    #[test]
    fn stroke_width_follows_the_writing_not_the_page() {
        let word = ink_json(&page(1, 1, 20.0, 3.0, None));
        let full = ink_json(&page(6, 5, 20.0, 3.0, None));
        let w = word["width"].as_f64().unwrap();
        assert_eq!(
            w,
            full["width"].as_f64().unwrap(),
            "one word and a full page"
        );
        // Strokes here span the x-height: the estimate is half a body stroke.
        assert_eq!(word["x_height"], 10.0);
        assert!((w - 0.7).abs() < 0.01, "{w}");
        // Writing twice as large draws twice as wide.
        let large = ink_json(&page(2, 3, 40.0, 3.0, None))["width"]
            .as_f64()
            .unwrap();
        assert!((large - 2.0 * w).abs() < 0.02, "{large}");
    }

    #[test]
    fn pressure_does_not_change_the_base_width() {
        // A pen tablet that never passes 0.7, and a mouse with no pressure.
        let tablet = ink_json(&page(2, 3, 20.0, 2.2, Some(0.7)));
        let mouse = ink_json(&page(2, 3, 20.0, 2.2, None));
        assert_eq!(tablet["pressure"], true);
        assert_eq!(mouse["pressure"], false);
        assert_eq!(tablet["width"], mouse["width"]);
        let max = tablet["strokes"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|s| s.as_array().unwrap())
            .filter_map(|p| p[3].as_f64())
            .fold(0.0, f64::max);
        assert!(max <= 0.7 + 1e-6, "{max}");
    }
}
