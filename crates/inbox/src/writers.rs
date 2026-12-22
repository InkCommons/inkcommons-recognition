//! Coverage of the optional writer profile (ADR 0042): how many accepted
//! uploads, samples and known writers state each language, country and hand.
//! Aggregates only: no row names a capture, a sender or a date. The private
//! page shows the exact counts to the maintainer; any report outside the
//! private store merges groups under five writers
//! (`inkcommons_eval::writer_profile::merge_small`).
use crate::consent;
use crate::ingest::{self, Context};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

/// The profile members, as named in the manifest, in display order.
pub const FIELDS: [&str; 3] = ["language", "learnedIn", "handedness"];

/// Group of an accepted log row for one member: the answer, `not stated`
/// (asked, skipped) or `not asked` (no profile in the manifest).
fn group(row: &Value, field: &str) -> String {
    match row.get("writer") {
        None | Some(Value::Null) => "not asked".into(),
        Some(w) => w[field].as_str().unwrap_or("not stated").to_string(),
    }
}

#[derive(Default)]
struct Cell {
    uploads: BTreeSet<String>,
    samples: u64,
    writers: BTreeSet<String>,
}

/// Count table per member. `uploads` counts a session ZIP once (its runs
/// share the session id); `writers` counts distinct senders in the consent
/// register, so captures filed without a recorded sender count in `uploads`
/// and `samples` only.
pub fn table(ctx: &Context) -> Value {
    let log = ingest::read_log(ctx);
    // Sender of each filed place, from the consent register (never shown).
    let mut senders: BTreeMap<String, String> = BTreeMap::new();
    if let Ok(r) = consent::load(&ctx.private_root) {
        for e in &r.entries {
            let who = e.sender.as_ref().or(e.sender_hash.as_ref());
            if let Some(who) = who {
                for c in &e.captures {
                    senders.insert(c.place.clone(), who.clone());
                }
            }
        }
    }
    let mut cells: BTreeMap<&str, BTreeMap<String, Cell>> = BTreeMap::new();
    for row in log.iter().filter(|r| r["status"] == "accepted") {
        let upload = row["session"]["id"]
            .as_str()
            .or(row["sha256"].as_str())
            .unwrap_or_default()
            .to_string();
        let place = row["destination"].as_str().unwrap_or_default();
        for field in FIELDS {
            let cell = cells
                .entry(field)
                .or_default()
                .entry(group(row, field))
                .or_default();
            cell.uploads.insert(upload.clone());
            cell.samples += row["samples"].as_u64().unwrap_or(0);
            if let Some(s) = senders.get(place) {
                cell.writers.insert(s.clone());
            }
        }
    }
    let mut out = serde_json::Map::new();
    for field in FIELDS {
        let rows: Vec<Value> = cells
            .remove(field)
            .unwrap_or_default()
            .into_iter()
            .map(|(value, c)| {
                json!({"value": value, "uploads": c.uploads.len(), "samples": c.samples,
                       "writers": c.writers.len()})
            })
            .collect();
        out.insert(field.into(), json!(rows));
    }
    json!({"version": 1, "fields": out, "min_group": inkcommons_eval::writer_profile::MIN_GROUP})
}
