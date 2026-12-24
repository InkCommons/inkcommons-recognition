//! Test generation in one writer's style (ADR 0043, section 4 and rule 6).
//!
//! The profile drives the pinned Cursive engine through
//! [`inkcommons_graphometry::engine`]: letter templates and joins per pair
//! come from the profile, global parameters are fitted so that the engine's
//! own ink measures like the profile.
//!
//! The result is a preview held in memory: never written, never exported.
//! No text restriction, except the narrow refusal of [`refusal`] for writers
//! measured under notice 1.2.
use inkcommons_graphometry::engine::ink_of;
pub use inkcommons_graphometry::engine::{fit, Fitted};
use inkcommons_recognizer::Ink;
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

/// Why a text may not be generated in the style of a writer measured under
/// notice 1.2, if it may not. That notice promised that their signatures and
/// names are never generated, so this narrow refusal covers only explicit
/// signature wording and any word of the writer's own names (credit name,
/// address local part); a text made only of their name is one of those.
/// Other people's names and ordinary capitalised words are allowed. Other
/// writers, and the maintainer's own ink, have no text restriction.
///
/// The reason says which rule applied and never echoes the name or the text.
pub fn refusal(text: &str, names: &[String]) -> Option<String> {
    let text_words = words(text);
    if text_words.is_empty() {
        return Some("empty text".into());
    }
    let joined = format!(" {} ", text_words.join(" "));
    for phrase in [
        "signature",
        "signe",
        "signee",
        "lu et approuve",
        "bon pour accord",
        "signed",
        "yours sincerely",
        "paraphe",
    ] {
        if joined.contains(&format!(" {phrase} ")) {
            return Some(
                "signature wording is refused for this writer (notice 1.2 promise)".into(),
            );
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
                return Some(
                    "the writer's own name is refused for this writer (notice 1.2 promise)".into(),
                );
            }
        }
    }
    None
}

/// Characters per laid-out line: about one line of a page.
pub const LINE_WIDTH: usize = 60;
/// Narrowest wrap the page may ask for.
pub const MIN_LINE_WIDTH: usize = 10;
/// The engine lays out at most this many characters per call.
pub const ENGINE_MAX: usize = 128;
/// Line pitch in x-heights when the profile has no line spacing: a ruled
/// school page (four x-heights between lines).
pub const DEFAULT_LINE_SPACING: f64 = 4.0;
/// Pen-up time between two laid-out lines, in milliseconds.
const LINE_PAUSE_MS: f64 = 600.0;

/// The text as page lines: explicit newlines kept, each line wrapped at word
/// boundaries to `width` characters, a word longer than the engine's limit
/// cut. Blank lines stay as empty entries (paragraph breaks).
pub fn lines(text: &str, width: usize) -> Vec<String> {
    let width = width.clamp(1, ENGINE_MAX);
    let mut out = Vec::new();
    for paragraph in text.lines() {
        let mut line = String::new();
        let mut count = 0;
        for word in paragraph.split_whitespace() {
            let chars: Vec<char> = word.chars().collect();
            for piece in chars.chunks(ENGINE_MAX) {
                let n = piece.len();
                if count > 0 && count + 1 + n > width {
                    out.push(std::mem::take(&mut line));
                    count = 0;
                }
                if count > 0 {
                    line.push(' ');
                    count += 1;
                }
                line.extend(piece);
                count += n;
            }
        }
        out.push(line);
    }
    // No trailing blank lines.
    while out.last().is_some_and(String::is_empty) {
        out.pop();
    }
    out
}

/// The engine's ink for `text`, as the page's ink JSON. Never stored.
///
/// Any length: the text is split into page lines ([`lines`]), each laid out
/// with its own seed (`seed` + line index) and stacked at the profile's line
/// spacing (else [`DEFAULT_LINE_SPACING`]).
pub fn generate(f: &Fitted, text: &str, seed: u64) -> Result<Value, String> {
    generate_with(f, text, seed, LINE_WIDTH, None)
}

/// [`generate`] wrapped to `width` characters per line (the page's box),
/// with the profile's line spacing in x-heights, if measured.
pub fn generate_with(
    f: &Fitted,
    text: &str,
    seed: u64,
    width: usize,
    line_spacing: Option<f64>,
) -> Result<Value, String> {
    let spacing = line_spacing
        .filter(|s| s.is_finite() && (1.5..=12.0).contains(s))
        .unwrap_or(DEFAULT_LINE_SPACING);
    // Engine units are about one x-height: scale so the page's rounding keeps the shapes.
    const SCALE: f64 = 40.0;
    let mut parts = Vec::new();
    for (i, line) in lines(text, width).iter().enumerate() {
        if line.is_empty() {
            continue;
        }
        let points = f
            .write(line, seed.wrapping_add(i as u64))
            .map_err(|e| format!("the engine cannot write this text: {e:?}"))?;
        parts.push((i, ink_of(&points, SCALE).0));
    }
    // Line pitch from the x-height of the ink itself, measured like the page does.
    let x_height = parts
        .iter()
        .find_map(|(_, part)| crate::store::x_height(part))
        .map_or(SCALE * f.style.global.size * 0.6, f64::from);
    let pitch = spacing * x_height;
    let mut ink = Ink::default();
    let mut clock = 0.0f32;
    for (i, mut part) in parts {
        let start = clock;
        for stroke in &mut part.strokes {
            for p in &mut stroke.points {
                p.y += (i as f64 * pitch) as f32;
                if let Some(t) = p.t.as_mut() {
                    *t += start;
                    clock = clock.max(*t);
                }
            }
        }
        clock += LINE_PAUSE_MS as f32;
        ink.strokes.extend(part.strokes);
    }
    if ink.strokes.is_empty() {
        return Err("the engine cannot write this text: Empty".into());
    }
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
