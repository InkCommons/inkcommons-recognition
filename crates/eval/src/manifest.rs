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
    pub access: Option<String>,
    pub writers: Option<String>,
    pub samples: Option<String>,
    pub uses: Option<Uses>,
    #[serde(default)]
    pub licence_url: Option<String>,
    #[serde(default)]
    pub checked: Option<String>,
    #[serde(default)]
    pub reviewer: Option<String>,
    #[serde(default)]
    pub notes: String,
}

/// Scope of the cited terms, independent of the project's approval decision.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Uses {
    pub training: Permission,
    pub evaluation: Permission,
    pub commercial: Permission,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Permission {
    Allowed,
    Conditional,
    Prohibited,
    Unknown,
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
        if matches!(d.status.as_str(), "reviewing" | "approved") {
            let stage = &d.status;
            for (field, value) in [
                ("access", &d.access),
                ("writers", &d.writers),
                ("samples", &d.samples),
            ] {
                if value.as_deref().is_none_or(|s| s.trim().is_empty()) {
                    problems.push(format!("{at}: {stage} datasets need {field}"));
                }
            }
            if d.uses.is_none() {
                problems.push(format!("{at}: {stage} datasets need uses"));
            }
            if d.licence_url
                .as_deref()
                .is_none_or(|u| !u.starts_with("https://"))
            {
                problems.push(format!("{at}: {stage} datasets need an https licence_url"));
            }
            if d.checked.as_deref().is_none_or(|c| !is_date(c)) {
                problems.push(format!(
                    "{at}: {stage} datasets need checked = \"YYYY-MM-DD\""
                ));
            }
            if matches!(d.licence.trim(), "" | "unknown") {
                problems.push(format!("{at}: {stage} datasets need a known licence"));
            }
        }
        if d.status == "approved" && d.reviewer.as_deref().is_none_or(|s| s.trim().is_empty()) {
            problems.push(format!("{at}: approved datasets need a reviewer"));
        }
    }
    if problems.is_empty() {
        Ok(manifest)
    } else {
        Err(problems)
    }
}

pub(crate) fn is_date(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && b.iter()
            .enumerate()
            .all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
}
