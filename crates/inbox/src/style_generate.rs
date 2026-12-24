//! Test generation in one writer's style (ADR 0043, section 4 and rule 6).
//!
//! The profile drives the pinned Cursive engine through
//! [`inkcommons_graphometry::engine`]: letter templates and joins per pair
//! come from the profile, global parameters are fitted so that the engine's
//! own ink measures like the profile.
//!
//! The result is a preview held in memory: never written, never exported.
//! Signatures, names and the credit name are refused.
use inkcommons_graphometry::engine::ink_of;
pub use inkcommons_graphometry::engine::{fit, Fitted};
use serde_json::{json, Value};

/// Lower case, accents removed, for comparing words.
fn fold(text: &str) -> String {
    use unicode_normalization::UnicodeNormalization;
    text.nfd()
        .filter(|c| !('\u{300}'..='\u{36f}').contains(c))
        .flat_map(char::to_lowercase)
        .collect()
}

fn words(text: &str) -> Vec<String> {
    fold(text)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

/// Name particles that are also ordinary words: never matched on their own.
const PARTICLES: [&str; 18] = [
    "de", "du", "des", "la", "le", "les", "van", "von", "der", "den", "di", "da", "del", "el",
    "al", "bin", "ben", "st",
];

/// Why a text may not be generated in a writer's style, if it may not:
/// signature wording, a capitalised name-like text, or any word of the
/// writer's names (credit name, address local part, configured names).
pub fn refusal(text: &str, names: &[String]) -> Option<String> {
    let text_words = words(text);
    if text_words.is_empty() {
        return Some("empty text".into());
    }
    let joined = format!(" {} ", text_words.join(" "));
    for phrase in [
        "signature",
        "signe",
        "lu et approuve",
        "bon pour accord",
        "signed",
        "yours sincerely",
        "paraphe",
    ] {
        if joined.contains(&format!(" {phrase} ")) {
            return Some("signatures are never generated in a writer's style".into());
        }
    }
    let letters_only = |s: &str| -> Vec<String> {
        fold(s)
            .split(|c: char| !c.is_alphabetic())
            .filter(|w| !w.is_empty())
            .map(str::to_string)
            .collect()
    };
    let text_letters = letters_only(text);
    for name in names {
        // Name tokens of two letters or more, digits and punctuation split off
        // (an address local part such as `j.dupont42`), particles left out.
        let parts = letters_only(name)
            .into_iter()
            .filter(|p| p.chars().count() >= 2 && !PARTICLES.contains(&p.as_str()));
        for part in parts {
            if text_letters.contains(&part) {
                return Some("the writer's name is never generated in their style".into());
            }
        }
    }
    // Two to four capitalised words and nothing else looks like a name.
    let raw: Vec<&str> = text.split_whitespace().collect();
    if (2..=4).contains(&raw.len())
        && raw.iter().all(|w| {
            let mut c = w.chars();
            c.next().is_some_and(char::is_uppercase)
                && c.all(|c| c.is_alphabetic() || c == '-' || c == '.')
        })
    {
        return Some("a text that looks like a name or a signature is refused".into());
    }
    None
}

/// The engine's ink for `text`, as the page's ink JSON. Never stored.
pub fn generate(f: &Fitted, text: &str, seed: u64) -> Result<Value, String> {
    let points = f
        .write(text, seed)
        .map_err(|e| format!("the engine cannot write this text: {e:?}"))?;
    // Engine units are about one x-height: scale so the page's rounding keeps the shapes.
    let (ink, _) = ink_of(&points, 40.0);
    let fitted: serde_json::Map<String, Value> = f
        .fitted
        .iter()
        .map(|(k, v)| ((*k).to_string(), json!((v * 1000.0).round() / 1000.0)))
        .collect();
    // Characters written with the school model: the writer has no usable
    // allograph for them (absent or too few instances).
    let mut fallback: Vec<String> = text
        .chars()
        .filter(|c| !c.is_whitespace() && !f.style.letters.contains_key(c))
        .map(String::from)
        .collect();
    fallback.sort();
    fallback.dedup();
    Ok(json!({ "ink": crate::store::ink_json(&ink), "fitted": fitted, "fallback": fallback }))
}
