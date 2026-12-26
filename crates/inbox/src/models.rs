//! Pinned model bundles for the analysis of captures, in a local cache
//! directory set in the configuration (`[analysis] model_cache`).
//!
//! The service itself never downloads anything. `inkinbox models fetch`
//! downloads the pinned files from the Hugging Face Hub with `curl`, at a
//! pinned revision, and keeps a file only if its SHA-256 is the pinned one.
//! `inkinbox models import` reuses local copies, matched by SHA-256 alone.
//! Every analysis checks the hashes again before loading.
//!
//! Layout: `<model_cache>/<tag>/<path in the Hub repository>`.
use crate::util;
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const HUB_REPO: &str = "InkCommons/inkcommons-recognition-preview";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    /// CTC line model with its LMs (`model.safetensors`, `lm/…`).
    Line,
    /// Maths stroke model (`math/pairs.*`, `math/context.*`).
    Math,
    /// LaTeX token prior for rescoring maths readings (M8.11c).
    Prior,
}

/// One pinned bundle.
#[derive(Debug)]
pub struct Pinned {
    /// Hub tag, also the name in the cache and in the configuration.
    pub tag: &'static str,
    /// Hub commit the files are fetched at: the commit a tag points to
    /// (`api/models/<repo>/revision/<tag>`), not the annotated tag object the
    /// refs API lists. Empty while the files are not on the Hub (then
    /// `inkinbox models import` only). The SHA-256 of every file is pinned too.
    pub revision: &'static str,
    pub family: Family,
    /// Path in the Hub repository and SHA-256.
    pub files: &'static [(&'static str, &'static str)],
}

const LMS: [(&str, &str); 3] = [
    (
        "lm/fr-4.lm",
        "34f6780021750194f4d3807ec12df0dd698030660124cb261b4f5cd8b59b6474",
    ),
    (
        "lm/en-4.lm",
        "2d53e7af2e08c7309b2a335cd645fda1766395a162db6f207e69aa1bbe3539d3",
    ),
    (
        "lm/math-5.lm",
        "4d4607c26bf40c029b440164eb86262c3db4a579b1a44d5a71d0f914df3fa25d",
    ),
];
const ALPHABET: (&str, &str) = (
    "model.alphabet.txt",
    "ed1260366d9dd503af7c00ec5aea8cbc778be2aff827bd29d033bdeefc9ccc76",
);

