//! The optional writer profile of capture manifests (ADR 0042,
//! `docs/data/writer-profile.md`): where and in which language the writer
//! learned to write, and the hand they write with. Every member is optional
//! and closed: a member left out means "prefer not to say". A manifest
//! without `writer` was written before the question existed ("not asked").
//!
//! The three members are independent: each has its own list and its own
//! check, so one can be dropped without touching the others.

use serde::Serialize;
use serde_json::Value;

/// Version of the `writer` object.
pub const VERSION: u64 = 1;

/// Language in which the writer learned to write: ISO 639 codes (BCP 47
/// primary subtags), or `other`. Chosen in ADR 0042: the official languages
/// of the European Union, the other official languages of the United
/// Nations, the other national languages of Europe, the regional languages of
/// France taught at school, and widely written languages elsewhere.
pub const LANGUAGES: [&str; 63] = [
    "am", "ar", "az", "be", "bg", "bn", "br", "bs", "ca", "co", "cs", "da", "de", "el", "en", "es",
    "et", "eu", "fa", "fi", "fil", "fr", "ga", "ha", "he", "hi", "hr", "hu", "hy", "id", "is",
    "it", "ja", "ka", "ko", "lt", "lv", "mk", "ms", "mt", "nl", "no", "oc", "pa", "pl", "pt", "ro",
    "ru", "sk", "sl", "sq", "sr", "sv", "sw", "ta", "th", "tr", "uk", "ur", "vi", "yo", "zh",
    "other",
];

/// Country where the writer learned to write (primary school): the 249
/// officially assigned ISO 3166-1 alpha-2 codes (iso-codes 4.15.0).
pub const COUNTRIES: [&str; 249] = [
    "AD", "AE", "AF", "AG", "AI", "AL", "AM", "AO", "AQ", "AR", "AS", "AT", "AU", "AW", "AX", "AZ",
    "BA", "BB", "BD", "BE", "BF", "BG", "BH", "BI", "BJ", "BL", "BM", "BN", "BO", "BQ", "BR", "BS",
    "BT", "BV", "BW", "BY", "BZ", "CA", "CC", "CD", "CF", "CG", "CH", "CI", "CK", "CL", "CM", "CN",
    "CO", "CR", "CU", "CV", "CW", "CX", "CY", "CZ", "DE", "DJ", "DK", "DM", "DO", "DZ", "EC", "EE",
    "EG", "EH", "ER", "ES", "ET", "FI", "FJ", "FK", "FM", "FO", "FR", "GA", "GB", "GD", "GE", "GF",
    "GG", "GH", "GI", "GL", "GM", "GN", "GP", "GQ", "GR", "GS", "GT", "GU", "GW", "GY", "HK", "HM",
    "HN", "HR", "HT", "HU", "ID", "IE", "IL", "IM", "IN", "IO", "IQ", "IR", "IS", "IT", "JE", "JM",
    "JO", "JP", "KE", "KG", "KH", "KI", "KM", "KN", "KP", "KR", "KW", "KY", "KZ", "LA", "LB", "LC",
    "LI", "LK", "LR", "LS", "LT", "LU", "LV", "LY", "MA", "MC", "MD", "ME", "MF", "MG", "MH", "MK",
    "ML", "MM", "MN", "MO", "MP", "MQ", "MR", "MS", "MT", "MU", "MV", "MW", "MX", "MY", "MZ", "NA",
    "NC", "NE", "NF", "NG", "NI", "NL", "NO", "NP", "NR", "NU", "NZ", "OM", "PA", "PE", "PF", "PG",
    "PH", "PK", "PL", "PM", "PN", "PR", "PS", "PT", "PW", "PY", "QA", "RE", "RO", "RS", "RU", "RW",
    "SA", "SB", "SC", "SD", "SE", "SG", "SH", "SI", "SJ", "SK", "SL", "SM", "SN", "SO", "SR", "SS",
    "ST", "SV", "SX", "SY", "SZ", "TC", "TD", "TF", "TG", "TH", "TJ", "TK", "TL", "TM", "TN", "TO",
    "TR", "TT", "TV", "TW", "TZ", "UA", "UG", "UM", "US", "UY", "UZ", "VA", "VC", "VE", "VG", "VI",
    "VN", "VU", "WF", "WS", "YE", "YT", "ZA", "ZM", "ZW",
];

/// The hand the writer writes with.
pub const HANDS: [&str; 3] = ["left", "right", "both"];

/// Smallest group a report may show; smaller groups are merged into `other`.
pub const MIN_GROUP: usize = 5;

/// A checked writer profile. `None` members were not answered.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Profile {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    #[serde(rename = "learnedIn", skip_serializing_if = "Option::is_none")]
    pub learned_in: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub handedness: Option<String>,
}

impl Profile {
    /// The manifest object, `version` first, unanswered members left out.
    pub fn to_json(&self) -> Value {
        let mut o = serde_json::Map::new();
        o.insert("version".into(), VERSION.into());
        if let Value::Object(members) = serde_json::to_value(self).expect("plain strings") {
            o.extend(members);
        }
        Value::Object(o)
    }

