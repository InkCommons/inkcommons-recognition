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
}

impl Default for Options {
    fn default() -> Self {
        Self {
            lines: 1,
            ruling: None,
            capture: None,
        }
    }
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
        let mut lines = Vec::new();
        for source in xml {
            let (doc, ann) = profile::read(source)?;
            let (l, t, r, b) = doc.ink.bounds().ok_or("empty line")?;
            width = width.max(f64::from(r - l));
            scale = scale
                .min(54. / f64::from((-t).max(0.)))
                .min(36. / f64::from(b.max(0.)));
            lines.push((doc, ann, [l, t, r, b]));
        }
        scale = scale.min(1080. / width);
        let size = [
            (width * scale).ceil() + 100.,
            self.lines as f64 * ROW_PITCH + 10.,
        ];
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
            let origin = [
                MARGIN + 20. - scale * f64::from(l),
                FIRST_BASELINE + ROW_PITCH * i as f64,
            ];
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
        Ok(json!({
            "path": path, "mask": foreground, "unit": if self.lines == 1 {"line"} else {"page"},
            "width": view.width, "height": view.height,
            "rgb_sha256": format!("{:x}", Sha256::digest(&pixels)),
            "render_seed": render_seed, "paper": paper, "view": view, "scale": scale,
            "text": text, "boxes": boxes, "lines": sources
        }))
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
