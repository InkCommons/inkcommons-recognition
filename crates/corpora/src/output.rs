use crate::{hash, iam, input::pairs, Inputs, Result};
use inkcommons_inkml::profile;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::Write;
use std::path::Path;

const SHARD: usize = 250;
pub const SEED: u64 = 1729;

#[derive(Clone, Copy)]
pub struct Point {
    pub x: f64,
    pub y: f64,
    pub ms: f64,
    pub pressure: Option<f64>,
}

pub struct Sample<'a> {
    pub writer: &'a str,
    pub language: Option<&'a str>,
    pub unit: &'a str,
    pub truth: &'a str,
    pub strokes: Vec<&'a [Point]>,
    pub metadata: Value,
    pub form: Option<&'a str>,
}

// Generic inkml::write rounds and fills missing channels. Encode only the
// measured channels here, then let the profile API validate and add metadata.
fn encode(sample: &Sample, hand: &str, language: &str, source: String) -> Result<String> {
    let first = sample
        .strokes
        .first()
        .and_then(|s| s.first())
        .ok_or("empty ink")?;
    let mut xml = String::from(
        r#"<ink xmlns="http://www.w3.org/2003/InkML">
  <traceFormat>
    <channel name="X" type="decimal"/>
    <channel name="Y" type="decimal"/>
    <channel name="T" type="decimal" units="ms"/>
"#,
    );
    if first.pressure.is_some() {
        xml.push_str("    <channel name=\"F\" type=\"decimal\"/>\n");
    }
    xml.push_str("  </traceFormat>\n");
    let mut previous = first.ms;
    for stroke in &sample.strokes {
        xml.push_str("  <trace>");
        for (i, p) in stroke.iter().enumerate() {
            if p.pressure.is_some() != first.pressure.is_some() || p.ms < previous {
                return Err("inconsistent pressure channel or decreasing time".into());
            }
            previous = p.ms;
            if i != 0 {
                xml.push_str(", ");
            }
            write!(xml, "{} {} {}", p.x, p.y, p.ms - first.ms)?;
            if let Some(f) = p.pressure {
                write!(xml, " {f}")?;
            }
        }
        xml.push_str("</trace>\n");
    }
    xml.push_str("</ink>\n");
    Ok(profile::update(&xml, |p| {
        p.hand = Some(hand.into());
        p.source = Some(source);
        p.language = Some(language.into());
        p.truth = Some(sample.truth.into());
    })?)
}

pub fn partition(hand: &str) -> &'static str {
    let digest = Sha256::digest(format!("{SEED}:{hand}"));
    match u64::from_be_bytes(digest[..8].try_into().unwrap()) % 10 {
        8 => "valid",
        9 => "test",
        _ => "train",
    }
}

pub struct Corpus<'a> {
    out: &'a Path,
    id: &'a str,
    format: &'a str,
    language: &'a str,
    axis: &'a str,
    official: Option<BTreeMap<String, String>>,
    links: BTreeMap<String, String>,
    hands: BTreeMap<String, String>,
    counts: BTreeMap<String, usize>,
    samples: usize,
}

impl<'a> Corpus<'a> {
    pub fn new(
        out: &'a Path,
        id: &'a str,
        format: &'a str,
        language: &'a str,
        axis: &'a str,
        official: bool,
        inputs: &mut Inputs,
    ) -> Result<Self> {
        let official = if !official {
            None
        } else if format == "iam-ondb" {
            Some(iam::splits(inputs)?)
        } else {
            Some(pairs(&inputs.read("splits.tsv")?)?)
        };
        let links = if inputs.has("writer-keys.tsv") {
            pairs(&inputs.read("writer-keys.tsv")?)?
        } else {
            BTreeMap::new()
        };
        fs::create_dir_all(out.parent().ok_or("expected new output directory")?)?;
        fs::create_dir(out)?;
        Ok(Self {
            out,
            id,
            format,
            language,
            axis,
            official,
            links,
            hands: BTreeMap::new(),
            counts: BTreeMap::new(),
            samples: 0,
        })
    }

    /// Samples emitted so far: the id of the next one.
    pub fn samples(&self) -> usize {
        self.samples
    }

    pub fn writer_key(&self, writer: &str) -> String {
        match self.links.get(writer) {
            Some(key) => hash(format!("linked\0{key}")),
            None => hash(format!("dataset\0{}\0{writer}", self.id)),
        }
    }

    pub fn emit(&mut self, sample: Sample) -> Result<()> {
        if matches!(sample.writer, "" | "?") || sample.writer.contains(char::is_whitespace) {
            return Err("missing or ambiguous writer id".into());
        }
        let hand = self.writer_key(sample.writer);
        let split = match &self.official {
            Some(map) => map
                .get(sample.form.unwrap_or(sample.writer))
                .ok_or("missing official split assignment")?
                .as_str(),
            None => partition(&hand),
        };
        if !matches!(split, "train" | "valid" | "test") {
            return Err("invalid official split".into());
        }
        if self
            .hands
            .insert(hand.clone(), split.into())
            .is_some_and(|s| s != split)
        {
            return Err("writer overlap in official splits".into());
        }
        let language = sample.language.unwrap_or(self.language);
        let source = json!({"dataset": self.id, "format": self.format, "writer": hand,
                            "unit": sample.unit, "y_axis": self.axis, "capture": sample.metadata});
        // Profile validation checks the language tag before it becomes a path component.
        let xml = encode(&sample, &hand, language, source.to_string())?;
        let group = format!("{split}/{language}");
        let count = self.counts.entry(group.clone()).or_default();
        let dir = format!("{group}/{:05}", *count / SHARD);
        if *count % SHARD == 0 {
            fs::create_dir_all(self.out.join(&dir))?;
        }
        let id = self.samples;
        let path = format!("{dir}/{id:08}.inkml");
        fs::write(self.out.join(&path), xml)?;
        let row = json!({"id":id,"path":path,"writer":hand,"hand":hand,
                        "unit":sample.unit,"reference_version":1});
        let mut index = File::options()
            .create(true)
            .append(true)
            .open(self.out.join(group).join("index.jsonl"))?;
        writeln!(index, "{row}")?;
        *count += 1;
        self.samples += 1;
        Ok(())
    }

    pub fn finish(self, source: Value, inputs: &Inputs) -> Result<usize> {
        if self.samples == 0 {
            return Err("no labelled samples".into());
        }
        let algorithm = if self.official.is_some() {
            "official, checked for writer overlap"
        } else {
            "SHA-256(seed:hand), first u64 big-endian mod 10, 8/1/1 train/valid/test"
        };
        let manifest = json!({
            "version":1,"generator":env!("CARGO_PKG_VERSION"),"converter":"inkcorpus",
            "format":self.format,"sources":[source],"inputs_sha256":inputs.fingerprint()?,
            "samples":self.samples,"counts":self.counts,"hands":self.hands,
            "split_algorithm":algorithm,
            "config":{"shard_size":SHARD,"split_seed":self.official.is_none().then_some(SEED),
                      "language":self.language,"y_axis":self.axis,"linked_writers":self.links.len()}
        });
        fs::write(
            self.out.join("manifest.json"),
            serde_json::to_vec_pretty(&manifest)?,
        )?;
        Ok(self.samples)
    }
}
