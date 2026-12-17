//! M7.3 RGB inputs only. Never read masks, boxes or source ink.
use crate::{sha256, CliResult as Result};
use inkcommons_recognizer::offline::image_features;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io::{BufWriter, Write};
use std::path::{Component, Path};

#[derive(Deserialize)]
pub struct Line {
    pub id: u64,
    pub path: String,
    pub text: String,
    pub rgb_sha256: String,
    pub width: u32,
    pub height: u32,
    hand: String,
    writer: String,
    unit: String,
}

impl Line {
    pub fn rgb(&self, corpus: &Path) -> Result<Vec<u8>> {
        let mut reader = png::Decoder::new(std::io::BufReader::new(fs::File::open(
            corpus.join(&self.path),
        )?))
        .read_info()?;
        let info = reader.info();
        if (info.width, info.height) != (self.width, self.height)
            || info.color_type != png::ColorType::Rgb
            || info.bit_depth != png::BitDepth::Eight
            || self.width > 4096
            || self.height > 512
        {
            return Err("invalid RGB line".into());
        }
        let mut bytes = vec![0; (3 * self.width * self.height) as usize];
        let frame = reader.next_frame(&mut bytes)?;
        if frame.buffer_size() != bytes.len() || sha256(&bytes) != self.rgb_sha256 {
            return Err("RGB checksum mismatch".into());
        }
        Ok(bytes)
    }
}

pub struct Corpus {
    pub groups: BTreeMap<String, Vec<Line>>,
    hashes: BTreeMap<String, String>,
}

pub fn inspect(root: &Path, manifest: &Value) -> Result<Corpus> {
    if manifest["version"] != 1
        || manifest["images"]["format"] != "inksynth-regions-0"
        || manifest["images"]["options"]["lines"] != 1
    {
        return Err("expected an M7.3 line manifest".into());
    }
    let mut ids = HashSet::new();
    let mut writers = BTreeMap::new();
    let mut groups = BTreeMap::new();
    let mut hashes = BTreeMap::new();
    for split in ["train", "valid", "test"] {
        for lang in ["fr", "en"] {
            let key = format!("{split}/{lang}");
            let index = fs::read_to_string(root.join(&key).join("index.jsonl"))?;
            let mut rows = vec![];
            for line in index.lines() {
                let row: Line = serde_json::from_str(line)?;
                let path = Path::new(&row.path);
                if row.unit != "line"
                    || row.text.is_empty()
                    || row.text.contains(['\n', '\r'])
                    || !path.starts_with(&key)
                    || !path.components().all(|c| matches!(c, Component::Normal(_)))
                    || manifest["hands"][&row.hand] != split
                    || !ids.insert(row.id)
                    || *writers.entry(row.writer.clone()).or_insert(split) != split
                {
                    return Err(format!("invalid line or split overlap for {}", row.id).into());
                }
                rows.push(row);
            }
            if rows.is_empty() || manifest["counts"][&key] != rows.len() {
                return Err(format!("incomplete index {key}").into());
            }
            hashes.insert(key.clone(), sha256(index.as_bytes()));
            groups.insert(key, rows);
        }
    }
    if manifest["samples"] != ids.len() {
        return Err("incomplete corpus".into());
    }
    Ok(Corpus { groups, hashes })
}

pub fn prepare(root: &Path, out: &Path) -> Result<()> {
    let source = fs::read(root.join("manifest.json"))?;
    let manifest: Value = serde_json::from_slice(&source)?;
    let corpus = inspect(root, &manifest)?;
    fs::create_dir(out)?;
    let mut hashes = BTreeMap::new();
    for split in ["train", "valid"] {
        let file = out.join(format!("{split}.bin"));
        let mut buf = BufWriter::new(fs::File::create(&file)?);
        for lang in ["fr", "en"] {
            for row in &corpus.groups[&format!("{split}/{lang}")] {
                let rgb = row.rgb(root)?;
                let frames = image_features(&rgb, row.width as usize, row.height as usize)?;
                writeln!(buf, "{}\t{}", frames.len(), row.text)?;
                for x in frames.as_flattened() {
                    buf.write_all(&x.to_le_bytes())?;
                }
            }
        }
        buf.flush()?;
        hashes.insert(split, sha256(&fs::read(file)?));
    }
    let run = json!({"inkrec":env!("CARGO_PKG_VERSION"),"features":"rgb-strip-v1","corpus":root,
        "manifest_sha256":sha256(&source),"texts_sha256":manifest["texts_sha256"],
        "indexes":corpus.hashes,"counts":manifest["counts"],"sha256":hashes});
    fs::write(out.join("manifest.json"), serde_json::to_vec_pretty(&run)?)?;
    Ok(())
}