/// Every bundle `inkinbox` knows. Adding one is a code change, reviewed.
pub const PINNED: &[Pinned] = &[
    Pinned {
        tag: "m2.8-preview",
        revision: "9bb76c002674b0dd09ab7f14e42d3b50bf4daeca",
        family: Family::Line,
        files: &[
            (
                "model.safetensors",
                "1dba15855c0857e03d73d835f5e6ba1c6c1e04087c786ee0942fd7948860fdd3",
            ),
            ALPHABET,
            LMS[0],
            LMS[1],
            LMS[2],
        ],
    },
    // M2.9, delayed arm, seed 27 (eval/reports/m2.9-real-delayed-marks.md),
    // tag m2.9-preview.
    // Same alphabet and LMs as M2.8.
    Pinned {
        tag: "m2.9-preview",
        revision: "de5948a364cc02f1810d943100232207c6586239",
        family: Family::Line,
        files: &[
            (
                "model.safetensors",
                "a9fca0f86f48871a7b47e6655a3ba1accc2a3a75f8ec8b1015244eaf57613106",
            ),
            ALPHABET,
            LMS[0],
            LMS[1],
            LMS[2],
        ],
    },
    // M2.10, arm r30, seed 7 (eval/reports/m2.10-real.md), tag m2.10-preview:
    // the M2.9 preview fine-tuned with 30 % real ink of one writer.
    // Same alphabet and LMs as M2.9.
    Pinned {
        tag: "m2.10-preview",
        revision: "c864e49dde807e672387cb8f9a6e5f5ab3cf75cf",
        family: Family::Line,
        files: &[
            (
                "model.safetensors",
                "5c3a2c1097428c2fbae88b7da9ba7a6939bca05f2740de89235ceb3bdb46e354",
            ),
            ALPHABET,
            LMS[0],
            LMS[1],
            LMS[2],
        ],
    },
    Pinned {
        tag: "m8.11-math-preview",
        revision: "28e3724d979ec36786a3932243dabdf2bb0dfc29",
        family: Family::Math,
        files: &[
            (
                "math/pairs.safetensors",
                "a4c94cee3672e9d768202de88d7a187dcdce8eb6d59caee8ab685374fd83c835",
            ),
            (
                "math/pairs.alphabet.txt",
                "548ed5d1cd284e9f3a1cc9ce0e83b2026a62e307a8e77ea069587d5cc4af6fa1",
            ),
            (
                "math/context.safetensors",
                "11b595ce2f779653f398550ef9be3ef8fc01a90273a6402e58bc802c6964fe8a",
            ),
            (
                "math/context.alphabet.txt",
                "446ad6989706cd0ecbbc0d47a9ec737f2c126b1a075790f787d323490e905dd2",
            ),
        ],
    },
    // M8.11d, arm r05, seed 9 (eval/reports/m8.11d-real.md), tag
    // m8.11d-math-preview: the M8.11 preview fine-tuned with 5 % real ink.
    // Same alphabets as m8.11-math-preview.
    Pinned {
        tag: "m8.11d-math-preview",
        revision: "965393b16ddd5ee1591a12df9d3378c16bbe3893",
        family: Family::Math,
        files: &[
            (
                "math/pairs.safetensors",
                "16fae4516f05b28568a30eced6445c4ac517b7e3b2c36091f97a08a3d20dfe4f",
            ),
            (
                "math/pairs.alphabet.txt",
                "548ed5d1cd284e9f3a1cc9ce0e83b2026a62e307a8e77ea069587d5cc4af6fa1",
            ),
            (
                "math/context.safetensors",
                "d75180d6e02f5bb99cf072cd2a3506c3abe8f1d30ca1fad75fbb84b6d7e61367",
            ),
            (
                "math/context.alphabet.txt",
                "446ad6989706cd0ecbbc0d47a9ec737f2c126b1a075790f787d323490e905dd2",
            ),
        ],
    },
    // M8.17b, arm b1, seed 8 (eval/reports/m8.17b-xcross.md), tag
    // m8.17b-math-preview: the open-hook z read as z, the crossed x kept as x
    // (docs/models/m8.17b-math-preview.md). Same alphabets as
    // m8.11-math-preview.
    Pinned {
        tag: "m8.17b-math-preview",
        revision: "56804514768d5feb3caf48ef6794565599086eb6",
        family: Family::Math,
        files: &[
            (
                "math/pairs.safetensors",
                "31b73ab5d33b2b3c1d23a02c3bd396bc56e9f58e28411df89945ec5f701ce257",
            ),
            (
                "math/pairs.alphabet.txt",
                "548ed5d1cd284e9f3a1cc9ce0e83b2026a62e307a8e77ea069587d5cc4af6fa1",
            ),
            (
                "math/context.safetensors",
                "7ee3564db9e4b963fd14c2f403efb5c487a3498e1a11d2d389405f716bfcb004",
            ),
            (
                "math/context.alphabet.txt",
                "446ad6989706cd0ecbbc0d47a9ec737f2c126b1a075790f787d323490e905dd2",
            ),
        ],
    },
    // M8.11c LaTeX token prior (eval/thresholds/m8.11c-rescoring.toml), built by
    // `inkrec math-prior` from the synthetic math-v1 train split; Hub tag
    // m8.11c-math-prior. Used with every maths model above.
    Pinned {
        tag: "m8.11c-math-prior",
        revision: "07f9c01ca7fc053c8cab7d34a27f258d58683a3c",
        family: Family::Prior,
        files: &[(
            "math/latex-prior.tsv",
            "8ef33c4a25c53f2e814130323d3a52198dbd597af9a6c2fca18e134bbcac4dd6",
        )],
    },
];

pub fn pinned(tag: &str) -> Option<&'static Pinned> {
    PINNED.iter().find(|p| p.tag == tag)
}

/// SHA-256 of a file, streamed.
pub fn file_sha256(path: &Path) -> std::io::Result<String> {
    let mut file = fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex::encode(hasher.finalize()))
}

