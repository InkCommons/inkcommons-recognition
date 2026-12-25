//! Provisional training labels for M7.3, independent of the result contract.
mod capture;
mod raster;

use crate::{sha256, Result, USAGE};
use capture::{Capture, Paper, Ruling};
use fastrand::Rng;
use inkcommons_inkml::profile;
use serde::Serialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, path::Path};

const FIRST_BASELINE: f64 = 64.;
const ROW_PITCH: f64 = 100.;
const MARGIN: f64 = 40.;

#[derive(Serialize)]
pub struct Options {
    pub lines: usize,
    ruling: Option<Ruling>,
    capture: Option<Capture>,
    /// Opt-in multi-scale page layout (`--page-layout POPULATION.json`):
    /// each page draws its layout from a population profile
    /// (graphometry `layout`). Off by default: pages keep fixed rows.
    #[serde(skip_serializing_if = "Option::is_none")]
    page_layout: Option<Value>,
    #[serde(skip)]
    population: Option<Value>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            lines: 1,
            ruling: None,
            capture: None,
            page_layout: None,
            population: None,
        }
    }
}

/// A population profile for page layouts. Never an individual profile:
/// pages are drawn from writers pooled under the 5-writer rule.
fn population(path: &str) -> Result<(Value, Value)> {
    let bytes = fs::read(path)?;
    let p: Value = serde_json::from_slice(&bytes)?;
    if p["format"] != "inkcommons-style-profile" || p["scope"] != "population" {
        return Err("--page-layout needs a population style profile".into());
    }
    if p["privacy"]["publishable"] != true {
        return Err("--page-layout needs a population of at least 5 writers".into());
    }
    let source = json!({ "population": path, "sha256": hex::encode(Sha256::digest(&bytes)) });
    Ok((p, source))
}

/// The engine's character index of every point of a line, from its spans.
fn letters(doc: &inkcommons_inkml::Document, ann: &profile::Profile) -> Result<Vec<Vec<u32>>> {
    let mut out: Vec<Vec<u32>> = doc
        .ink
        .strokes
        .iter()
        .map(|s| vec![u32::MAX; s.points.len()])
        .collect();
    for span in &ann.truth_spans {
        for r in &span.ink {
            let stroke = out
                .get_mut(r.stroke as usize)
                .ok_or("span outside the ink")?;
            for c in stroke
                .get_mut(r.start as usize..r.end as usize)
                .ok_or("span outside the ink")?
            {
                *c = span.chars.start;
            }
        }
    }
    if out.iter().flatten().any(|c| *c == u32::MAX) {
        return Err("unlabelled ink point".into());
    }
    Ok(out)
}

impl Options {
    pub fn set(&mut self, flag: &str, value: String) -> Result<()> {
        match flag {
            "--lines" => {
                self.lines = value.parse()?;
                if !(1..=16).contains(&self.lines) {
                    return Err("--lines must be between 1 and 16".into());
                }
            }
            "--ruling" => self.ruling = Some(serde_json::from_value(json!(value))?),
            "--capture" => self.capture = Some(serde_json::from_value(json!(value))?),
            "--page-layout" => {
                let (p, source) = population(&value)?;
                self.population = Some(p);
                self.page_layout = Some(source);
            }
            _ => return Err(USAGE.into()),
        }
        Ok(())
    }

