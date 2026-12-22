//! Checks for `data/models.toml`, the register of pretrained models used
//! offline (language-model priors, teachers). Both roles are offline only:
//! no registered model ships in a product.

use crate::manifest::{is_date, Permission};
use serde::Deserialize;

pub const STATUSES: [&str; 4] = ["candidate", "reviewing", "approved", "rejected"];
pub const ROLES: [&str; 2] = ["lm-prior", "teacher"];

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Register {
    pub model: Vec<Model>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Model {
    pub id: String,
    pub name: String,
    pub url: String,
    pub role: String,
    pub status: String,
    pub licence: String,
    #[serde(default)]
    pub params: Option<String>,
    #[serde(default)]
    pub training_data: Option<String>,
    #[serde(default)]
    pub uses: Option<Uses>,
    #[serde(default)]
    pub licence_url: Option<String>,
    #[serde(default)]
    pub checked: Option<String>,
    #[serde(default)]
    pub reviewer: Option<String>,
    /// Commit hash of the downloaded snapshot, recorded at download time.
    #[serde(default)]
    pub revision: Option<String>,
    #[serde(default)]
    pub notes: String,
}

/// Scope of the cited terms, independent of the project's approval decision.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Uses {
    /// Training InkCommons models on this model's outputs.
    pub outputs_training: Permission,
    pub commercial: Permission,
}

/// Parse a register and return every rule violation found.
pub fn check(source: &str) -> Result<Register, Vec<String>> {
    let register: Register = toml::from_str(source).map_err(|e| vec![e.to_string()])?;
    let mut problems = Vec::new();
    let mut ids = std::collections::HashSet::new();
    for m in &register.model {
        let at = &m.id;
        if m.id.is_empty()
            || !m
                .id
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '.')
        {
            problems.push(format!(
                "{at}: id must use lowercase letters, digits, dots and hyphens"
            ));
        }
        if !ids.insert(m.id.clone()) {
            problems.push(format!("{at}: duplicate id"));
        }
        if !STATUSES.contains(&m.status.as_str()) {
            problems.push(format!("{at}: status must be one of {STATUSES:?}"));
        }
        if !ROLES.contains(&m.role.as_str()) {
            problems.push(format!("{at}: role must be one of {ROLES:?}"));
        }
        if !m.url.starts_with("https://") {
            problems.push(format!("{at}: url must use https"));
        }
        if let Some(revision) = &m.revision {
            if revision.len() != 40 || !revision.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f'))
            {
                problems.push(format!("{at}: revision must be a 40-character commit hash"));
            }
        }
        if matches!(m.status.as_str(), "reviewing" | "approved") {
            let stage = &m.status;
            for (field, value) in [("params", &m.params), ("training_data", &m.training_data)] {
                if value.as_deref().is_none_or(|s| s.trim().is_empty()) {
                    problems.push(format!("{at}: {stage} models need {field}"));
                }
            }
            if m.uses.is_none() {
                problems.push(format!("{at}: {stage} models need uses"));
            }
            if m.licence_url
                .as_deref()
                .is_none_or(|u| !u.starts_with("https://"))
            {
                problems.push(format!("{at}: {stage} models need an https licence_url"));
            }
            if m.checked.as_deref().is_none_or(|c| !is_date(c)) {
                problems.push(format!(
                    "{at}: {stage} models need checked = \"YYYY-MM-DD\""
                ));
            }
            if matches!(m.licence.trim(), "" | "unknown") {
                problems.push(format!("{at}: {stage} models need a known licence"));
            }
        }
        if m.status == "approved" {
            if m.reviewer.as_deref().is_none_or(|s| s.trim().is_empty()) {
                problems.push(format!("{at}: approved models need a reviewer"));
            }
            if let Some(uses) = &m.uses {
                // Project requirements: commercial use and training on outputs.
                if !matches!(uses.commercial, Permission::Allowed) {
                    problems.push(format!(
                        "{at}: approved models need commercial = \"allowed\""
                    ));
                }
                if !matches!(uses.outputs_training, Permission::Allowed) {
                    problems.push(format!(
                        "{at}: approved models need outputs_training = \"allowed\""
                    ));
                }
            }
        }
        if m.status == "rejected" && m.notes.trim().is_empty() {
            problems.push(format!("{at}: rejected models need the reason in notes"));
        }
    }
    if problems.is_empty() {
        Ok(register)
    } else {
        Err(problems)
    }
}