    /// Nothing answered: asked and skipped.
    pub fn is_empty(&self) -> bool {
        self == &Self::default()
    }
}

fn member(
    o: &serde_json::Map<String, Value>,
    key: &str,
    allowed: &[&str],
) -> Result<Option<String>, String> {
    match o.get(key) {
        None => Ok(None),
        Some(v) => v
            .as_str()
            .filter(|s| allowed.contains(s))
            .map(|s| Some(s.to_string()))
            .ok_or_else(|| format!("writer {key}")),
    }
}

/// Check a manifest's `writer` value: an object with `version` 1 and only
/// the optional members `language`, `learnedIn` and `handedness`, each from
/// its closed list.
pub fn check(v: &Value) -> Result<Profile, String> {
    let o = v.as_object().ok_or("writer is not an object")?;
    if o.get("version").and_then(Value::as_u64) != Some(VERSION) {
        return Err("writer version".into());
    }
    if let Some(k) = o.keys().find(|k| {
        !matches!(
            k.as_str(),
            "version" | "language" | "learnedIn" | "handedness"
        )
    }) {
        return Err(format!("writer field {k}"));
    }
    Ok(Profile {
        language: member(o, "language", &LANGUAGES)?,
        learned_in: member(o, "learnedIn", &COUNTRIES)?,
        handedness: member(o, "handedness", &HANDS)?,
    })
}

/// The profile of a manifest: `None` when the key is absent (not asked).
pub fn of_manifest(m: &serde_json::Map<String, Value>) -> Result<Option<Profile>, String> {
    m.get("writer").map(check).transpose()
}

/// Group counts safe to report: groups with fewer than [`MIN_GROUP`] writers
/// are merged into `other` (itself shown only when it reaches the
/// threshold, else as `fewer than 5`). `counts` maps a group to its number of
/// distinct writers.
pub fn merge_small<'a>(counts: impl IntoIterator<Item = (&'a str, usize)>) -> Vec<(String, usize)> {
    let mut out = Vec::new();
    let mut other = 0;
    for (group, n) in counts {
        if n >= MIN_GROUP && group != "other" {
            out.push((group.to_string(), n));
        } else {
            other += n;
        }
    }
    if other > 0 {
        let label = if other >= MIN_GROUP {
            "other"
        } else {
            "fewer than 5"
        };
        out.push((label.to_string(), other));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn lists_are_sorted_and_unique() {
        for list in [&LANGUAGES[..LANGUAGES.len() - 1], &COUNTRIES[..]] {
            assert!(list.windows(2).all(|w| w[0] < w[1]), "{list:?}");
        }
        assert_eq!(LANGUAGES.last(), Some(&"other"));
        assert!(COUNTRIES
            .iter()
            .all(|c| c.len() == 2 && c.bytes().all(|b| b.is_ascii_uppercase())));
    }

    #[test]
    fn members_are_optional_and_closed() {
        let full = json!({"version": 1, "language": "fr", "learnedIn": "FR", "handedness": "left"});
        let p = check(&full).unwrap();
        assert_eq!(p.learned_in.as_deref(), Some("FR"));
        assert_eq!(p.to_json(), full);
        let skipped = check(&json!({"version": 1})).unwrap();
        assert!(skipped.is_empty());
        assert_eq!(skipped.to_json(), json!({"version": 1}));
        // Each member alone.
        assert!(check(&json!({"version": 1, "handedness": "both"})).is_ok());
        assert!(check(&json!({"version": 1, "learnedIn": "SN"})).is_ok());
        assert!(check(&json!({"version": 1, "language": "other"})).is_ok());
        for bad in [
            json!({}),
            json!({"version": 2}),
            json!({"version": 1, "language": "fr-FR"}),
            json!({"version": 1, "language": "FR"}),
            json!({"version": 1, "learnedIn": "fr"}),
            json!({"version": 1, "learnedIn": "XK"}),
            json!({"version": 1, "learnedIn": "other"}),
            json!({"version": 1, "handedness": "ambidextrous"}),
            json!({"version": 1, "handedness": null}),
            json!({"version": 1, "nationality": "FR"}),
            json!({"version": 1, "age": "30-39"}),
            json!("fr"),
        ] {
            assert!(check(&bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn absent_key_means_not_asked() {
        let m = json!({"version": 2}).as_object().cloned().unwrap();
        assert_eq!(of_manifest(&m), Ok(None));
    }

    #[test]
    fn small_groups_are_merged() {
        let merged = merge_small([("fr", 12), ("en", 5), ("de", 3), ("other", 1)]);
        assert_eq!(
            merged,
            vec![
                ("fr".into(), 12),
                ("en".into(), 5),
                ("fewer than 5".into(), 4)
            ]
        );
        let merged = merge_small([("fr", 7), ("de", 3), ("it", 2)]);
        assert_eq!(merged, vec![("fr".into(), 7), ("other".into(), 5)]);
    }
}
