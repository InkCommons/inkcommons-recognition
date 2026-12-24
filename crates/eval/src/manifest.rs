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
    /// Project decision that bars training whatever the licence grants:
    /// requires `uses.training = "prohibited"`.
    #[serde(default)]
    pub training_decision: Option<TrainingDecision>,
    #[serde(default)]
    pub notes: String,
}

/// Date and reason of a project decision that bars training.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrainingDecision {
    pub decided: String,
    pub reason: String,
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
        if let Some(u) = &d.uses {
            // InkCommons models must allow commercial use (data policy).
            if matches!(u.commercial, Permission::Prohibited)
                && matches!(u.training, Permission::Allowed)
            {
                problems.push(format!(
                    "{at}: commercial use is prohibited, so training cannot be allowed"
                ));
            }
        }
        if let Some(t) = &d.training_decision {
            if !d
                .uses
                .as_ref()
                .is_some_and(|u| matches!(u.training, Permission::Prohibited))
            {
                problems.push(format!(
                    "{at}: training_decision needs uses.training = \"prohibited\""
                ));
            }
            if !is_date(&t.decided) {
                problems.push(format!(
                    "{at}: training_decision needs decided = \"YYYY-MM-DD\""
                ));
            }
            if t.reason.trim().is_empty() {
                problems.push(format!("{at}: training_decision needs a reason"));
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

/// Why dataset `id` may not feed a training pool under `register`, or `None`.
///
/// The one gate every training input passes (inbox training routes, the
/// training scripts): it refuses a register that fails [`check`], an id that
/// is not registered, a rejected dataset, and `uses.training` missing,
/// `"prohibited"` or `"unknown"`. `None` does not approve a use by itself:
/// approval, consent and held-out rules still apply.
pub fn training_refusal(register: &str, id: &str) -> Option<String> {
    let manifest = match check(register) {
        Ok(m) => m,
        Err(problems) => return Some(format!("invalid dataset register: {}", problems.join("; "))),
    };
    let Some(d) = manifest.dataset.iter().find(|d| d.id == id) else {
        return Some(format!("{id} is not in the dataset register"));
    };
    let reason = d
        .training_decision
        .as_ref()
        .map(|t| format!(" (decided {}: {})", t.decided, t.reason.trim()))
        .unwrap_or_default();
    match d.uses.as_ref().map(|u| &u.training) {
        _ if d.status == "rejected" => Some(format!("{id} is rejected in the dataset register")),
        None => Some(format!("{id}: the dataset register records no uses")),
        Some(Permission::Prohibited) => Some(format!(
            "{id}: training is prohibited by the dataset register{reason}"
        )),
        Some(Permission::Unknown) => Some(format!(
            "{id}: no verified training grant in the dataset register"
        )),
        Some(Permission::Allowed | Permission::Conditional) => None,
    }
}
