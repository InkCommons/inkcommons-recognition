//! The optional reading of a maths capture sample (manifest `kind: "math"`,
//! field `samples[].reading`), written by the site's Evaluate page when a
//! formula was read by the maths model. It mirrors the words manifest v2
//! `reading`, with LaTeX tokens instead of text:
//!
//! ```json
//! "reading": {
//!   "latex": "x ^ { 2 } + 1", "errors": 0, "ter": 0, "exact": true,
//!   "model": { "id": "InkCommons/inkcommons-recognition-preview", "revision": "<40 hex>" },
//!   "outputType": "formula",
//!   "decoding": { "maxCandidates": 5, "latexPrior": false, "priorWeight": null }
//! }
//! ```
//!
//! `latex` is the best reading as canonical LaTeX tokens (NFC, one space
//! between tokens, empty when nothing was read). `errors` is the token edit
//! distance to the sample's `latex`, `ter` that distance over the number of
//! truth tokens, `exact` whether it is 0: all three are recomputed here.
//! `decoding` follows the words rule (at most 16 identifier keys, each null,
//! a boolean, a number, a short string or a short list) and must say
//! whether the LaTeX prior (M8.11c) was on, as `latexPrior`.

use serde_json::Value;
use unicode_normalization::is_nfc;

/// The longest reading accepted, in characters.
const MAX_LATEX: usize = 512;

/// Token edit distance and token error rate of a valid reading of `truth`.
pub fn check(reading: &Value, truth: &str) -> Result<(u64, f64), String> {
    let fail = || "maths reading".to_string();
    let object = reading.as_object().ok_or_else(fail)?;
    let allowed = [
        "latex",
        "errors",
        "ter",
        "exact",
        "model",
        "outputType",
        "decoding",
    ];
    if object.len() != allowed.len() || !object.keys().all(|k| allowed.contains(&k.as_str())) {
        return Err(fail());
    }
    let latex = reading["latex"].as_str().ok_or_else(fail)?;
    let read: Vec<&str> = latex.split_whitespace().collect();
    if latex.chars().count() > MAX_LATEX
        || read.join(" ") != latex
        || !is_nfc(latex)
        || latex.chars().any(|c| c.is_control())
    {
        return Err(format!("{}: LaTeX tokens", fail()));
    }
    let truth: Vec<&str> = truth.split_whitespace().collect();
    if truth.is_empty() {
        return Err(fail());
    }
    let errors = distance(&read, &truth) as u64;
    let ter = errors as f64 / truth.len() as f64;
    let stored_ter = reading["ter"].as_f64().filter(|x| x.is_finite());
    if reading["errors"].as_u64() != Some(errors)
        || stored_ter.is_none_or(|x| (x - ter).abs() > 1e-9)
        || reading["exact"].as_bool() != Some(errors == 0)
    {
        return Err(format!(
            "{}: errors, ter or exact differ from the tokens",
            fail()
        ));
    }
    if !model(&reading["model"]) || reading["outputType"] != "formula" {
        return Err(format!("{}: model or output type", fail()));
    }
    let decoding = reading["decoding"].as_object().ok_or_else(fail)?;
    if !settings(decoding) || !decoding.get("latexPrior").is_some_and(Value::is_boolean) {
        return Err(format!("{}: decoding", fail()));
    }
    Ok((errors, ter))
}