/// A bundle whose every file is present and has its pinned SHA-256.
#[derive(Clone, Debug)]
pub struct Verified {
    pub tag: &'static str,
    pub revision: &'static str,
    pub family: Family,
    pub dir: PathBuf,
}

impl Verified {
    pub fn path(&self, file: &str) -> PathBuf {
        self.dir.join(file)
    }

    /// SHA-256 of the weights, short form, for reports.
    pub fn weights_sha256(&self) -> &'static str {
        pinned(self.tag)
            .and_then(|p| {
                p.files
                    .iter()
                    .find(|(f, _)| f.ends_with(".safetensors") || f.ends_with(".tsv"))
            })
            .map(|(_, s)| *s)
            .unwrap_or_default()
    }
}

/// Check one bundle in the cache.
pub fn verify(cache: &Path, tag: &str) -> Result<Verified, String> {
    let p = pinned(tag).ok_or_else(|| format!("unknown model {tag:?}"))?;
    let dir = cache.join(p.tag);
    for (file, sum) in p.files {
        let path = dir.join(file);
        match file_sha256(&path) {
            Ok(s) if s == *sum => {}
            Ok(_) => return Err(format!("{tag}: {file} does not have the pinned SHA-256")),
            Err(_) => {
                return Err(format!(
                    "{tag}: {file} missing; run `inkinbox models fetch {tag}` or `inkinbox models import`"
                ))
            }
        }
    }
    Ok(Verified {
        tag: p.tag,
        revision: p.revision,
        family: p.family,
        dir,
    })
}

/// Status of every pinned bundle, for the page and `inkinbox models status`.
pub fn status(cache: Option<&Path>) -> serde_json::Value {
    let rows: Vec<serde_json::Value> = PINNED
        .iter()
        .map(|p| {
            let state = match cache {
                None => Err("no model_cache in the configuration".to_string()),
                Some(c) => verify(c, p.tag).map(|_| ()),
            };
            serde_json::json!({
                "tag": p.tag,
                "revision": p.revision,
                "family": match p.family { Family::Line => "line", Family::Math => "math", Family::Prior => "prior" },
                "ready": state.is_ok(),
                "problem": state.err(),
            })
        })
        .collect();
    serde_json::Value::Array(rows)
}