    pub fn write(&self, out: &Path, stem: &str, render_seed: u64, xml: &[String]) -> Result<Value> {
        let mut rng = Rng::with_seed(render_seed);
        let paper = Paper::sample(self.ruling, self.capture, &mut rng);
        // Use the same isotropic scale across the page. Fit even unusually
        // large writer settings inside the row without cropping any marks.
        let mut scale = 32_f64;
        let mut width = 0_f64;
        let mut docs = Vec::new();
        for source in xml {
            docs.push(profile::read(source)?);
        }
        // Opt-in: the lines laid out as one page, first baseline at 0.
        let layout = match &self.population {
            None => None,
            Some(p) => {
                let style = inkcommons_graphometry::layout::LayoutStyle::draw(p, render_seed);
                let mut parts = Vec::new();
                for (doc, ann) in &docs {
                    let truth = ann.truth.clone().ok_or("missing truth")?;
                    parts.push((doc.ink.clone(), letters(doc, ann)?, truth));
                }
                let (page, _, _) =
                    inkcommons_graphometry::layout::write_page(&parts, &style, render_seed);
                let mut points = page.strokes.into_iter();
                for (doc, _) in &mut docs {
                    for stroke in &mut doc.ink.strokes {
                        *stroke = points.next().ok_or("page lost a stroke")?;
                    }
                }
                Some(style)
            }
        };
        let mut lines = Vec::new();
        let mut page = (
            f32::INFINITY,
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::NEG_INFINITY,
        );
        for (doc, ann) in docs {
            let (l, t, r, b) = doc.ink.bounds().ok_or("empty line")?;
            page = (page.0.min(l), page.1.min(t), page.2.max(r), page.3.max(b));
            if layout.is_none() {
                width = width.max(f64::from(r - l));
                scale = scale
                    .min(54. / f64::from((-t).max(0.)))
                    .min(36. / f64::from(b.max(0.)));
            }
            lines.push((doc, ann, [l, t, r, b]));
        }
        if layout.is_some() {
            width = f64::from(page.2 - page.0);
            scale = scale.min(54. / f64::from((-page.1).max(0.)));
        }
        scale = scale.min(1080. / width);
        let height = match layout {
            None => self.lines as f64 * ROW_PITCH + 10.,
            Some(_) => FIRST_BASELINE + scale * f64::from(page.3.max(0.)) + 46.,
        };
        let size = [(width * scale).ceil() + 100., height.ceil()];
        let view = raster::View::new(size, paper.rotation_deg, paper.perspective);
        let mut mask = vec![0u8; view.width * view.height];
        let mut text = String::new();
        let mut boxes = Vec::new();
        let mut sources = Vec::new();
        for (i, (doc, ann, [l, t, r, b])) in lines.into_iter().enumerate() {
            if i > 0 {
                text.push('\n');
                boxes.push(None);
            }
            let start = boxes.len();
            let truth = ann.truth.as_deref().ok_or("missing truth")?;
            text.push_str(truth);
            let origin = match layout {
                None => [
                    MARGIN + 20. - scale * f64::from(l),
                    FIRST_BASELINE + ROW_PITCH * i as f64,
                ],
                // Placed on the page already: one origin for every line.
                Some(_) => [MARGIN + 20. - scale * f64::from(page.0), FIRST_BASELINE],
            };
            let project = |x: f32, y: f32| {
                view.project([
                    origin[0] + scale * f64::from(x),
                    origin[1] + scale * f64::from(y),
                ])
            };
            boxes.extend(raster::draw(
                &doc,
                &ann,
                truth,
                project,
                &view,
                paper.pen_width,
                &mut mask,
            )?);
            let path = format!("{stem}-{i:02}.inkml");
            fs::write(out.join(&path), &xml[i])?;
            sources.push(json!({
                "inkml": path, "sha256": sha256(&xml[i]), "chars": [start, boxes.len()],
                "origin": origin, "baseline": [project(l, 0.), project(r, 0.)],
                "centreline_quad": [project(l,t), project(r,t), project(r,b), project(l,b)]
            }));
        }
        let pixels = paper.expose(&view, &mask, &mut rng);
        let path = format!("{stem}.png");
        let foreground = format!("{stem}-mask.png");
        save(&out.join(&path), &view, png::ColorType::Rgb, &pixels)?;
        save(
            &out.join(&foreground),
            &view,
            png::ColorType::Grayscale,
            &mask,
        )?;
        let mut record = json!({
            "path": path, "mask": foreground, "unit": if self.lines == 1 {"line"} else {"page"},
            "width": view.width, "height": view.height,
            "rgb_sha256": hex::encode(Sha256::digest(&pixels)),
            "render_seed": render_seed, "paper": paper, "view": view, "scale": scale,
            "text": text, "boxes": boxes, "lines": sources
        });
        if let Some(style) = layout {
            let mut drawn = serde_json::Map::new();
            for (key, value) in [
                ("line_spacing", Some(style.line_spacing)),
                ("line_spacing_sd", Some(style.line_spacing_sd)),
                ("margin_drift", Some(style.margin_drift)),
                ("margin_sd", Some(style.margin_sd)),
                ("baseline_bow", Some(style.baseline_bow)),
                ("word_offset_sd", Some(style.word_offset_sd)),
                ("size_along_line", Some(style.size_along_line)),
                ("size_down_page", Some(style.size_down_page)),
            ] {
                drawn.insert(key.into(), json!(value));
            }
            // The line InkML files stay as the engine wrote them; the image
            // is the page laid out from them.
            record["page_layout"] = json!({ "drawn": drawn, "defaults": style.defaults });
        }
        Ok(record)
    }
}

