//! The private consent register and the writers' data protection requests
//! (access, portability, restriction of training, erasure).
//!
//! Contributions arrive by e-mail; the maintainer uploads the ZIP. The
//! register links what only the e-mail knows (sender address, date
//! received, subject) to the ZIP's SHA-256 and the captures filed from it,
//! with the writer's credit and uses and a dated history. It lives in
//! `$INKCOMMONS_PRIVATE/consent/register.json` (folder mode 700, file mode
//! 600) and is never copied to the intake log, the indexes, the routing
//! registry or a report. Erasures leave one line without content in
//! `consent/erasures.jsonl`. See docs/data/ingest.md and
//! docs/data/requests.md.
use crate::capture::{self, Capture};
use crate::ingest::{self, Context, MATH_DATASET, MULTILINE_DATASET};
use crate::registry;
use crate::store;
use crate::util;
use crate::zip;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

pub const DIR: &str = "consent";
pub const REGISTER: &str = "register.json";
pub const ERASURES: &str = "erasures.jsonl";
pub const VERSION: u32 = 1;

/// The register: one entry per uploaded ZIP whose sender was recorded.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Register {
    pub version: u32,
    #[serde(default)]
    pub entries: Vec<Entry>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    /// Register id, `r-` and 12 random hex digits: names an entry in
    /// commands, never a person.
    pub id: String,
    /// Sender address, lowercase. Removed at erasure.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sender: Option<String>,
    /// After erasure: keyed hash (HMAC-SHA-256) of the sender address, so a
    /// later request from the same address finds the proof.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sender_hash: Option<String>,
    /// Date the e-mail was received, `YYYY-MM-DD`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub received: Option<String>,
    /// Subject of the e-mail. Removed at erasure.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subject: Option<String>,
    /// Version of the participant notice the writer saw, if known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notice: Option<String>,
    /// When and by whom the entry was recorded (UTC).
    pub recorded: String,
    pub recorded_by: String,
    /// The uploaded ZIP. Removed at erasure.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upload: Option<Upload>,
    /// Captures filed from it (every run of a session). Emptied at erasure.
    #[serde(default)]
    pub captures: Vec<Filed>,
    pub choices: Choices,
    /// Training withdrawn (or erasure under way): excluded from every later
    /// training manifest.
    #[serde(default)]
    pub restricted: bool,
    /// Dated history of the entry: recorded, restricted, erased.
    #[serde(default)]
    pub history: Vec<Event>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub erasure: Option<Erasure>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Upload {
    pub file: String,
    pub sha256: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Filed {
    /// Folder under the private root: `captures/<id>` or `ingest/quarantine/<name>`.
    pub place: String,
    /// SHA-256 of the filed ZIP (or raw InkML file).
    pub sha256: String,
    /// `accepted` or `quarantined`.
    pub status: String,
    pub kind: String,
    pub samples: u64,
    pub evaluation: bool,
    pub training: bool,
    /// Optional writer profile of the capture (ADR 0042), as in its
    /// manifest. Removed at erasure with the captures.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub writer: Option<Value>,
}

impl Filed {
    /// The capture id, for a folder under `captures/`.
    pub fn capture_id(&self) -> Option<&str> {
        self.place.strip_prefix("captures/")
    }

    fn folder(&self) -> &str {
        self.place.rsplit('/').next().unwrap_or_default()
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Choices {
    /// `anonymous` or `named`.
    pub credit: String,
    /// The credit name, private. Removed at erasure.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub evaluation: bool,
    pub training: bool,
    pub licence: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Event {
    pub at: String,
    pub by: String,
    /// `recorded`, `restricted`, `erasure-started` or `erased`.
    pub event: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub detail: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Erasure {
    pub at: String,
    pub reason: String,
    pub scope: String,
    pub captures: usize,
}

pub fn dir(private_root: &Path) -> PathBuf {
    private_root.join(DIR)
}

pub fn path(private_root: &Path) -> PathBuf {
    dir(private_root).join(REGISTER)
}

pub fn load(private_root: &Path) -> Result<Register, String> {
    let p = path(private_root);
    let text = match fs::read_to_string(&p) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(Register {
                version: VERSION,
                entries: Vec::new(),
            })
        }
        Err(e) => return Err(format!("consent register: {e}")),
    };
    let r: Register = serde_json::from_str(&text).map_err(|e| format!("consent register: {e}"))?;
    if r.version != VERSION {
        return Err(format!(
            "consent register: unsupported version {}",
            r.version
        ));
    }
    Ok(r)
}

pub fn save(private_root: &Path, r: &Register) -> Result<(), String> {
    util::private_dir(&dir(private_root)).map_err(|e| e.to_string())?;
    let text = serde_json::to_string_pretty(r).map_err(|e| e.to_string())? + "\n";
    util::replace(&path(private_root), text.as_bytes()).map_err(|e| e.to_string())
}

// ---------------------------------------------------------------------------
// Sender details.

/// Check an e-mail address and return it lowercase. ASCII only: a plain
/// `local@domain.tld`, as written in the e-mail's From header.
pub fn normalise_address(text: &str) -> Result<String, String> {
    let a = text.trim().to_ascii_lowercase();
    let bad = || format!("not an e-mail address: {text:?}");
    if !(3..=254).contains(&a.len()) || !a.is_ascii() {
        return Err(bad());
    }
    let (local, domain) = a.split_once('@').ok_or_else(bad)?;
    let local_ok = (1..=64).contains(&local.len())
        && !local.starts_with('.')
        && !local.ends_with('.')
        && !local.contains("..")
        && local
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+/=?^_`{|}~.-".contains(&b));
    let labels: Vec<&str> = domain.split('.').collect();
    let domain_ok = labels.len() >= 2
        && labels.iter().all(|l| {
            (1..=63).contains(&l.len())
                && !l.starts_with('-')
                && !l.ends_with('-')
                && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
        && labels
            .last()
            .is_some_and(|t| t.len() >= 2 && t.bytes().all(|b| b.is_ascii_alphabetic()));
    if local_ok && domain_ok {
        Ok(a)
    } else {
        Err(bad())
    }
}

/// A calendar date `YYYY-MM-DD`.
pub fn valid_date(d: &str) -> bool {
    let b = d.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return false;
    }
    let num = |s: &str| {
        s.parse::<u32>()
            .ok()
            .filter(|_| s.bytes().all(|c| c.is_ascii_digit()))
    };
    let (Some(y), Some(m), Some(day)) = (num(&d[..4]), num(&d[5..7]), num(&d[8..])) else {
        return false;
    };
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let days = match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    (2000..=2100).contains(&y) && (1..=days).contains(&day)
}

/// One line of at most 300 characters, spaces collapsed.
pub fn clean_subject(s: &str) -> Result<String, String> {
    if s.chars().any(char::is_control) {
        return Err("the subject must be one line".into());
    }
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.is_empty() || s.chars().count() > 300 {
        return Err("the subject must have 1 to 300 characters".into());
    }
    Ok(s)
}

/// What the e-mail tells about the contribution, all optional.
#[derive(Clone, Debug, Default)]
pub struct Sender {
    pub address: Option<String>,
    pub received: Option<String>,
    pub subject: Option<String>,
    pub notice: Option<String>,
}

impl Sender {
    /// Check and normalise the fields; empty strings count as missing.
    pub fn new(
        address: Option<&str>,
        received: Option<&str>,
        subject: Option<&str>,
        notice: Option<&str>,
    ) -> Result<Self, String> {
        fn some(s: Option<&str>) -> Option<&str> {
            s.map(str::trim).filter(|s| !s.is_empty())
        }
        let address = some(address).map(normalise_address).transpose()?;
        let received = some(received).map(str::to_string);
        if received.as_deref().is_some_and(|d| !valid_date(d)) {
            return Err("the date received must be YYYY-MM-DD".into());
        }
        let subject = some(subject).map(clean_subject).transpose()?;
        let notice = some(notice).map(str::to_string);
        if notice.as_deref().is_some_and(|n| {
            n.len() > 16 || !n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.')
        }) {
            return Err("the notice version is a short label such as 1.0".into());
        }
        Ok(Self {
            address,
            received,
            subject,
            notice,
        })
    }

    pub fn is_empty(&self) -> bool {
        self.address.is_none() && self.received.is_none() && self.subject.is_none()
    }
}

// ---------------------------------------------------------------------------
// Recording at upload.

/// Read a folder's stored capture: the first file listed in `SHA256SUMS`,
/// checked against it, and the capture it holds.
struct Stored {
    /// Stored originals: name and bytes, as filed.
    originals: Vec<(String, Vec<u8>)>,
    files: BTreeMap<String, Vec<u8>>,
    manifest: Value,
    capture: Option<Capture>,
}

fn is_dir(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_dir())
}

fn is_file(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_file())
}

/// A folder named by a register place, under the private root, never through
/// a symbolic link.
fn place_dir(ctx: &Context, place: &str) -> Result<PathBuf, String> {
    let folder = place
        .strip_prefix("captures/")
        .or_else(|| place.strip_prefix("ingest/quarantine/"))
        .filter(|f| store::valid_id(f) && !f.contains('~'))
        .ok_or_else(|| format!("not a filed folder: {place}"))?;
    let parent = if place.starts_with("captures/") {
        ctx.captures()
    } else {
        ctx.ingest_dir().join("quarantine")
    };
    Ok(parent.join(folder))
}

fn listed(dir: &Path) -> Vec<(String, String)> {
    fs::read_to_string(dir.join("SHA256SUMS"))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.split_once("  "))
        .map(|(s, n)| (s.to_string(), n.to_string()))
        .collect()
}

fn read_stored(ctx: &Context, place: &str) -> Result<Stored, String> {
    let dir = place_dir(ctx, place)?;
    if !is_dir(&dir) {
        return Err(format!("{place}: not found"));
    }
    if let Some(id) = place.strip_prefix("captures/") {
        if let Ok(l) = store::open(ctx, id) {
            let originals = listed(&dir)
                .into_iter()
                .filter(|(_, n)| ingest::stored_name(n) == *n || n.ends_with(".inkml"))
                .filter_map(|(_, n)| {
                    let p = dir.join(&n);
                    (is_file(&p)).then(|| fs::read(&p).ok().map(|b| (n, b)))?
                })
                .collect();
            return Ok(Stored {
                originals,
                files: l.files,
                manifest: l.manifest,
                capture: Some(l.capture),
            });
        }
    }
    let (sum, name) = listed(&dir)
        .into_iter()
        .find(|(_, n)| n.ends_with(".zip") && ingest::stored_name(n) == *n)
        .ok_or_else(|| format!("{place}: no listed ZIP"))?;
    let p = dir.join(&name);
    if !is_file(&p) {
        return Err(format!("{place}: no ZIP"));
    }
    let bytes = ingest::read_limited(&p, ctx.limits.max_zip)?;
    if ingest::sha256(&bytes) != sum {
        return Err(format!("{place}: the ZIP changed since it was filed"));
    }
    let files = zip::read(&bytes, &ctx.limits)?;
    let manifest = files
        .get("manifest.json")
        .and_then(|m| serde_json::from_slice(m).ok())
        .unwrap_or_default();
    let capture = capture::parse(&files).ok();
    Ok(Stored {
        originals: vec![(name, bytes)],
        files,
        manifest,
        capture,
    })
}

fn filed_row(row: &Value) -> Option<Filed> {
    let status = row["status"].as_str()?;
    if status != "accepted" && status != "quarantined" {
        return None;
    }
    Some(Filed {
        place: row["destination"].as_str()?.to_string(),
        sha256: row["sha256"].as_str()?.to_string(),
        status: status.to_string(),
        kind: row["kind"].as_str().unwrap_or("?").to_string(),
        samples: row["samples"].as_u64().unwrap_or(0),
        evaluation: row["uses"]["evaluation"] == true,
        training: row["uses"]["training"] == true,
        writer: row.get("writer").filter(|w| w.is_object()).cloned(),
    })
}

/// The captures filed from an uploaded ZIP, from the intake log: the ZIP
/// itself, or every filed run of a session ZIP.
fn filed_from(log: &[Value], upload: &str) -> Vec<Filed> {
    let Some(row) = log
        .iter()
        .rev()
        .find(|r| r["sha256"] == upload && r["status"] != "rejected")
    else {
        return Vec::new();
    };
    if row["status"] != "session" {
        return filed_row(row).into_iter().collect();
    }
    let id = row["session"].clone();
    row["runs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|run| {
            let dest = run["destination"].as_str()?;
            log.iter()
                .rev()
                .find(|r| r["destination"] == dest && r["session"]["id"] == id)
                .and_then(filed_row)
        })
        .collect()
}

/// Only these flags cross the HTTP boundary. Resolve a session run back to
/// the original upload so that one e-mail still covers all its filed runs.
#[derive(Serialize)]
pub(crate) struct SenderSlot {
    recorded: bool,
    session: bool,
    #[serde(skip)]
    upload: String,
    #[serde(skip)]
    entry: Option<usize>,
}

pub(crate) fn sender_slot(
    l: &store::Loaded,
    log: &[Value],
    register: &Register,
) -> Option<SenderSlot> {
    if !l.verified || !matches!(l.source, store::Source::Zip { .. }) {
        return None;
    }
    let place = format!("captures/{}", l.id);
    let row = log.iter().rev().find(|r| {
        r["status"] == "accepted" && r["destination"] == place && r["sha256"] == l.sha256
    })?;
    let session = !row["session"].is_null();
    let source = if session {
        let id = row["session"]["id"].as_str()?;
        log.iter().rev().find(|s| {
            s["status"] == "session"
                && s["session"] == id
                && s["runs"].as_array().is_some_and(|runs| {
                    runs.iter()
                        .any(|r| r["destination"] == place && r["run"] == row["session"]["run"])
                })
        })?
    } else {
        row
    };
    let upload = source["sha256"].as_str()?;
    let filed = filed_from(log, upload);
    if !filed
        .iter()
        .any(|c| c.place == place && c.sha256 == l.sha256)
        || (session && source["runs"].as_array()?.len() != filed.len())
    {
        return None;
    }
    let mut slot = SenderSlot {
        recorded: false,
        session,
        upload: upload.into(),
        entry: None,
    };
    for (i, e) in register.entries.iter().enumerate() {
        let matches_upload = e.upload.as_ref().is_some_and(|u| u.sha256 == upload);
        let overlaps = e.captures.iter().any(|c| {
            filed
                .iter()
                .any(|f| f.place == c.place || f.sha256 == c.sha256)
        });
        if !matches_upload && !overlaps {
            continue;
        }
        // Fail closed on overlapping or partial records and pending erasure.
        if slot.entry.is_some()
            || !matches_upload
            || e.restricted
            || e.erasure.is_some()
            || e.sender_hash.is_some()
            || e.captures.len() != filed.len()
            || !filed.iter().all(|f| {
                e.captures
                    .iter()
                    .any(|c| c.place == f.place && c.sha256 == f.sha256)
            })
        {
            return None;
        }
        slot.entry = Some(i);
        slot.recorded = e.sender.is_some();
    }
    Some(slot)
}

/// Fill a missing address only. The caller has reopened the capture and
/// checked its digest. Never backdate the current notice onto an old ZIP.
pub(crate) fn add_sender(
    ctx: &Context,
    l: &store::Loaded,
    address: String,
    by: &str,
) -> Result<(), String> {
    let mut register = load(&ctx.private_root)?;
    let slot = sender_slot(l, &ingest::read_log(ctx), &register)
        .filter(|s| !s.recorded)
        .ok_or("no available sender slot")?;
    if let Some(i) = slot.entry {
        let e = &mut register.entries[i];
        e.sender = Some(address);
        e.history.push(event(by, "sender-added", ""));
        save(&ctx.private_root, &register)
    } else {
        let sender = Sender::new(Some(&address), None, None, None)?;
        record(ctx, &slot.upload, &sender, by).map(|_| ())
    }
}

/// Record the sender of an uploaded ZIP already filed (`sha256` of the ZIP
/// as uploaded). Returns the new entry's id. The address and subject never
/// leave the register.
pub fn record(ctx: &Context, upload: &str, sender: &Sender, by: &str) -> Result<String, String> {
    if sender.is_empty() {
        return Err("give at least the sender address, or the date received and subject".into());
    }
    if upload.len() != 64 || !upload.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("expected the SHA-256 of the uploaded ZIP".into());
    }
    let upload = upload.to_ascii_lowercase();
    let mut r = load(&ctx.private_root)?;
    if r.entries
        .iter()
        .any(|e| e.upload.as_ref().is_some_and(|u| u.sha256 == upload))
    {
        return Err("this ZIP already has a register entry".into());
    }
    let log = ingest::read_log(ctx);
    let captures = filed_from(&log, &upload);
    if captures.is_empty() {
        return Err("no accepted or quarantined capture was filed from this ZIP".into());
    }
    let file = log
        .iter()
        .rev()
        .find(|r| r["sha256"] == upload.as_str() && r["status"] != "rejected")
        .and_then(|r| r["file"].as_str())
        .unwrap_or("capture.zip")
        .to_string();
    // Choices from the first capture as filed: credit, name, uses, licence.
    let first = &captures[0];
    let stored = read_stored(ctx, &first.place).ok();
    let choices = match stored.as_ref().and_then(|s| s.capture.as_ref()) {
        Some(c) => Choices {
            credit: c.credit.clone(),
            name: c.name.clone(),
            evaluation: c.evaluation,
            training: c.training,
            licence: c.licence,
        },
        None => Choices {
            credit: "anonymous".into(),
            name: None,
            evaluation: first.evaluation,
            training: first.training,
            licence: false,
        },
    };
    let (_, at) = util::now();
    let id = format!("r-{}", util::random_hex(6).map_err(|e| e.to_string())?);
    r.entries.push(Entry {
        id: id.clone(),
        sender: sender.address.clone(),
        sender_hash: None,
        received: sender.received.clone(),
        subject: sender.subject.clone(),
        notice: sender.notice.clone(),
        recorded: at.clone(),
        recorded_by: by.to_string(),
        upload: Some(Upload {
            file,
            sha256: upload,
        }),
        captures,
        choices,
        restricted: false,
        history: vec![Event {
            at,
            by: by.to_string(),
            event: "recorded".into(),
            detail: String::new(),
        }],
        erasure: None,
    });
    save(&ctx.private_root, &r)?;
    Ok(id)
}

// ---------------------------------------------------------------------------
// Restriction, as read by training manifests.

/// Captures excluded from training: every capture of a restricted entry,
/// by capture place and ZIP SHA-256. An unreadable register is an error, so
/// that kits fail closed.
pub fn restricted(private_root: &Path) -> Result<Vec<(String, String)>, String> {
    let r = load(private_root)?;
    Ok(r.entries
        .iter()
        .filter(|e| e.restricted)
        .flat_map(|e| {
            e.captures
                .iter()
                .map(|c| (c.place.clone(), c.sha256.clone()))
        })
        .collect())
}

/// The SHA-256 of every restricted capture.
pub fn restricted_shas(private_root: &Path) -> Result<BTreeSet<String>, String> {
    Ok(restricted(private_root)?
        .into_iter()
        .map(|(_, s)| s)
        .collect())
}

// ---------------------------------------------------------------------------
// Keyed hash.

/// HMAC-SHA-256 (RFC 2104) of a message, hex. The key is the configuration's
/// `register_key`, kept apart from the private root.
pub fn keyed_hash(key: &str, message: &str) -> String {
    let mut k = key.as_bytes().to_vec();
    if k.len() > 64 {
        k = Sha256::digest(&k).to_vec();
    }
    k.resize(64, 0);
    let inner: Vec<u8> = k.iter().map(|b| b ^ 0x36).collect();
    let outer: Vec<u8> = k.iter().map(|b| b ^ 0x5c).collect();
    let mut h = Sha256::new();
    h.update(&inner);
    h.update(message.as_bytes());
    let inner_hash = h.finalize();
    let mut h = Sha256::new();
    h.update(&outer);
    h.update(inner_hash);
    format!("{:x}", h.finalize())
}

// ---------------------------------------------------------------------------
// Finding a writer's entries.

/// How a request names the writer: the same sender address, or the date
/// and subject of the e-mail; optionally one register entry.
#[derive(Clone, Debug, Default)]
pub struct Selector {
    pub address: Option<String>,
    pub date: Option<String>,
    pub subject: Option<String>,
    pub entry: Option<String>,
}

impl Selector {
    pub fn new(
        address: Option<&str>,
        date: Option<&str>,
        subject: Option<&str>,
        entry: Option<&str>,
    ) -> Result<Self, String> {
        let address = address.map(normalise_address).transpose()?;
        if date.is_some_and(|d| !valid_date(d)) {
            return Err("--date must be YYYY-MM-DD".into());
        }
        let subject = subject.map(clean_subject).transpose()?;
        if address.is_none() && date.is_none() && subject.is_none() && entry.is_none() {
            return Err("name the writer: an address, or --date and --subject".into());
        }
        Ok(Self {
            address,
            date: date.map(str::to_string),
            subject,
            entry: entry.map(str::to_string),
        })
    }

    fn matches(&self, e: &Entry, key: Option<&str>) -> bool {
        let address = self.address.as_deref().is_none_or(|a| {
            e.sender.as_deref() == Some(a)
                || key.is_some_and(|k| e.sender_hash.as_deref() == Some(&keyed_hash(k, a)))
        });
        let date = self.date.is_none() || e.received == self.date;
        let subject = self.subject.as_deref().is_none_or(|s| {
            e.subject
                .as_deref()
                .is_some_and(|t| t.to_lowercase() == s.to_lowercase())
        });
        let entry = self.entry.is_none() || self.entry.as_deref() == Some(e.id.as_str());
        address && date && subject && entry
    }
}

/// Indexes of the matching entries.
pub fn find(r: &Register, sel: &Selector, key: Option<&str>) -> Vec<usize> {
    (0..r.entries.len())
        .filter(|&i| sel.matches(&r.entries[i], key))
        .collect()
}

// ---------------------------------------------------------------------------
// Access: list and export.

fn uses_text(evaluation: bool, training: bool) -> &'static str {
    match (evaluation, training) {
        (true, true) => "evaluation and training",
        (true, false) => "evaluation only",
        (false, true) => "training only",
        _ => "none",
    }
}

/// Lines for the terminal: each entry, its captures, dates and uses. Never
/// written to a file or a log.
pub fn list(ctx: &Context, r: &Register, found: &[usize]) -> Vec<String> {
    let mut out = Vec::new();
    for &i in found {
        let e = &r.entries[i];
        out.push(format!(
            "{}  received {}  subject {}  sender {}",
            e.id,
            e.received.as_deref().unwrap_or("?"),
            e.subject.as_deref().unwrap_or("?"),
            e.sender.as_deref().unwrap_or(if e.sender_hash.is_some() {
                "(erased, matched by keyed hash)"
            } else {
                "?"
            }),
        ));
        out.push(format!(
            "  recorded {} by {}; credit {}{}; uses {}; licence {}{}",
            e.recorded,
            e.recorded_by,
            e.choices.credit,
            e.choices
                .name
                .as_deref()
                .map(|n| format!(" (\"{n}\")"))
                .unwrap_or_default(),
            uses_text(e.choices.evaluation, e.choices.training),
            if e.choices.licence {
                "CC BY 4.0"
            } else {
                "none"
            },
            if e.restricted {
                "; RESTRICTED: no training"
            } else {
                ""
            },
        ));
        if let Some(x) = &e.erasure {
            out.push(format!(
                "  ERASED {} ({}, scope {}, {} captures)",
                x.at, x.reason, x.scope, x.captures
            ));
        }
        for c in &e.captures {
            let here = place_dir(ctx, &c.place).is_ok_and(|d| is_dir(&d));
            out.push(format!(
                "  {}  {} {}, {} samples, uses {}{}{}",
                c.place,
                c.status,
                c.kind,
                c.samples,
                uses_text(c.evaluation, c.training),
                writer_text(c.writer.as_ref()),
                if here { "" } else { " (folder missing)" },
            ));
        }
        for h in &e.history {
            out.push(format!(
                "  history {} {} by {}{}",
                h.at,
                h.event,
                h.by,
                if h.detail.is_empty() {
                    String::new()
                } else {
                    format!(": {}", h.detail)
                }
            ));
        }
    }
    out
}

/// The writer profile of a capture for the terminal, or nothing when not asked.
fn writer_text(w: Option<&Value>) -> String {
    let Some(w) = w else {
        return String::new();
    };
    let parts: Vec<String> = crate::writers::FIELDS
        .iter()
        .filter_map(|f| w[*f].as_str().map(|v| format!("{f} {v}")))
        .collect();
    if parts.is_empty() {
        "; writer profile skipped".into()
    } else {
        format!("; writer {}", parts.join(", "))
    }
}

fn tsv(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('\t', "\\t")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
}

/// Where a capture's data is kept, for the access report.
fn places(ctx: &Context, c: &Filed, routed: bool, indexed: bool) -> Vec<String> {
    let mut out = vec![format!(
        "private store: {} (the ZIP as received, SHA256SUMS, {})",
        c.place,
        if c.status == "accepted" {
            "CONSENT.md"
        } else {
            "NOTE.md"
        }
    )];
    if let Ok(d) = place_dir(ctx, &c.place) {
        if is_dir(&d.join("analysis")) {
            out.push(format!("model readings: {}/analysis/", c.place));
        }
    }
    out.push("intake log: ingest/log.jsonl (one report, no ink or text)".into());
    if indexed {
        out.push("words index: ingest/words-index.jsonl (prompts and reading scores)".into());
    }
    if routed {
        out.push("routing registry: registry.toml".into());
    }
    if c.status == "accepted" {
        let dataset = match c.kind.as_str() {
            "math" => Some(MATH_DATASET),
            "multiline" => Some(MULTILINE_DATASET),
            _ => None,
        };
        if let (Some(d), Some(_)) = (dataset, &ctx.checkout) {
            out.push(format!(
                "recognition checkout: data/raw/{d}/ and data/generated/{d}/ (ignored by Git)"
            ));
        }
    }
    out.push("consent register: consent/register.json (sender, date, subject, choices)".into());
    out
}

/// Write a portability and access export to `out` (new, mode 700): the
/// stored ZIPs unchanged, `access.json` and `samples.tsv` (mode 600).
/// Returns the number of files written.
pub fn export(ctx: &Context, r: &Register, found: &[usize], out: &Path) -> Result<usize, String> {
    if fs::symlink_metadata(out).is_ok() {
        return Err(format!("{} exists: give a new folder", out.display()));
    }
    let reg = registry::load(&ctx.private_root)?;
    let effective = registry::effective(&reg);
    let index: Vec<Value> = fs::read_to_string(ctx.words_index())
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect();
    util::new_private_dir(out).map_err(|e| format!("{}: {e}", out.display()))?;
    let (_, at) = util::now();
    let mut written = 0;
    let mut rows = String::from(
        "entry\tcapture\tsample\tprompt\treference\treading\treading_cer\troute\tsplit\n",
    );
    let mut entries = Vec::new();
    for &i in found {
        let e = &r.entries[i];
        let mut captures = Vec::new();
        for c in &e.captures {
            let mut cap = json!({
                "place": c.place, "status": c.status, "kind": c.kind, "zip_sha256": c.sha256,
                "samples_count": c.samples,
                "uses": {"evaluation": c.evaluation, "training": c.training},
                "writer": c.writer,
            });
            let routes: BTreeMap<String, registry::Current> = effective
                .iter()
                .filter(|((id, sha), _)| {
                    *sha == c.sha256
                        && c.capture_id()
                            .is_some_and(|cid| id.split('~').next() == Some(cid))
                })
                .flat_map(|(_, s)| s.clone())
                .collect();
            let indexed: Vec<&Value> = index
                .iter()
                .filter(|row| row["zip_sha256"] == c.sha256.as_str())
                .collect();
            cap["stored_in"] = json!(places(ctx, c, !routes.is_empty(), !indexed.is_empty()));
            match read_stored(ctx, &c.place) {
                Err(err) => cap["error"] = json!(err),
                Ok(s) => {
                    let mut files = Vec::new();
                    for (name, bytes) in &s.originals {
                        let target = out.join(format!("{}-{}", c.folder(), name));
                        util::write_new(&target, bytes).map_err(|e| e.to_string())?;
                        written += 1;
                        files.push(json!({
                            "file": target.file_name().map(|n| n.to_string_lossy().into_owned()),
                            "sha256": ingest::sha256(bytes),
                        }));
                    }
                    cap["files"] = json!(files);
                    let analysis = c.capture_id().and_then(|id| {
                        let l = store::open(ctx, id).ok()?;
                        crate::analysis::results(&l.analysis_dir)
                    });
                    if let Some(a) = &analysis {
                        cap["analysis_models"] = a["models"].clone();
                    }
                    let mut samples = Vec::new();
                    for (k, m) in s.manifest["samples"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .enumerate()
                    {
                        let id = m["id"].as_str().unwrap_or_default().to_string();
                        let sample = s.capture.as_ref().and_then(|c| c.samples.get(k));
                        let route = routes.get(&id);
                        let mut row = json!({
                            "sample": id,
                            "prompt": m["prompt"].as_str().or(m["latex"].as_str())
                                .or(m["text"].as_str()),
                            "reference": sample.map(|x| x.text.clone()),
                            "confirmed": sample.map(|x| x.confirmed),
                            "strokes": sample.map(|x| x.strokes),
                            "started_at": m.get("startedAt"),
                            "ended_at": m.get("endedAt"),
                            "reading": m.get("reading"),
                            "adapted_reading": m.get("adaptedReading"),
                            "route": route.map(|r| json!({"route": r.route.as_str(),
                                "split": r.split, "at": r.at})),
                        });
                        if let Some(a) = &analysis {
                            row["model_readings"] = a["samples"][&id].clone();
                        }
                        let reading = m["reading"]["text"]
                            .as_str()
                            .or(m["reading"]["latex"].as_str())
                            .unwrap_or_default();
                        rows.push_str(&format!(
                            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
                            e.id,
                            c.place,
                            tsv(&id),
                            tsv(row["prompt"].as_str().unwrap_or_default()),
                            tsv(row["reference"].as_str().unwrap_or_default()),
                            tsv(reading),
                            m["reading"]["cer"]
                                .as_f64()
                                .or(m["reading"]["tokenErrorRate"].as_f64())
                                .map(|v| v.to_string())
                                .unwrap_or_default(),
                            route.map(|r| r.route.as_str()).unwrap_or_default(),
                            route.and_then(|r| r.split.clone()).unwrap_or_default(),
                        ));
                        samples.push(row);
                    }
                    cap["samples"] = json!(samples);
                    cap["files_in_zip"] = json!(s.files.keys().collect::<Vec<_>>());
                    if let Some(recorded) = s.capture.as_ref().map(|x| x.input.clone()) {
                        cap["input"] = match c
                            .capture_id()
                            .and_then(|id| registry::corrected(&reg, id, &c.sha256, "input"))
                        {
                            Some(x) => json!({"method": x.value, "recorded": recorded,
                                "corrected": {"at": x.at, "note": x.note}}),
                            None => json!({"method": recorded}),
                        };
                    }
                }
            }
            captures.push(cap);
        }
        entries.push(json!({
            "entry": e.id,
            "sender": e.sender, "received": e.received, "subject": e.subject,
            "notice": e.notice,
            "recorded": e.recorded,
            "upload": e.upload.as_ref().map(|u| json!({"file": u.file, "sha256": u.sha256})),
            "choices": {"credit": e.choices.credit, "name": e.choices.name,
                "evaluation": e.choices.evaluation, "training": e.choices.training,
                "licence": if e.choices.licence { "CC-BY-4.0" } else { "none" }},
            "restricted_training": e.restricted,
            "history": e.history,
            "erasure": e.erasure,
            "captures": captures,
        }));
    }
    let report = json!({
        "version": 1,
        "generated": at,
        "entries": entries,
        "note": "The ZIP files are the captures as received and filed (a session ZIP is filed as \
                 one ZIP per run). samples.tsv lists every sample with its prompt, reference, \
                 the page's reading and its route.",
    });
    util::write_new(
        &out.join("access.json"),
        (serde_json::to_string_pretty(&report).map_err(|e| e.to_string())? + "\n").as_bytes(),
    )
    .map_err(|e| e.to_string())?;
    util::write_new(&out.join("samples.tsv"), rows.as_bytes()).map_err(|e| e.to_string())?;
    Ok(written + 2)
}

// ---------------------------------------------------------------------------
// Restriction and erasure.

/// Outcome of a restriction or erasure, for the terminal.
#[derive(Debug, Default)]
pub struct Outcome {
    /// What was done, or would be done without `--confirm`.
    pub done: Vec<String>,
    /// Left for the maintainer, as a checklist.
    pub manual: Vec<String>,
    /// Leftovers found by the verification (paths under the private root or
    /// the checkout).
    pub leftovers: Vec<String>,
    /// Every step succeeded and the verification found nothing.
    pub complete: bool,
}

fn event(by: &str, name: &str, detail: &str) -> Event {
    Event {
        at: util::now().1,
        by: by.to_string(),
        event: name.into(),
        detail: detail.into(),
    }
}

/// Exclude every capture of the entries from later training manifests.
pub fn restrict(
    ctx: &Context,
    r: &mut Register,
    found: &[usize],
    confirm: bool,
    by: &str,
) -> Result<Outcome, String> {
    let mut o = Outcome {
        complete: true,
        ..Outcome::default()
    };
    let mut changed = false;
    for &i in found {
        let e = &mut r.entries[i];
        if e.erasure.is_some() {
            o.done
                .push(format!("{}: erased already, nothing to restrict", e.id));
        } else if e.restricted {
            o.done.push(format!("{}: restricted already", e.id));
        } else {
            o.done.push(format!(
                "{}: {} {} from training ({} captures)",
                e.id,
                if confirm { "excluded" } else { "would exclude" },
                "every capture",
                e.captures.len()
            ));
            if confirm {
                e.restricted = true;
                e.history
                    .push(event(by, "restricted", "training withdrawn"));
                changed = true;
            }
        }
    }
    if changed {
        save(&ctx.private_root, r)?;
    }
    o.manual = vec![
        "Training runs already started or frozen manifests built before now: revise them \
         (trained models keep what they learned)."
            .into(),
        "Reply to the writer to confirm.".into(),
    ];
    Ok(o)
}

/// What to look for after an erasure.
#[derive(Default)]
struct Needles {
    /// Text found in files: SHA-256 values and their 16-digit prefixes.
    text: BTreeSet<String>,
    /// Folder names, matched only as whole names (not a prefix of another).
    names: BTreeSet<String>,
    /// SHA-256 of whole files: the ZIPs and every InkML in them.
    files: BTreeSet<String>,
}

fn boundary(b: u8) -> bool {
    !(b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn contains(hay: &[u8], needle: &[u8], whole: bool) -> bool {
    if needle.is_empty() || hay.len() < needle.len() {
        return false;
    }
    let mut start = 0;
    while let Some(p) = hay[start..]
        .windows(needle.len())
        .position(|w| w == needle)
        .map(|p| p + start)
    {
        let before = p == 0 || boundary(hay[p - 1]);
        let after = p + needle.len() == hay.len() || boundary(hay[p + needle.len()]);
        if !whole || (before && after) {
            return true;
        }
        start = p + 1;
    }
    false
}

/// Search one file in chunks; true if it holds a needle.
fn search(path: &Path, n: &Needles) -> bool {
    let Ok(mut f) = fs::File::open(path) else {
        return false;
    };
    let longest = n
        .text
        .iter()
        .chain(&n.names)
        .map(String::len)
        .max()
        .unwrap_or(0);
    let mut hasher = Sha256::new();
    let mut carry: Vec<u8> = Vec::new();
    let mut buf = vec![0u8; 1 << 20];
    let mut found = false;
    loop {
        let read = match f.read(&mut buf) {
            Ok(0) => break,
            Ok(k) => k,
            Err(_) => break,
        };
        hasher.update(&buf[..read]);
        if !found {
            let mut hay = std::mem::take(&mut carry);
            hay.extend_from_slice(&buf[..read]);
            found = n.text.iter().any(|t| contains(&hay, t.as_bytes(), false))
                || n.names.iter().any(|t| contains(&hay, t.as_bytes(), true));
            let keep = longest.min(hay.len());
            carry = hay[hay.len() - keep..].to_vec();
        }
    }
    found || n.files.contains(&format!("{:x}", hasher.finalize()))
}

/// Walk a tree without following symbolic links; report files that hold a
/// needle (or whose name does), as paths relative to `base`.
fn scan(base: &Path, dir: &Path, n: &Needles, skip: &[PathBuf], out: &mut Vec<String>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if skip.contains(&p) {
            continue;
        }
        let Ok(m) = fs::symlink_metadata(&p) else {
            continue;
        };
        let name = entry.file_name().to_string_lossy().into_owned();
        let named = n
            .names
            .iter()
            .any(|t| contains(name.as_bytes(), t.as_bytes(), true))
            || n.text.iter().any(|t| name.contains(t.as_str()));
        let rel = p.strip_prefix(base).unwrap_or(&p).display().to_string();
        if m.is_dir() {
            if named {
                out.push(format!("{rel}/"));
            }
            scan(base, &p, n, skip, out);
        } else if m.is_file() && (named || search(&p, n)) {
            out.push(rel);
        }
    }
}

/// Settings of an erasure.
pub struct EraseOptions<'a> {
    pub confirm: bool,
    pub reason: &'a str,
    pub by: &'a str,
    /// `register_key` of the configuration (required with `confirm`).
    pub key: Option<&'a str>,
}

pub const REASONS: [&str; 3] = ["withdrawal", "expiry", "rejected"];

/// Erase every capture of the entries and every record `inkinbox` keeps of
/// them, verify, write the proof and reduce the entries. Without `confirm`,
/// report what would be done and change nothing.
pub fn erase(
    ctx: &Context,
    r: &mut Register,
    found: &[usize],
    opts: &EraseOptions,
) -> Result<Outcome, String> {
    if !REASONS.contains(&opts.reason) {
        return Err(format!("--reason must be one of {}", REASONS.join(", ")));
    }
    let mut o = Outcome::default();
    let todo: Vec<usize> = found
        .iter()
        .copied()
        .filter(|&i| r.entries[i].erasure.is_none())
        .collect();
    for &i in found {
        if let Some(x) = &r.entries[i].erasure {
            o.done
                .push(format!("{}: erased already on {}", r.entries[i].id, x.at));
        }
    }
    if todo.is_empty() {
        o.complete = true;
        return Ok(o);
    }
    let key = match (opts.confirm, opts.key) {
        (true, None) => return Err("no register_key in the configuration".into()),
        (_, k) => k,
    };
    let verb = |done: &str, would: &str| {
        if opts.confirm {
            done.to_string()
        } else {
            format!("would {would}")
        }
    };

    // What these entries cover.
    let captures: Vec<Filed> = todo
        .iter()
        .flat_map(|&i| r.entries[i].captures.clone())
        .collect();
    let uploads: Vec<String> = todo
        .iter()
        .filter_map(|&i| r.entries[i].upload.as_ref().map(|u| u.sha256.clone()))
        .collect();
    let named = todo.iter().any(|&i| r.entries[i].choices.name.is_some());
    let shas: BTreeSet<String> = captures
        .iter()
        .map(|c| c.sha256.clone())
        .chain(uploads.iter().cloned())
        .collect();
    let places: BTreeSet<String> = captures.iter().map(|c| c.place.clone()).collect();
    let folders: BTreeSet<String> = captures.iter().map(|c| c.folder().to_string()).collect();
    let log = ingest::read_log(ctx);
    let sessions: BTreeSet<String> = log
        .iter()
        .filter(|row| {
            row["status"] == "session" && row["sha256"].as_str().is_some_and(|s| shas.contains(s))
        })
        .filter_map(|row| row["session"].as_str().map(|s| format!("session-{s}")))
        .collect();
    let mut needles = Needles::default();
    for s in &shas {
        needles.text.insert(s.clone());
        needles.text.insert(s[..16].to_string());
        needles.files.insert(s.clone());
    }
    needles.names.extend(folders.iter().cloned());
    needles.names.extend(sessions.iter().cloned());
    for c in &captures {
        if let Ok(s) = read_stored(ctx, &c.place) {
            for (name, bytes) in &s.files {
                if name.ends_with(".inkml") {
                    needles.files.insert(ingest::sha256(bytes));
                }
            }
        }
    }

    // 1. Block: restricted at once, so kits stop selecting the captures even
    // if a later step fails.
    if opts.confirm {
        for &i in &todo {
            let e = &mut r.entries[i];
            e.restricted = true;
            e.history
                .push(event(opts.by, "erasure-started", opts.reason));
        }
        save(&ctx.private_root, r)?;
    }
    o.done.push(verb(
        "blocked: every capture restricted from training",
        "block every capture from training first",
    ));

    let mut steps: Vec<&str> = vec!["blocked"];
    let mut failed = false;

    // 2. Folders: the capture or quarantine folder, with its ZIP, notes and
    // analysis results.
    for c in &captures {
        let dir = match place_dir(ctx, &c.place) {
            Ok(d) => d,
            Err(e) => {
                o.manual.push(format!("{}: {e}; erase it by hand", c.place));
                failed = true;
                continue;
            }
        };
        match fs::symlink_metadata(&dir) {
            Err(_) => o.done.push(format!("{}: gone already", c.place)),
            Ok(m) if !m.is_dir() => {
                o.manual
                    .push(format!("{}: not a plain folder; erase it by hand", c.place));
                failed = true;
            }
            Ok(_) => {
                let others: Vec<String> = listed(&dir)
                    .into_iter()
                    .map(|(s, _)| s)
                    .filter(|s| !shas.contains(s))
                    .collect();
                if !others.is_empty() {
                    o.manual.push(format!(
                        "{}: also holds other files listed in SHA256SUMS; erase this capture by hand",
                        c.place
                    ));
                    failed = true;
                    continue;
                }
                if opts.confirm {
                    if let Err(e) = fs::remove_dir_all(&dir) {
                        o.manual.push(format!("{}: {e}", c.place));
                        failed = true;
                        continue;
                    }
                }
                o.done.push(format!(
                    "{}: {}",
                    c.place,
                    verb(
                        "folder erased (ZIP, notes, analysis)",
                        "erase the folder (ZIP, notes, analysis)"
                    )
                ));
            }
        }
    }
    steps.push("captures");

    // 3. Corpora fed from accepted maths and multi-line captures.
    if let Some(checkout) = &ctx.checkout {
        for dataset in [MATH_DATASET, MULTILINE_DATASET] {
            let raw = checkout.join("data/raw").join(dataset);
            let mut removed = 0;
            for entry in fs::read_dir(&raw).into_iter().flatten().flatten() {
                let p = entry.path();
                if !is_file(&p) || p.extension().is_none_or(|x| x != "zip") {
                    continue;
                }
                let ours = fs::read(&p).is_ok_and(|b| shas.contains(&ingest::sha256(&b)));
                if ours {
                    if opts.confirm {
                        if let Err(e) = fs::remove_file(&p) {
                            o.manual.push(format!("data/raw/{dataset}: {e}"));
                            failed = true;
                            continue;
                        }
                    }
                    removed += 1;
                }
            }
            if removed == 0 {
                continue;
            }
            o.done.push(format!(
                "data/raw/{dataset}: {}",
                verb(
                    &format!("{removed} ZIP(s) erased"),
                    &format!("erase {removed} ZIP(s)")
                )
            ));
            let generated = checkout.join("data/generated").join(dataset);
            if opts.confirm && is_dir(&generated) {
                if let Err(e) = fs::remove_dir_all(&generated) {
                    o.manual.push(format!("data/generated/{dataset}: {e}"));
                    failed = true;
                    continue;
                }
            }
            let left = fs::read_dir(&raw)
                .into_iter()
                .flatten()
                .flatten()
                .any(|e| e.path().extension().is_some_and(|x| x == "zip"));
            if !opts.confirm {
                o.done.push(format!(
                    "data/generated/{dataset}: would erase it and rebuild it from the remaining ZIPs"
                ));
            } else if left && ctx.rebuild_math {
                let rebuilt = ingest::rebuild_corpus(checkout, dataset);
                if rebuilt.get("error").is_some() {
                    o.manual.push(format!(
                        "data/generated/{dataset} was erased and its rebuild failed: rebuild it \
                         with inkcorpus convert (scripts/add-math-capture.sh)"
                    ));
                } else {
                    o.done
                        .push(format!("data/generated/{dataset}: erased and rebuilt"));
                }
            } else if left {
                o.manual.push(format!(
                    "data/generated/{dataset} was erased: rebuild it from data/raw/{dataset}"
                ));
            } else {
                o.done.push(format!("data/generated/{dataset}: erased"));
            }
        }
        steps.push("corpora");
    } else if captures
        .iter()
        .any(|c| c.status == "accepted" && (c.kind == "math" || c.kind == "multiline"))
    {
        o.manual.push(
            "No recognition_checkout configured: erase the copies in data/raw/ and \
             data/generated/ of every checkout fed by hand"
                .into(),
        );
    }

    // 4. Intake log rows of these ZIPs (and of any rejected duplicate).
    let keep: Vec<&Value> = log
        .iter()
        .filter(|row| {
            !(row["sha256"].as_str().is_some_and(|s| shas.contains(s))
                || row["destination"]
                    .as_str()
                    .is_some_and(|d| places.contains(d)))
        })
        .collect();
    let dropped = log.len() - keep.len();
    if dropped > 0 {
        if opts.confirm {
            let text: String = keep.iter().map(|v| format!("{v}\n")).collect();
            if let Err(e) = util::replace(&ctx.log(), text.as_bytes()) {
                o.manual.push(format!("ingest/log.jsonl: {e}"));
                failed = true;
            }
        }
        o.done.push(format!(
            "ingest/log.jsonl: {}",
            verb(
                &format!("{dropped} row(s) removed"),
                &format!("remove {dropped} row(s)")
            )
        ));
    }
    steps.push("log");

    // 5. Words index: drop the rows, then rebuild it from the log.
    if let Ok(text) = fs::read_to_string(ctx.words_index()) {
        let kept: Vec<&str> = text
            .lines()
            .filter(|l| {
                serde_json::from_str::<Value>(l).map_or(true, |v| {
                    !v["zip_sha256"].as_str().is_some_and(|s| shas.contains(s))
                })
            })
            .collect();
        let dropped = text.lines().count() - kept.len();
        if dropped > 0 {
            if opts.confirm {
                let body: String = kept.iter().map(|l| format!("{l}\n")).collect();
                if let Err(e) = util::replace(&ctx.words_index(), body.as_bytes()) {
                    o.manual.push(format!("ingest/words-index.jsonl: {e}"));
                    failed = true;
                }
                if let Err(e) = ingest::refresh_words_index(ctx) {
                    o.manual.push(format!(
                        "ingest/words-index.jsonl: rows removed, but the rebuild failed: {e}"
                    ));
                }
            }
            o.done.push(format!(
                "ingest/words-index.jsonl: {}",
                verb(
                    &format!("{dropped} row(s) removed"),
                    &format!("remove {dropped} row(s)")
                )
            ));
        }
    }
    steps.push("words-index");

    // 6. Routing decisions of these captures.
    let decisions = registry::remove(
        &ctx.private_root,
        |capture, sha| {
            shas.contains(sha) || folders.contains(capture.split('~').next().unwrap_or_default())
        },
        opts.confirm,
    )?;
    if decisions > 0 {
        o.done.push(format!(
            "registry.toml: {}",
            verb(
                &format!("{decisions} decision(s) or correction(s) removed"),
                &format!("remove {decisions} decision(s) or correction(s)")
            )
        ));
    }
    steps.push("registry");

    // 7. Uploads left in ingest/tmp/ by an interrupted upload.
    for entry in fs::read_dir(ctx.tmp()).into_iter().flatten().flatten() {
        let p = entry.path();
        if is_file(&p) && fs::read(&p).is_ok_and(|b| shas.contains(&ingest::sha256(&b))) {
            if opts.confirm {
                let _ = fs::remove_file(&p);
            }
            o.done.push(verb(
                "ingest/tmp/: an interrupted upload erased",
                "erase an interrupted upload in ingest/tmp/",
            ));
        }
    }

    o.manual.extend(checklist(named));
    if !opts.confirm {
        return Ok(o);
    }

    // 8. Verify: nothing under the private root (but the register, reduced
    // below) or the checkout's capture corpora names these captures.
    let skip = vec![path(&ctx.private_root)];
    scan(
        &ctx.private_root,
        &ctx.private_root,
        &needles,
        &skip,
        &mut o.leftovers,
    );
    if let Some(checkout) = &ctx.checkout {
        for dataset in [MATH_DATASET, MULTILINE_DATASET] {
            for sub in ["data/raw", "data/generated"] {
                let d = checkout.join(sub).join(dataset);
                let mut found = Vec::new();
                scan(checkout, &d, &needles, &[], &mut found);
                o.leftovers
                    .extend(found.into_iter().map(|p| format!("checkout: {p}")));
            }
        }
    }
    o.complete = !failed && o.leftovers.is_empty();

    // 9. Proof without content, then the reduced register entries.
    let key = key.unwrap_or_default();
    let (_, at) = util::now();
    let record = json!({
        "at": at,
        "by": opts.by,
        "reason": opts.reason,
        "scope": "all",
        "entries": todo.len(),
        "captures": captures.iter().map(|c| keyed_hash(key, c.folder())).collect::<Vec<_>>(),
        "zips": shas.iter().map(|s| keyed_hash(key, s)).collect::<Vec<_>>(),
        "places": steps,
        "verified": o.complete,
        "leftovers": o.leftovers.len(),
    });
    util::private_dir(&dir(&ctx.private_root)).map_err(|e| e.to_string())?;
    util::append_line(&dir(&ctx.private_root).join(ERASURES), &record.to_string())
        .map_err(|e| e.to_string())?;
    if !o.complete {
        o.done.push(
            "not complete: the register entry keeps its details until a later run verifies the \
             erasure"
                .into(),
        );
        return Ok(o);
    }
    for &i in &todo {
        let e = &mut r.entries[i];
        let count = e.captures.len();
        e.sender_hash = e.sender.take().map(|a| keyed_hash(key, &a));
        e.subject = None;
        e.upload = None;
        e.captures.clear();
        e.choices.name = None;
        e.history.push(event(opts.by, "erased", opts.reason));
        e.erasure = Some(Erasure {
            at: at.clone(),
            reason: opts.reason.to_string(),
            scope: "all".into(),
            captures: count,
        });
    }
    save(&ctx.private_root, r)?;
    // The reduced register must not name what was erased.
    let mut left = Vec::new();
    let reg = path(&ctx.private_root);
    if search(&reg, &needles) {
        left.push(format!("{DIR}/{REGISTER}"));
    }
    if !left.is_empty() {
        o.complete = false;
        o.leftovers.extend(left);
    }
    o.done.push(verb(
        "register entry reduced to the proof of consent and withdrawal; erasure recorded in consent/erasures.jsonl",
        "",
    ));
    Ok(o)
}

// ---------------------------------------------------------------------------
// Notice version, terms and rectification.

/// Set or correct the notice version of an existing entry, named by its id
/// or by the SHA-256 of its uploaded ZIP. Returns the previous version.
pub fn set_notice(
    ctx: &Context,
    which: &str,
    version: &str,
    by: &str,
) -> Result<Option<String>, String> {
    let version = Sender::new(None, None, None, Some(version))?
        .notice
        .ok_or("give a notice version such as 1.0")?;
    let mut r = load(&ctx.private_root)?;
    let which = which.to_ascii_lowercase();
    let e = r
        .entries
        .iter_mut()
        .find(|e| e.id == which || e.upload.as_ref().is_some_and(|u| u.sha256 == which))
        .ok_or("no register entry with this id or ZIP SHA-256")?;
    if e.notice.as_deref() == Some(version.as_str()) {
        return Err(format!("the notice version is already {version}"));
    }
    let old = e.notice.replace(version.clone());
    let detail = match &old {
        Some(o) => format!("{o} -> {version}"),
        None => format!("set to {version}"),
    };
    e.history.push(event(by, "notice", &detail));
    save(&ctx.private_root, &r)?;
    Ok(old)
}

/// Years of keeping a contribution after the writer's last contribution.
pub const CONTRIBUTION_YEARS: u32 = 3;
/// Years of keeping the reduced proof after the end of processing.
pub const PROOF_YEARS: u32 = 5;

/// A date `YYYY-MM-DD` plus whole years (29 February stays as written;
/// dates compare as text).
fn plus_years(date: &str, years: u32) -> Option<String> {
    let y: u32 = date.get(..4)?.parse().ok()?;
    Some(format!("{}{}", y + years, date.get(4..10)?))
}

/// Day of an entry's contribution: the date received, else the day it was
/// recorded.
fn contributed(e: &Entry) -> String {
    e.received
        .clone()
        .unwrap_or_else(|| e.recorded.get(..10).unwrap_or_default().to_string())
}

/// Entries past their term on `today` (`YYYY-MM-DD`): contributions more than
/// three years after the writer's last one (same sender address; an entry
/// without address is its own writer), to erase with `request … erase`, and
/// reduced proofs more than five years after their erasure, purged here
/// with `confirm`, as are erasure records older than five years.
pub fn terms(ctx: &Context, today: &str, confirm: bool, by: &str) -> Result<Outcome, String> {
    if !valid_date(today) {
        return Err("--today must be YYYY-MM-DD".into());
    }
    let mut r = load(&ctx.private_root)?;
    let mut o = Outcome {
        complete: true,
        ..Outcome::default()
    };
    // The writer's last contribution, by sender address.
    let mut last: BTreeMap<String, String> = BTreeMap::new();
    for e in r.entries.iter().filter(|e| e.erasure.is_none()) {
        let key = e.sender.clone().unwrap_or_else(|| e.id.clone());
        let day = contributed(e);
        let slot = last.entry(key).or_default();
        if day > *slot {
            *slot = day;
        }
    }
    for e in r.entries.iter().filter(|e| e.erasure.is_none()) {
        let key = e.sender.clone().unwrap_or_else(|| e.id.clone());
        let end = plus_years(&last[&key], CONTRIBUTION_YEARS).unwrap_or_default();
        if end.as_str() < today {
            o.manual.push(format!(
                "{}: contribution of {}, writer's last contribution {} (term {end}): \
                 erase with inkinbox request --entry {} erase --reason expiry",
                e.id,
                contributed(e),
                last[&key],
                e.id
            ));
        }
    }
    let expired = |e: &Entry| {
        e.erasure.as_ref().is_some_and(|x| {
            plus_years(x.at.get(..10).unwrap_or_default(), PROOF_YEARS)
                .is_some_and(|end| end.as_str() < today)
        })
    };
    let purge: Vec<String> = r
        .entries
        .iter()
        .filter(|e| expired(e))
        .map(|e| e.id.clone())
        .collect();
    for id in &purge {
        o.done.push(format!(
            "{id}: reduced proof past its term ({PROOF_YEARS} years after the erasure): {}",
            if confirm { "purged" } else { "would purge" }
        ));
    }
    let records = dir(&ctx.private_root).join(ERASURES);
    let lines: Vec<String> = fs::read_to_string(&records)
        .unwrap_or_default()
        .lines()
        .map(str::to_string)
        .collect();
    let keep: Vec<&String> = lines
        .iter()
        .filter(|l| {
            let at = serde_json::from_str::<Value>(l).ok().and_then(|v| {
                v["at"]
                    .as_str()
                    .map(|s| s.get(..10).unwrap_or_default().to_string())
            });
            !at.and_then(|a| plus_years(&a, PROOF_YEARS))
                .is_some_and(|end| end.as_str() < today)
        })
        .collect();
    // Earlier purge traces past their term go too, without a new trace.
    let traces = lines
        .iter()
        .filter(|l| l.contains("\"purge\"") && !keep.contains(l))
        .count();
    let old = lines.len() - keep.len() - traces;
    if old > 0 {
        o.done.push(format!(
            "consent/erasures.jsonl: {old} record(s) past their term: {}",
            if confirm { "purged" } else { "would purge" }
        ));
    }
    if confirm {
        if !purge.is_empty() {
            r.entries.retain(|e| !purge.contains(&e.id));
            save(&ctx.private_root, &r)?;
        }
        if old + traces > 0 {
            let text: String = keep.iter().map(|l| format!("{l}\n")).collect();
            util::replace(&records, text.as_bytes()).map_err(|e| e.to_string())?;
        }
        if !purge.is_empty() || old > 0 {
            // A trace without content that a purge happened.
            let (_, at) = util::now();
            util::append_line(
                &records,
                &json!({"at": at, "by": by, "purge": {"proofs": purge.len(), "records": old}})
                    .to_string(),
            )
            .map_err(|e| e.to_string())?;
        }
    }
    if o.manual.is_empty() && purge.is_empty() && old == 0 {
        o.done.push(format!("nothing past its term on {today}"));
    }
    Ok(o)
}

/// Replace the credit line of a generated `CONSENT.md` or `NOTE.md`.
fn rewrite_credit(text: &str, line: &str) -> String {
    let mut out = String::new();
    let mut done = false;
    for l in text.lines() {
        if !done && l.starts_with("- Writer credit:") {
            out.push_str(line);
            done = true;
        } else {
            out.push_str(l);
        }
        out.push('\n');
    }
    if !done {
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// Change the credit of the entries: a new name, or anonymous (`None`).
/// Updates the register and the generated notes next to the captures; the
/// received ZIP, whose manifest keeps the original credit, is never changed.
pub fn rename(
    ctx: &Context,
    r: &mut Register,
    found: &[usize],
    name: Option<&str>,
    confirm: bool,
    by: &str,
) -> Result<Outcome, String> {
    let name = match name.map(str::trim) {
        Some(n) if !capture::short_text(n) => {
            return Err("the name must be 1 to 64 characters, one line, single spaces".into())
        }
        n => n.map(str::to_string),
    };
    let mut o = Outcome {
        complete: true,
        ..Outcome::default()
    };
    let (date, _) = util::now();
    let credit = if name.is_some() { "named" } else { "anonymous" };
    let line = match &name {
        Some(n) => format!(
            "- Writer credit: named, \"{n}\" (changed on {date} at the writer's request; the \
             manifest.json in the ZIP keeps the original credit) (private: consent register only)."
        ),
        None => format!(
            "- Writer credit: anonymous (\"InkCommons volunteers\") (changed on {date} at the \
             writer's request; the manifest.json in the ZIP keeps the original credit)."
        ),
    };
    let mut changed = false;
    for &i in found {
        let e = &mut r.entries[i];
        if e.erasure.is_some() {
            o.done.push(format!("{}: erased, nothing to rename", e.id));
            continue;
        }
        if e.choices.credit == credit && e.choices.name == name {
            o.done.push(format!("{}: credit already {credit}", e.id));
            continue;
        }
        for c in &e.captures {
            let Ok(d) = place_dir(ctx, &c.place) else {
                continue;
            };
            for note in ["CONSENT.md", "NOTE.md"] {
                let p = d.join(note);
                if !is_file(&p) {
                    continue;
                }
                if confirm {
                    let text = fs::read_to_string(&p).map_err(|e| e.to_string())?;
                    util::replace(&p, rewrite_credit(&text, &line).as_bytes())
                        .map_err(|e| e.to_string())?;
                }
                o.done.push(format!(
                    "{}/{note}: {}",
                    c.place,
                    if confirm {
                        "credit line updated"
                    } else {
                        "would update the credit line"
                    }
                ));
            }
        }
        o.done.push(format!(
            "{}: credit {} {credit} in the consent register",
            e.id,
            if confirm { "set to" } else { "would be set to" }
        ));
        if confirm {
            e.choices.credit = credit.to_string();
            e.choices.name = name.clone();
            // No name in the history: it outlives an erasure.
            e.history
                .push(event(by, "credit", &format!("changed to {credit}")));
            changed = true;
        }
    }
    if changed {
        save(&ctx.private_root, r)?;
    }
    o.done.push(
        "The received ZIPs are never changed: their manifest.json keeps the original credit."
            .into(),
    );
    o.manual = vec![
        "Credits file: apply the change at its next version.".into(),
        "Reply to the writer to confirm.".into(),
    ];
    Ok(o)
}

/// What `inkinbox` cannot reach.
fn checklist(named: bool) -> Vec<String> {
    let mut out = vec![
        "Mailbox: delete the contribution e-mails (inbox, archive and trash), and the request \
         once answered."
            .to_string(),
        "Trained models: models already trained keep what they learned; they are not recalled. \
         Later runs no longer select these captures."
            .into(),
        "Published datasets and anonymous aggregates: not recalled. Check that no pending \
         publication includes these captures."
            .into(),
        "Copies outside the private root: kit work directories, frozen training or evaluation \
         manifests listing these samples, temporary copies on a compute machine. Delete or \
         revise them."
            .into(),
    ];
    if named {
        out.push("Credits: remove the name at the next version of the credits file.".into());
    }
    out.push("Reply to the writer to confirm the erasure.".into());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_checked_and_lowercased() {
        assert_eq!(
            normalise_address("  Writer.One+ink@Example.ORG ").unwrap(),
            "writer.one+ink@example.org"
        );
        for bad in [
            "",
            "writer",
            "writer@",
            "@example.org",
            "a@b",
            "a b@example.org",
            "a@@example.org",
            "a@example..org",
            ".a@example.org",
            "a@-example.org",
            "a@example.o",
            "é@example.org",
            "a@example.org\nb",
        ] {
            assert!(normalise_address(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn dates_and_subjects() {
        assert!(valid_date("2026-12-20") && valid_date("2028-02-29"));
        for bad in [
            "2026-02-29",
            "2026-13-01",
            "2026-1-01",
            "20261220",
            "2026-12-32",
        ] {
            assert!(!valid_date(bad), "{bad}");
        }
        assert_eq!(
            clean_subject("  [InkCommons]  Contribution – words ").unwrap(),
            "[InkCommons] Contribution – words"
        );
        assert!(clean_subject("a\nb").is_err() && clean_subject("  ").is_err());
    }

    #[test]
    fn hmac_matches_rfc_4231() {
        // RFC 4231, test case 2.
        assert_eq!(
            keyed_hash("Jefe", "what do ya want for nothing?"),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
    }

    #[test]
    fn whole_names_are_not_prefixes() {
        assert!(contains(
            b"captures/2026-01-02-words-fr/x",
            b"2026-01-02-words-fr",
            true
        ));
        assert!(!contains(
            b"captures/2026-01-02-words-fr-2/x",
            b"2026-01-02-words-fr",
            true
        ));
        assert!(contains(
            b"a 2026-01-02-words-fr-2 2026-01-02-words-fr\n",
            b"2026-01-02-words-fr",
            true
        ));
    }
}
