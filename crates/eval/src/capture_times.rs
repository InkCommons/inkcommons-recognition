//! When a capture sample was written: the optional per-sample `startedAt`
//! (first pen-down) and `endedAt` (last pen-up, the last point of the last
//! stroke) of the words, maths and multi-line capture manifests, and the
//! InkML context `<timestamp xml:id="start" timeString="…"/>` the T channel
//! counts from (docs/spec/inkml-profile.md).
//!
//! Times are ISO 8601 UTC with milliseconds and `Z`, as JavaScript's
//! `Date.prototype.toISOString` writes them: `2026-12-19T17:03:23.758Z`.
//! They are checked and kept as written, never normalised. Pages show them
//! in local time; files keep UTC. `endedAt` is not in the InkML: it is
//! `startedAt` plus the last T, to within 1 ms, which is not enforced.

use serde_json::Value;

const XML_NS: &str = "http://www.w3.org/XML/1998/namespace";

fn days_in_month(year: u32, month: u32) -> u32 {
    match month {
        2 if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Exactly `^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}\.\d{3}Z$` and a real UTC
/// time, so that it reads back unchanged (no 30 February, no hour 24, no
/// leap second).
pub fn is_utc(at: &str) -> bool {
    let b = at.as_bytes();
    let shape = b.len() == 24
        && b.iter().enumerate().all(|(i, c)| match i {
            4 | 7 => *c == b'-',
            10 => *c == b'T',
            13 | 16 => *c == b':',
            19 => *c == b'.',
            23 => *c == b'Z',
            _ => c.is_ascii_digit(),
        });
    if !shape {
        return false;
    }
    let n = |r: std::ops::Range<usize>| at[r].parse::<u32>().expect("ASCII digits");
    let (year, month, day) = (n(0..4), n(5..7), n(8..10));
    (1..=12).contains(&month)
        && (1..=days_in_month(year, month)).contains(&day)
        && n(11..13) < 24
        && n(14..16) < 60
        && n(17..19) < 60
}

/// The optional `(startedAt, endedAt)` of a manifest sample, as written:
/// both or neither, each [`is_utc`], and the end never before the start.
pub fn sample(s: &Value) -> Result<Option<(String, String)>, String> {
    let (start, end) = match (s.get("startedAt"), s.get("endedAt")) {
        (None, None) => return Ok(None),
        (Some(start), Some(end)) => (start, end),
        _ => return Err("startedAt and endedAt: both or neither".into()),
    };
    let time = |v: &Value, key: &str| {
        v.as_str()
            .filter(|t| is_utc(t))
            .map(String::from)
            .ok_or_else(|| format!("{key}: ISO 8601 UTC time with milliseconds and Z"))
    };
    let (start, end) = (time(start, "startedAt")?, time(end, "endedAt")?);
    // Same fixed format: the text order is the time order.
    if end < start {
        return Err("endedAt is before startedAt".into());
    }
    Ok(Some((start, end)))
}

/// The InkML's start timestamp against the sample's `startedAt`: with it,
/// the last element of the top-level `<context>` is
/// `<timestamp xml:id="start" timeString="…"/>` with the same time, and the
/// only timestamp there; without it, the context has no timestamp.
pub fn inkml(xml: &str, started: Option<&str>) -> Result<(), String> {
    let doc = roxmltree::Document::parse(xml).map_err(|e| format!("InkML: {e}"))?;
    let context = doc
        .root_element()
        .children()
        .find(|n| n.has_tag_name("context"));
    let stamps = context.map_or(0, |c| {
        c.children().filter(|n| n.has_tag_name("timestamp")).count()
    });
    let last = context.and_then(|c| c.children().rfind(|n| n.is_element()));
    match started {
        None if stamps == 0 => Ok(()),
        None => Err("InkML timestamp without startedAt".into()),
        Some(_) if stamps == 0 => Err("InkML has no timestamp for startedAt".into()),
        Some(time) => {
            let ok = stamps == 1
                && last.is_some_and(|n| {
                    n.has_tag_name("timestamp")
                        && n.attribute((XML_NS, "id")) == Some("start")
                        && n.attribute("timeString") == Some(time)
                });
            if ok {
                Ok(())
            } else {
                Err("InkML start timestamp differs from startedAt".into())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const START: &str = "2026-12-19T17:17:15.851Z";
    const END: &str = "2026-12-19T17:17:16.402Z";

    #[test]
    fn only_real_utc_times_with_milliseconds_are_accepted() {
        for good in [
            START,
            "2028-02-29T00:00:00.000Z",
            "2026-12-31T23:59:59.999Z",
        ] {
            assert!(is_utc(good), "{good}");
        }
        for bad in [
            "",
            "2026-12-19T17:03:23Z",
            "2026-12-19T17:03:23.75Z",
            "2026-12-19T17:03:23.7580Z",
            "2026-12-19T17:03:23.758",
            "2026-12-19T17:03:23.758z",
            "2026-12-19T18:03:23.758+01:00",
            "2026-12-19 17:03:23.758Z",
            "2026-02-29T00:00:00.000Z",
            "2026-02-30T00:00:00.000Z",
            "2026-13-01T00:00:00.000Z",
            "2026-04-31T00:00:00.000Z",
            "2026-12-00T00:00:00.000Z",
            "2026-12-19T24:00:00.000Z",
            "2026-12-19T23:60:00.000Z",
            "2026-12-31T23:59:60.000Z",
            "+026-12-19T17:03:23.758Z",
            "２026-12-19T17:03:23.758Z",
        ] {
            assert!(!is_utc(bad), "{bad}");
        }
    }

    #[test]
    fn times_are_both_or_neither_utc_and_ordered() {
        assert_eq!(sample(&json!({})).unwrap(), None);
        assert_eq!(
            sample(&json!({"startedAt": START, "endedAt": END})).unwrap(),
            Some((START.into(), END.into()))
        );
        assert!(sample(&json!({"startedAt": START, "endedAt": START})).is_ok());
        for bad in [
            json!({"startedAt": START}),
            json!({"endedAt": END}),
            json!({"startedAt": END, "endedAt": START}),
            json!({"startedAt": START, "endedAt": null}),
            json!({"startedAt": null, "endedAt": null}),
            json!({"startedAt": "2026-12-19T17:17:15Z", "endedAt": END}),
            json!({"startedAt": "2026-12-19T18:17:15.851+01:00", "endedAt": END}),
            json!({"startedAt": "2026-02-30T17:17:15.851Z", "endedAt": END}),
            json!({"startedAt": 1, "endedAt": END}),
        ] {
            assert!(sample(&bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_inkml_start_timestamp_matches() {
        let doc = |stamp: &str| {
            format!(
                "<ink xmlns=\"http://www.w3.org/2003/InkML\">\n  <context>\n    <traceFormat>\
                 <channel name=\"X\"/><channel name=\"Y\"/></traceFormat>{stamp}\n  </context>\n\
                 <trace xml:id=\"t0\">0 0</trace></ink>"
            )
        };
        let stamp =
            |id: &str, at: &str| format!("\n    <timestamp xml:id=\"{id}\" timeString=\"{at}\"/>");
        assert!(inkml(&doc(&stamp("start", START)), Some(START)).is_ok());
        assert!(inkml(&doc(""), None).is_ok());
        assert!(inkml(&doc(""), Some(START)).is_err());
        assert!(inkml(&doc(&stamp("start", START)), None).is_err());
        assert!(inkml(&doc(&stamp("start", START)), Some(END)).is_err());
        assert!(inkml(&doc(&stamp("t1", START)), Some(START)).is_err());
        let twice = stamp("start", START) + &stamp("again", START);
        assert!(inkml(&doc(&twice), Some(START)).is_err());
    }
}
