//! Key dates of a capture for the page: when it was written, received,
//! last routed and last analysed.
//!
//! Every time inkinbox stores is UTC, ISO 8601 with `Z`
//! (`YYYY-MM-DDTHH:MM:SSZ`, see `util::now`). The page shows them in the
//! browser's time zone. Values read from files are parsed tolerantly:
//! `Z` or a numeric offset (`+01:00`) are converted to UTC; a value with no
//! offset is assumed to be UTC already and is flagged `assumed_utc`. Nothing
//! is rewritten on disk. A date that cannot be read is left out (`null`),
//! never guessed.

use crate::analysis;
use crate::registry::Registry;
use crate::store::{Loaded, Source};
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// A time read from a file, normalised to UTC.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Utc {
    /// `YYYY-MM-DDTHH:MM:SS(.fff)Z`.
    pub at: String,
    /// The stored value had no offset; read as UTC.
    pub assumed: bool,
}

fn digits(s: &str) -> Option<i64> {
    (!s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
        .then(|| s.parse().ok())
        .flatten()
}

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn days_in_month(y: i64, m: i64) -> i64 {
    match m {
        2 if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Parse `YYYY-MM-DDTHH:MM:SS[.fraction][Z|±HH:MM|±HHMM]`.
pub fn parse(s: &str) -> Option<Utc> {
    let s = s.trim();
    if s.len() < 19 || !s.is_char_boundary(19) {
        return None;
    }
    let (main, rest) = s.split_at(19);
    let b = main.as_bytes();
    if b[4] != b'-'
        || b[7] != b'-'
        || !matches!(b[10], b'T' | b't' | b' ')
        || b[13] != b':'
        || b[16] != b':'
    {
        return None;
    }
    let y = digits(&main[0..4])?;
    let mo = digits(&main[5..7])?;
    let d = digits(&main[8..10])?;
    let h = digits(&main[11..13])?;
    let mi = digits(&main[14..16])?;
    let se = digits(&main[17..19])?;
    if !(1..=12).contains(&mo) || d < 1 || d > days_in_month(y, mo) || h > 23 || mi > 59 || se > 59
    {
        return None;
    }
    let (fraction, zone) = match rest.strip_prefix('.') {
        Some(r) => {
            let n = r.bytes().take_while(u8::is_ascii_digit).count();
            if n == 0 || n > 9 {
                return None;
            }
            (Some(&r[..n.min(3)]), &r[n..])
        }
        None => (None, rest),
    };
    let (offset, assumed) = match zone {
        "Z" | "z" => (0, false),
        "" => (0, true),
        z => {
            let sign = match z.as_bytes()[0] {
                b'+' => 1,
                b'-' => -1,
                _ => return None,
            };
            let hm = z[1..].replace(':', "");
            if hm.len() != 4 {
                return None;
            }
            let (oh, om) = (digits(&hm[..2])?, digits(&hm[2..])?);
            if oh > 23 || om > 59 {
                return None;
            }
            (sign * (oh * 60 + om) * 60, false)
        }
    };
    let secs = days_from_civil(y, mo, d) * 86_400 + h * 3600 + mi * 60 + se - offset;
    if secs < 0 {
        return None;
    }
    let (_, time) = crate::util::stamp(secs as u64);
    let at = match fraction {
        Some(f) => format!("{}.{f:0<3}Z", &time[..19]),
        None => time,
    };
    Some(Utc { at, assumed })
}

fn value(s: &Value) -> Option<Utc> {
    parse(s.as_str()?)
}

fn time(u: &Utc) -> Value {
    if u.assumed {
        json!({"at": u.at, "assumed_utc": true})
    } else {
        json!({"at": u.at})
    }
}

/// The time stamp in a file name written by the site's demo page
/// (`inkcommons-YYYY-MM-DDTHH-MM-SS.inkml`, from `toISOString`, so UTC).
fn file_stamp(name: &str) -> Option<Utc> {
    let stem = name.strip_prefix("inkcommons-")?.strip_suffix(".inkml")?;
    if stem.len() != 19 {
        return None;
    }
    let b = stem.as_bytes();
    if b[13] != b'-' || b[16] != b'-' {
        return None;
    }
    parse(&format!(
        "{}:{}:{}Z",
        &stem[..13],
        &stem[14..16],
        &stem[17..19]
    ))
}

/// When the ink was written, as far as the files say: the first `startedAt`
/// and the last `endedAt` of the samples (capture pages since 2026-12-19),
/// else the end of an Evaluate run (`run.at`), or the export stamp of a raw
/// InkML file from the demo page.
fn captured(l: &Loaded) -> Value {
    let samples = l.manifest["samples"].as_array().into_iter().flatten();
    let (mut first, mut last): (Option<Utc>, Option<Utc>) = (None, None);
    for s in samples {
        if let (Some(a), Some(b)) = (value(&s["startedAt"]), value(&s["endedAt"])) {
            if first.as_ref().is_none_or(|f| a.at < f.at) {
                first = Some(a);
            }
            if last.as_ref().is_none_or(|l| b.at > l.at) {
                last = Some(b);
            }
        }
    }
    if let (Some(first), Some(last)) = (first, last) {
        return json!({"first": time(&first), "last": time(&last), "basis": "samples"});
    }
    if let Some(u) = value(&l.manifest["run"]["at"]) {
        return json!({"first": null, "last": time(&u), "basis": "run"});
    }
    if let Source::Raw { file, .. } = &l.source {
        let name = l.manifest["file"].as_str().unwrap_or(file);
        if let Some(u) = file_stamp(name).or_else(|| file_stamp(file)) {
            return json!({"first": null, "last": time(&u), "basis": "file-name"});
        }
    }
    Value::Null
}

/// Intake log times of accepted files, by SHA-256.
pub fn received_index(log: &[Value]) -> BTreeMap<String, Value> {
    log.iter()
        .filter(|e| e["status"] == "accepted")
        .filter_map(|e| Some((e["sha256"].as_str()?.to_string(), e["at"].clone())))
        .collect()
}

/// The latest decision about this capture and these bytes.
fn decision(r: &Registry, l: &Loaded) -> Value {
    r.decisions
        .iter()
        .filter(|d| d.capture == l.id && d.zip_sha256 == l.sha256)
        .filter_map(|d| Some((parse(&d.at)?, d)))
        .max_by(|a, b| a.0.at.cmp(&b.0.at))
        .map(|(u, d)| {
            let mut v = time(&u);
            v["route"] = json!(d.route.as_str());
            v["split"] = json!(d.split);
            v["samples"] = json!(d.samples.len());
            v
        })
        .unwrap_or(Value::Null)
}

/// The latest finished analysis of these bytes. Final test lists are never
/// analysed from the page: `reserved: "test"` instead.
fn analysed(l: &Loaded) -> Value {
    if crate::registry::test_list(&l.capture) {
        return json!({"reserved": "test"});
    }
    analysis::results(&l.analysis_dir)
        .filter(|r| r["zip_sha256"] == l.sha256.as_str())
        .and_then(|r| value(&r["finished"]))
        .map(|u| time(&u))
        .unwrap_or(Value::Null)
}

/// The four dates of a capture. Each is `null` when unknown.
pub fn of(l: &Loaded, received: &BTreeMap<String, Value>, registry: &Registry) -> Value {
    json!({
        "captured": captured(l),
        "received": received.get(&l.sha256).and_then(value).map(|u| time(&u)),
        "decision": decision(registry, l),
        "analysed": analysed(l),
    })
}

/// Columns the list sorts on.
pub const SORTS: [&str; 4] = ["received", "captured", "decision", "analysed"];

/// The UTC time a row sorts by in a column, if known.
pub fn key<'a>(row: &'a Value, column: &str) -> Option<&'a str> {
    let d = &row["dates"][column];
    match column {
        "captured" => d["last"]["at"].as_str(),
        _ => d["at"].as_str(),
    }
}

/// Sort rows on a date column; unknown dates always come last. The sort is
/// stable: equal dates keep the folder order (newest folder name first).
pub fn sort(rows: &mut [Value], column: &str, descending: bool) {
    rows.sort_by(|a, b| match (key(a, column), key(b, column)) {
        (Some(x), Some(y)) if descending => y.cmp(x),
        (Some(x), Some(y)) => x.cmp(y),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => std::cmp::Ordering::Equal,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utc_values_stay_and_offsets_convert() {
        assert_eq!(
            parse("2026-12-19T15:42:07Z").unwrap().at,
            "2026-12-19T15:42:07Z"
        );
        assert_eq!(
            parse("2026-12-19T15:42:07.123Z").unwrap().at,
            "2026-12-19T15:42:07.123Z"
        );
        let u = parse("2026-12-19T16:42:07+01:00").unwrap();
        assert_eq!((u.at.as_str(), u.assumed), ("2026-12-19T15:42:07Z", false));
        assert_eq!(
            parse("2027-01-01T00:30:00+0100").unwrap().at,
            "2026-12-31T23:30:00Z"
        );
        assert_eq!(
            parse("2026-12-19T23:30:00-05:00").unwrap().at,
            "2026-12-20T04:30:00Z"
        );
    }

    #[test]
    fn values_without_offset_are_flagged() {
        let u = parse("2026-12-19T16:42:07").unwrap();
        assert_eq!((u.at.as_str(), u.assumed), ("2026-12-19T16:42:07Z", true));
    }

    #[test]
    fn bad_values_are_unknown_not_guessed() {
        for s in [
            "",
            "2026-12-19",
            "2026-13-01T00:00:00Z",
            "2026-02-30T00:00:00Z",
            "2026-12-19T24:00:00Z",
            "yesterday",
            "2026-12-19T16:42:07+1",
            "2026-12-19T16:42:07Q",
        ] {
            assert_eq!(parse(s), None, "{s}");
        }
    }

    #[test]
    fn demo_file_names_give_their_utc_stamp() {
        assert_eq!(
            file_stamp("inkcommons-2026-12-19T12-01-16.inkml")
                .unwrap()
                .at,
            "2026-12-19T12:01:16Z"
        );
        assert_eq!(file_stamp("notes.inkml"), None);
        assert_eq!(file_stamp("inkcommons-2026-12-19.inkml"), None);
    }

    #[test]
    fn unknown_dates_sort_last_both_ways() {
        let row = |id: &str, at: Option<&str>| json!({"id": id, "dates": {"received": at.map(|a| json!({"at": a}))}});
        let mut rows = vec![
            row("a", None),
            row("b", Some("2026-12-18T10:00:00Z")),
            row("c", Some("2026-12-19T09:00:00Z")),
        ];
        sort(&mut rows, "received", true);
        let ids: Vec<_> = rows.iter().map(|r| r["id"].as_str().unwrap()).collect();
        assert_eq!(ids, ["c", "b", "a"]);
        sort(&mut rows, "received", false);
        let ids: Vec<_> = rows.iter().map(|r| r["id"].as_str().unwrap()).collect();
        assert_eq!(ids, ["b", "c", "a"]);
    }
}