fn save(path: &Path, view: &raster::View, color: png::ColorType, bytes: &[u8]) -> Result<()> {
    let mut encoder = png::Encoder::new(
        fs::File::create(path)?,
        view.width as u32,
        view.height as u32,
    );
    encoder.set_color(color);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(bytes)?;
    writer.finish()?;
    Ok(())
}

/// M7.6: can a reader tell how the writer crossed a t, even given the text?
#[test]
fn four_gestures_share_one_image() {
    use inkcommons_cursive::{export_inkml, layout_french_hand, FrenchHand::Ecole, FrenchStyle};
    use inkcommons_gesture::{compare, Bar, Kind, Settings, Status};

    // An explicit crossbar direction makes a reversed bar a finding.
    let mut strict = Settings::default();
    strict.writer.crossbar = Some(Bar::LeftToRight);

    let original =
        layout_french_hand("t", 7, &Ecole.pen(), &FrenchStyle::default(), Ecole).unwrap();
    let bar = original.iter().rposition(|p| p.pen_down == 0).unwrap();
    let view = raster::View::new([96., 110.], 0., [0., 0.]);
    let mut reference = None;
    for (bar_first, reversed) in [(false, false), (false, true), (true, false), (true, true)] {
        let mut points = original.clone();
        if reversed {
            points[bar..].reverse();
            points[bar].pen_down = 0;
            points.last_mut().unwrap().pen_down = 1;
        }
        if bar_first {
            points.rotate_left(bar);
        }
        for (i, p) in points.iter_mut().enumerate() {
            p.time_ms = i as f64;
        }
        let xml = export_inkml("t", &points, Ecole.name(), 7, "fr").unwrap();
        let (doc, ann) = profile::read(&xml).unwrap();
        let report = compare(&doc.ink, "t", &ann.truth_spans, Ecole, 7, &strict).unwrap();
        let row = &report.characters[0];
        assert_eq!(row.status, Status::Compared);
        assert!(row.shape_distance.unwrap() < 0.001);
        let flagged = |kind| row.findings.iter().any(|f| f.kind == kind);
        assert_eq!(flagged(Kind::StrokeOrder), bar_first);
        assert_eq!(flagged(Kind::StrokeDirection), reversed);

        let mut rng = Rng::with_seed(42);
        let paper = Paper::sample(Some(Ruling::Plain), Some(Capture::Clean), &mut rng);
        let mut mask = vec![0; view.width * view.height];
        let boxes = raster::draw(
            &doc,
            &ann,
            "t",
            |x, y| {
                [
                    40. + 32. * f64::from(x),
                    FIRST_BASELINE + 32. * f64::from(y),
                ]
            },
            &view,
            paper.pen_width,
            &mut mask,
        )
        .unwrap();
        let [left, top, right, bottom] = boxes[0].unwrap();
        assert!(left > 0 && top > 0 && right < view.width && bottom < view.height);
        assert!(mask.contains(&255));
        let rgb = paper.expose(&view, &mask, &mut rng);
        if let Some(first) = &reference {
            assert!(first == &rgb, "bar_first={bar_first}, reversed={reversed}");
        } else {
            reference = Some(rgb);
        }
    }
}