fn place(dir: &Path, file: &str) -> Result<PathBuf, String> {
    let target = dir.join(file);
    if let Some(parent) = target.parent() {
        util::private_dir(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    Ok(target)
}

/// Download the missing or wrong files of a bundle with `curl`, keeping a
/// file only if its SHA-256 is pinned. Prints one line per file.
pub fn fetch(cache: &Path, tag: &str) -> Result<(), String> {
    let p = pinned(tag).ok_or_else(|| format!("unknown model {tag:?}"))?;
    if p.revision.is_empty() {
        return Err(format!(
            "{tag} is not on the Hub yet: copy it with `inkinbox models import {tag} FILE`"
        ));
    }
    let dir = cache.join(p.tag);
    util::private_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for (file, sum) in p.files {
        let target = place(&dir, file)?;
        if file_sha256(&target).is_ok_and(|s| s == *sum) {
            println!("{tag}/{file}: ok");
            continue;
        }
        let url = format!(
            "https://huggingface.co/{HUB_REPO}/resolve/{}/{file}",
            p.revision
        );
        let tmp = target.with_extension(format!(
            "part-{}",
            util::random_hex(6).map_err(|e| e.to_string())?
        ));
        let status = Command::new("curl")
            .args(["--fail", "--silent", "--show-error", "--location"])
            .args(["--proto", "=https", "--max-filesize", "268435456"])
            .arg("--output")
            .arg(&tmp)
            .arg(&url)
            .status()
            .map_err(|e| format!("cannot run curl: {e}"))?;
        if !status.success() {
            let _ = fs::remove_file(&tmp);
            return Err(format!("{tag}/{file}: download failed ({status})"));
        }
        let got = file_sha256(&tmp).map_err(|e| e.to_string())?;
        if got != *sum {
            let _ = fs::remove_file(&tmp);
            return Err(format!(
                "{tag}/{file}: SHA-256 {got} is not the pinned {sum}; not kept"
            ));
        }
        util::chmod(&tmp, 0o600).map_err(|e| e.to_string())?;
        fs::rename(&tmp, &target).map_err(|e| e.to_string())?;
        println!("{tag}/{file}: fetched and verified");
    }
    Ok(())
}

/// Copy local files into a bundle: each file goes where its SHA-256 is
/// pinned, whatever its name. Returns the number of files placed.
pub fn import(cache: &Path, tag: &str, sources: &[PathBuf]) -> Result<usize, String> {
    let p = pinned(tag).ok_or_else(|| format!("unknown model {tag:?}"))?;
    let dir = cache.join(p.tag);
    util::private_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut placed = 0;
    for source in sources {
        let sum = file_sha256(source).map_err(|e| format!("{}: {e}", source.display()))?;
        let mut used = false;
        for (file, _) in p.files.iter().filter(|(_, s)| *s == sum) {
            let target = place(&dir, file)?;
            let bytes = fs::read(source).map_err(|e| e.to_string())?;
            util::replace(&target, &bytes).map_err(|e| e.to_string())?;
            println!("{tag}/{file}: imported from {}", source.display());
            placed += 1;
            used = true;
        }
        if !used {
            println!(
                "{}: SHA-256 matches no file of {tag}; skipped",
                source.display()
            );
        }
    }
    Ok(placed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_maths_model_is_the_published_m817b_preview() {
        let s = crate::analysis::Settings::default();
        assert_eq!(s.math_model, "m8.17b-math-preview");
        let p = pinned(&s.math_model).unwrap();
        assert_eq!(p.family, Family::Math);
        assert_eq!(p.revision, "56804514768d5feb3caf48ef6794565599086eb6");
        let sum = |f: &str| p.files.iter().find(|(n, _)| *n == f).unwrap().1;
        assert_eq!(
            sum("math/pairs.safetensors"),
            "31b73ab5d33b2b3c1d23a02c3bd396bc56e9f58e28411df89945ec5f701ce257"
        );
        assert_eq!(
            sum("math/context.safetensors"),
            "7ee3564db9e4b963fd14c2f403efb5c487a3498e1a11d2d389405f716bfcb004"
        );
        // Same alphabets as every earlier maths bundle: the readers load it.
        let old = pinned("m8.11d-math-preview").unwrap();
        for f in ["math/pairs.alphabet.txt", "math/context.alphabet.txt"] {
            assert_eq!(sum(f), old.files.iter().find(|(n, _)| *n == f).unwrap().1);
        }
        // The prior stays, and maths captures still read with it.
        assert_eq!(
            s.tags(crate::capture::Kind::Math),
            vec![
                "m8.17b-math-preview".to_string(),
                "m8.11c-math-prior".to_string()
            ]
        );
    }

    #[test]
    fn pins_are_complete_and_well_formed() {
        for p in PINNED {
            assert!(!p.files.is_empty());
            for (file, sum) in p.files {
                assert_eq!(sum.len(), 64, "{}/{file}", p.tag);
                assert!(sum
                    .bytes()
                    .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()));
                assert!(p.revision.len() == 40 || p.revision.is_empty(), "{}", p.tag);
                assert!(!file.starts_with('/') && !file.contains(".."));
            }
        }
        assert!(pinned("m2.8-preview").is_some() && pinned("nope").is_none());
    }

    #[test]
    fn import_places_files_by_hash_and_verify_checks_them() {
        let root =
            std::env::temp_dir().join(format!("inbox-models-{}", util::random_hex(6).unwrap()));
        fs::create_dir_all(&root).unwrap();
        let stray = root.join("stray.bin");
        fs::write(&stray, b"not a model").unwrap();
        assert_eq!(import(&root, "m2.8-preview", &[stray]).unwrap(), 0);
        let err = verify(&root, "m2.8-preview").unwrap_err();
        assert!(err.contains("missing"), "{err}");
        fs::write(root.join("m2.8-preview/model.safetensors"), b"tampered").unwrap();
        let err = verify(&root, "m2.8-preview").unwrap_err();
        assert!(err.contains("pinned SHA-256"), "{err}");
        let _ = fs::remove_dir_all(&root);
    }
}