/// A Hub repository `owner/name` and a 40-digit lowercase commit, or "local"
/// for a model served from the page's own directory.
fn model(m: &Value) -> bool {
    let part = |p: Option<&str>| {
        p.is_some_and(|p| {
            !p.is_empty()
                && p.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
        })
    };
    let id = m["id"].as_str().is_some_and(|id| {
        let mut parts = id.split('/');
        part(parts.next()) && part(parts.next()) && parts.next().is_none()
    });
    let revision = m["revision"].as_str().is_some_and(|r| {
        r == "local"
            || (r.len() == 40
                && r.bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
    });
    m.as_object().is_some_and(|o| o.len() == 2) && id && revision
}

/// Decoding settings as the pages record them (`settingsFor` in the site's
/// collection.mjs), the same rule as for word readings.
fn settings(d: &serde_json::Map<String, Value>) -> bool {
    let name = |k: &str| {
        let mut b = k.bytes();
        k.len() <= 32
            && b.next().is_some_and(|c| c.is_ascii_alphabetic())
            && b.all(|c| c.is_ascii_alphanumeric())
    };
    let short = |v: &Value, max: usize| v.as_str().is_some_and(|t| t.encode_utf16().count() <= max);
    let number = |v: &Value| v.as_f64().is_some_and(|x| x.is_finite() && x.abs() <= 1e9);
    d.len() <= 16
        && d.iter().all(|(k, v)| {
            name(k)
                && (v.is_null()
                    || v.is_boolean()
                    || number(v)
                    || short(v, 64)
                    || v.as_array()
                        .is_some_and(|a| a.len() <= 8 && a.iter().all(|x| short(x, 16))))
        })
}

/// Levenshtein distance over tokens.
fn distance(x: &[&str], y: &[&str]) -> usize {
    let mut row: Vec<usize> = (0..=y.len()).collect();
    for (i, a) in x.iter().enumerate() {
        let mut next = vec![i + 1];
        for (j, b) in y.iter().enumerate() {
            next.push(
                (row[j + 1] + 1)
                    .min(next[j] + 1)
                    .min(row[j] + usize::from(a != b)),
            );
        }
        row = next;
    }
    row[y.len()]
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn reading(latex: &str, errors: u64, ter: f64, exact: bool) -> Value {
        json!({
            "latex": latex, "errors": errors, "ter": ter, "exact": exact,
            "model": { "id": "InkCommons/inkcommons-recognition-preview",
                       "revision": "28e3724d979ec36786a3932243dabdf2bb0dfc29" },
            "outputType": "formula",
            "decoding": { "maxCandidates": 5, "latexPrior": true, "priorWeight": 0.25 },
        })
    }

    #[test]
    fn exact_and_wrong_readings_are_recomputed() {
        let truth = "x ^ { 2 } + 1";
        assert_eq!(check(&reading(truth, 0, 0.0, true), truth), Ok((0, 0.0)));
        let wrong = reading("x ^ { 3 } + 1", 1, 1.0 / 7.0, false);
        assert_eq!(check(&wrong, truth), Ok((1, 1.0 / 7.0)));
        // Nothing read: every truth token is an error.
        assert_eq!(check(&reading("", 7, 1.0, false), truth), Ok((7, 1.0)));
    }

    #[test]
    fn inconsistent_or_malformed_readings_are_refused() {
        let truth = "x ^ { 2 } + 1";
        let bad = [
            reading("x ^ { 3 } + 1", 0, 0.0, true),
            reading("x ^ { 3 } + 1", 1, 0.5, false),
            reading("x ^ { 3 } + 1", 1, 1.0 / 7.0, true),
            reading("x  ^ { 2 } + 1", 0, 0.0, true),
            reading(" x ^ { 2 } + 1", 0, 0.0, true),
        ];
        for r in &bad {
            assert!(check(r, truth).is_err(), "{r}");
        }
        let edits: [fn(&mut Value); 7] = [
            |r| r["outputType"] = json!("text"),
            |r| r["model"]["revision"] = json!("main"),
            |r| r["model"]["id"] = json!("no-owner"),
            |r| r["decoding"].as_object_mut().unwrap().clear(),
            |r| r["decoding"]["latexPrior"] = json!("on"),
            |r| r["extra"] = json!(1),
            |r| {
                r.as_object_mut().unwrap().remove("exact");
            },
        ];
        for edit in edits {
            let mut r = reading(truth, 0, 0.0, true);
            edit(&mut r);
            assert!(check(&r, truth).is_err(), "{r}");
        }
    }
}
