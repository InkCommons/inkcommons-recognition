//! Frozen M7.4 test only. See eval/reports/m7.6b-graph-recovery.md.
mod geometry;

use inkcommons_eval::metrics::Variant;
use inkcommons_gesture::{compare, compare_text, FrenchHand, Settings, Status};
use inkcommons_inkml::profile;
use inkcommons_recognizer::{
    decode::BeamOptions, offline::OfflineRecognizer, v2::ImageSource, CtcRecognizer, Ink, Options,
    Point,
};
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    env, fs,
    io::{BufReader, Write},
    path::{Path, PathBuf},
    time::Instant,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Deserialize)]
struct View {
    centre: [f64; 2],
    sin: f64,
    cos: f64,
    tilt: [f64; 2],
    offset: [f64; 2],
    width: u32,
    height: u32,
}

#[derive(Deserialize)]
struct Source {
    origin: [f64; 2],
    inkml: String,
    sha256: String,
}

#[derive(Deserialize)]
struct Line {
    id: u64,
    path: String,
    rgb_sha256: String,
    text: String,
    scale: f64,
    view: View,
    lines: [Source; 1],
    paper: Value,
}

impl Line {
    // M7.3 raster::View::project. Never feed pose or scale to the tracer.
    fn project(&self, p: Point) -> Point {
        let v = &self.view;
        let [u, w] = self.lines[0].origin;
        let x = u + self.scale * f64::from(p.x) - v.centre[0];
        let y = w + self.scale * f64::from(p.y) - v.centre[1];
        let d = 1. + v.tilt[0] * x + v.tilt[1] * y;
        Point::new(
            (v.offset[0] + (v.cos * x - v.sin * y) / d) as f32,
            (v.offset[1] + (v.sin * x + v.cos * y) / d) as f32,
        )
    }

    fn rgb(&self, root: &Path) -> Result<Vec<u8>> {
        let mut reader = png::Decoder::new(BufReader::new(fs::File::open(root.join(&self.path))?))
            .read_info()?;
        let mut rgb = vec![0; (3 * self.view.width * self.view.height) as usize];
        let info = reader.next_frame(&mut rgb)?;
        if (info.width, info.height, info.color_type, info.bit_depth)
            != (
                self.view.width,
                self.view.height,
                png::ColorType::Rgb,
                png::BitDepth::Eight,
            )
            || hash(&rgb) != self.rgb_sha256
        {
            return Err("invalid M7.4 RGB input".into());
        }
        Ok(rgb)
    }
}

fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn score(text: &str, hyp: &str) -> Value {
    let (c, w) = Variant::Strict.score(text, hyp);
    json!({"text":hyp,"chars":c.reference,"words":w.reference,"ce":c.errors,"we":w.errors})
}

struct Readers {
    online: CtcRecognizer,
    offline: OfflineRecognizer,
}

