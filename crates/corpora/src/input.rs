//! Resolve only regular files in the input inventory. Paths stay local.
use crate::{hash, Result};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub struct Inputs {
    root: PathBuf,
    files: BTreeMap<PathBuf, Option<&'static str>>,
    hashes: BTreeMap<PathBuf, String>,
}

impl Inputs {
    pub fn open(root: &Path) -> Result<Self> {
        let mut files = BTreeMap::new();
        let mut dirs = vec![PathBuf::new()];
        while let Some(dir) = dirs.pop() {
            for entry in fs::read_dir(root.join(&dir))? {
                let entry = entry?;
                let kind = entry.file_type()?;
                let path = dir.join(entry.file_name());
                if kind.is_dir() {
                    dirs.push(path);
                } else if kind.is_file() {
                    files.insert(path, None);
                } else {
                    return Err("links and special files are not allowed in the input tree".into());
                }
            }
        }
        Ok(Self {
            root: root.into(),
            files,
            hashes: BTreeMap::new(),
        })
    }

    // The test switch cannot authorize a directory of user-supplied data.
    pub fn fixtures(format: &str) -> Self {
        macro_rules! bundled {
            ($dir:literal, $($file:literal),+) => {
                BTreeMap::from([$((PathBuf::from($file),
                    Some(include_str!(concat!("../tests/data/", $dir, "/", $file))))),+])
            };
        }
        let files = match format {
            "unipen" => bundled!("unipen", "one.dat", "two.dat", "device.inc", "splits.tsv"),
            "detexify" => bundled!("detexify", "detexify.sql", "symbols.json"),
            "math-capture" => bundled!(
                "math-capture",
                "dev/manifest.json",
                "dev/refs.tsv",
                "dev/formula-0001.inkml",
                "dev/formula-0002.inkml",
                "eval/manifest.json",
                "eval/refs.tsv",
                "eval/formula-0001.inkml",
                "eval/formula-0002.inkml",
                "eval/formula-0003.inkml",
                "licensed/manifest.json",
                "licensed/refs.tsv",
                "licensed/formula-0001.inkml",
                "licensed/formula-0002.inkml",
                "licensed/formula-0003.inkml",
                "unlicensed/manifest.json",
                "unlicensed/refs.tsv",
                "unlicensed/formula-0001.inkml"
            ),
            "multiline-capture" => bundled!(
                "multiline-capture",
                "en/manifest.json",
                "en/refs.tsv",
                "en/lines-0001.inkml",
                "en/lines-0002.inkml",
                "fr/manifest.json",
                "fr/refs.tsv",
                "fr/lines-0001.inkml",
                "fr/lines-0002.inkml",
                "fr/lines-0003.inkml",
                "unlicensed/manifest.json",
                "unlicensed/refs.tsv",
                "unlicensed/lines-0001.inkml"
            ),
            _ => bundled!(
                "iam-ondb",
                "forms.txt",
                "ascii/z99-777q.txt",
                "original/z99-888x.xml",
                "lineStrokes/z99-777q-01.xml",
                "lineStrokes/z99-777q-02.xml",
                "lineStrokes/z99-888x-01.xml",
                "trainset.txt",
                "testset_f.txt"
            ),
        };
        Self {
            root: PathBuf::new(),
            files,
            hashes: BTreeMap::new(),
        }
    }

    pub fn paths(&self, extension: &str) -> Vec<PathBuf> {
        self.files
            .keys()
            .filter(|p| {
                p.extension()
                    .is_some_and(|s| s.eq_ignore_ascii_case(extension))
            })
            .cloned()
            .collect()
    }

    pub fn has(&self, path: impl AsRef<Path>) -> bool {
        self.files.contains_key(path.as_ref())
    }

    pub fn read(&mut self, path: impl AsRef<Path>) -> Result<String> {
        let path = path.as_ref();
        let text = match self.files.get(path).ok_or("missing input file")? {
            Some(data) => data.to_string(),
            None => fs::read_to_string(self.root.join(path))?,
        };
        let digest = hash(&text);
        if self.hashes.get(path).is_some_and(|old| *old != digest) {
            return Err("input changed during conversion".into());
        }
        self.hashes.insert(path.into(), digest);
        Ok(text)
    }

    /// Bytes of a file on disk, such as a ZIP. Bundled fixtures are text only.
    pub fn read_bytes(&mut self, path: impl AsRef<Path>) -> Result<Vec<u8>> {
        let path = path.as_ref();
        let bytes = match self.files.get(path).ok_or("missing input file")? {
            Some(data) => data.as_bytes().to_vec(),
            None => fs::read(self.root.join(path))?,
        };
        let digest = hash(&bytes);
        if self.hashes.get(path).is_some_and(|old| *old != digest) {
            return Err("input changed during conversion".into());
        }
        self.hashes.insert(path.into(), digest);
        Ok(bytes)
    }

    pub fn fingerprint(&self) -> Result<String> {
        Ok(hash(serde_json::to_vec(&self.hashes)?))
    }
}

/// Parse local ID mappings. Never include a raw identifier in public output.
pub fn pairs(text: &str) -> Result<BTreeMap<String, String>> {
    let mut map = BTreeMap::new();
    for line in text
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.starts_with('#'))
    {
        let fields: Vec<_> = line.split_whitespace().collect();
        let [key, value] = fields.as_slice() else {
            return Err("expected two fields per mapping".into());
        };
        if map.insert(key.to_string(), value.to_string()).is_some() {
            return Err("duplicate mapping".into());
        }
    }
    Ok(map)
}
