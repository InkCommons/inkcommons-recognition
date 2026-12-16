//! Checks for `data/datasets.toml`, the register of candidate datasets.

use serde::Deserialize;

pub const STATUSES: [&str; 4] = ["candidate", "reviewing", "approved", "rejected"];
pub const MODES: [&str; 3] = ["online", "offline", "both"];

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub dataset: Vec<Dataset>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Dataset {
    pub id: String,
    pub name: String,
    pub url: String,
    pub mode: String,
    pub languages: Vec<String>,
    pub status: String,
    pub licence: String,
    #[serde(default)]
    pub licence_url: Option<String>,
    #[serde(default)]
    pub checked: Option<String>,
    #[serde(default)]
    pub reviewer: Option<String>,
    #[serde(default)]
    pub notes: String,
}

/// Parse a manifest and return every rule violation found.
pub fn check(source: &str) -> Result<Manifest, Vec<String>> {
    let manifest: Manifest = toml::from_str(source).map_err(|e| vec![e.to_string()])?;
    let mut problems = Vec::new();
    let mut ids = std::collections::HashSet::new();
    for d in &manifest.dataset {
        let at = &d.id;
        if d.id.is_empty()
            || !d
                .id
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        {
            problems.push(format!(
                "{at}: id must use lowercase letters, digits and hyphens"
            ));
        }
        if !ids.insert(d.id.clone()) {
            problems.push(format!("{at}: duplicate id"));
        }
        if !STATUSES.contains(&d.status.as_str()) {
            problems.push(format!("{at}: status must be one of {STATUSES:?}"));
        }
        if !MODES.contains(&d.mode.as_str()) {
            problems.push(format!("{at}: mode must be one of {MODES:?}"));
        }
        if !d.url.starts_with("https://") {
            problems.push(format!("{at}: url must use https"));
        }
        if d.languages.is_empty() {
            problems.push(format!("{at}: list at least one language"));
        }
        if d.status == "approved" {
            if d.licence_url
                .as_deref()
                .is_none_or(|u| !u.starts_with("https://"))
            {
                problems.push(format!("{at}: approved datasets need an https licence_url"));
            }
            if d.checked.as_deref().is_none_or(|c| !is_date(c)) {
                problems.push(format!(
                    "{at}: approved datasets need checked = \"YYYY-MM-DD\""
                ));
            }
            if d.reviewer.as_deref().is_none_or(str::is_empty) {
                problems.push(format!("{at}: approved datasets need a reviewer"));
            }
            if d.licence == "unknown" {
                problems.push(format!("{at}: approved datasets need a known licence"));
            }
        }
    }
    if problems.is_empty() {
        Ok(manifest)
    } else {
        Err(problems)
    }
}

fn is_date(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && b.iter()
            .enumerate()
            .all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
}