impl Readers {
    fn run(&self, root: &Path, out: &Path, lang: &str, row: Line) -> Result<Value> {
        let rgb = row.rgb(root)?;
        let (width, height) = (row.view.width, row.view.height);
        let start = Instant::now();
        let recovered = inkcommons_trace::trace(&rgb, width as usize, height as usize)?;
        let micros = start.elapsed().as_micros();
        let inferred = profile::read(&recovered)?.0.ink;
        fs::write(out.join(format!("{}.inkml", row.id)), &recovered)?;

        let source = &row.lines[0];
        let xml = fs::read_to_string(root.join(&source.inkml))?;
        if hash(xml.as_bytes()) != source.sha256 {
            return Err("InkML checksum mismatch".into());
        }
        let (doc, ann) = profile::read(&xml)?;
        if ann.truth.as_ref() != Some(&row.text) {
            return Err("reference text mismatch".into());
        }
        let mut projected = doc.ink.clone();
        for p in projected.strokes.iter_mut().flat_map(|s| &mut s.points) {
            *p = row.project(*p);
        }

        let options = Options {
            languages: vec![lang.into()],
            max_candidates: 1,
            ..Default::default()
        };
        let online = |ink: &Ink| -> Result<Value> {
            let r = self.online.recognize_greedy(ink, &options)?;
            Ok(score(&row.text, r.best().map_or("", |c| &c.text)))
        };
        let image = ImageSource {
            id: row.id.to_string(),
            revision: "1".into(),
            width,
            height,
            orientation: 0,
        };
        let greedy = BeamOptions {
            width: 1,
            max_candidates: 1,
            ..Default::default()
        };
        let direct = self.offline.recognize(&rgb, &image, lang, greedy)?;
        let original = online(&doc.ink)?;
        let camera = online(&projected)?;
        let graph = online(&inferred)?;

        // Transcript-assisted M5.3 is a separate diagnostic. Only count
        // characters with actual matched strokes on both sides.
        let hand = ann
            .hand
            .as_deref()
            .and_then(FrenchHand::from_name)
            .ok_or("missing hand")?;
        let seed = ann.seed.ok_or("missing seed")?;
        let preset = Settings::default();
        let a = compare(&doc.ink, &row.text, &ann.truth_spans, hand, seed, &preset)?;
        let b = compare_text(&inferred, &row.text, &self.online, hand, seed, &preset)?;
        let mut matches = 0;
        let mut same_order = 0;
        let mut same_direction = 0;
        let mut multi = 0;
        let mut compared = 0;
        for (x, y) in a.characters.iter().zip(&b.characters) {
            compared += usize::from(y.status == Status::Compared);
            if !x.matches.is_empty() && !y.matches.is_empty() {
                matches += 1;
                multi += usize::from(x.matches.len() > 1);
                let assignment = |m: &inkcommons_gesture::StrokeMatch| m.model_stroke;
                let reversals = |c: &inkcommons_gesture::Character| {
                    let mut flags: Vec<_> = c
                        .matches
                        .iter()
                        .filter(|m| m.reversed)
                        .map(assignment)
                        .collect();
                    flags.sort_unstable();
                    flags
                };
                same_direction += usize::from(reversals(x) == reversals(y));
                same_order += usize::from(
                    x.matches.len() > 1
                        && x.matches
                            .iter()
                            .map(assignment)
                            .eq(y.matches.iter().map(assignment)),
                );
            }
        }
        Ok(json!({
            "id":row.id,"lang":lang,"capture":row.paper["capture"],"ruling":row.paper["ruling"],
            "us":micros,"text":row.text,"true_count":doc.ink.strokes.len(),"count":inferred.strokes.len(),
            "to_graph":geometry::chamfer(&projected,&inferred),"to_true":geometry::chamfer(&inferred,&projected),
            "motion":geometry::motion(&inferred,&projected,&ann.truth_spans),
            "linked":ann.truth_spans.len(),"compared":compared,"matched":matches,"matched_multi":multi,
            "same_order":same_order,"same_direction":same_direction,
            "original":original,"camera":camera,"graph":graph,
            "direct":score(&row.text,direct.candidates.first().map_or("",|c| &c.text)),
            "inferred_sha256":hash(recovered.as_bytes())
        }))
    }
}

fn main() -> Result<()> {
    let args: Vec<PathBuf> = env::args_os().skip(1).map(PathBuf::from).collect();
    let [root, online, offline, out] = args.as_slice() else {
        return Err("usage: recovery CORPUS ONLINE_DIR OFFLINE_DIR NEW_OUTPUT_DIR".into());
    };
    let load = |p: &Path| -> Result<_> {
        Ok((
            fs::read(p.join("model.safetensors"))?,
            fs::read(p.join("model.alphabet.txt"))?,
        ))
    };
    let (w, a) = load(online)?;
    let (v, b) = load(offline)?;
    let readers = Readers {
        online: CtcRecognizer::from_bytes(&w, &a)?,
        offline: OfflineRecognizer::from_bytes(&v, &b)?,
    };
    fs::create_dir(out)?;
    let mut results = fs::File::create(out.join("lines.jsonl"))?;
    let mut indexes = json!({});
    for (lang, expected) in [
        (
            "fr",
            "d904fd9e631815b82ee3978c80cecbb199c805fedd09ae9f03d70a4588fb0660",
        ),
        (
            "en",
            "425f5f8e07a27a49741b8c4ba2f511ce0804754760cee72a3c354ca8c5b3df37",
        ),
    ] {
        let index = fs::read_to_string(root.join("test").join(lang).join("index.jsonl"))?;
        if hash(index.as_bytes()) != expected {
            return Err(format!("expected frozen M7.4 test index for {lang}").into());
        }
        indexes[lang] = json!(expected);
        for line in index.lines() {
            let row: Line = serde_json::from_str(line)?;
            let id = row.id;
            let record = readers
                .run(root, out, lang, row)
                .map_err(|e| format!("line {id}: {e}"))?;
            writeln!(results, "{record}")?;
        }
    }
    let run = json!({
        "version":env!("CARGO_PKG_VERSION"),"experiment":"M7.6b","decoder":"greedy",
        "corpus":root,"manifest_sha256":hash(&fs::read(root.join("manifest.json"))?),"indexes":indexes,
        "online":[online,hash(&w),hash(&a)],"offline":[offline,hash(&v),hash(&b)],
        "lock_sha256":hash(include_bytes!("../../../../Cargo.lock")),
        "source_sha256":[hash(include_bytes!("../../src/lib.rs")),hash(include_bytes!("../../src/graph.rs")),
            hash(include_bytes!("main.rs")),hash(include_bytes!("geometry.rs"))],
        "results_sha256":hash(&fs::read(out.join("lines.jsonl"))?)
    });
    fs::write(out.join("manifest.json"), serde_json::to_vec_pretty(&run)?)?;
    Ok(())
}
