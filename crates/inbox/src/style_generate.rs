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
use inkcommons_graphometry::coherence::{
    measure as measure_coherence, Coherence, OVERLAP_TOLERANCE,
};
use inkcommons_graphometry::engine::{central, ink_of};
pub use inkcommons_graphometry::engine::{fit, Fitted};
use inkcommons_graphometry::fidelity::compare;
use inkcommons_graphometry::layout::{write_page, LayoutStyle};
use inkcommons_graphometry::page::{measure_page, split_lines, PageLine};
use inkcommons_graphometry::style::AlignedLine;
use inkcommons_graphometry::style::{measure_line, LineStyle};
use inkcommons_recognizer::CtcRecognizer;
use inkcommons_recognizer::Ink;
use serde_json::{json, Value};
use std::collections::BTreeMap;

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
pub use inkcommons_graphometry::layout::DEFAULT_LINE_SPACING;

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
/// with its own seed (`seed` + line index) and laid out as a page with the
/// profile's layout (graphometry `layout::write_page`: line spacing, margin
/// drift, size drift, baseline bow, word offsets), each value not measured
/// being the neutral default ([`DEFAULT_LINE_SPACING`], flat lines).
pub fn generate(f: &Fitted, text: &str, seed: u64) -> Result<Value, String> {
    generate_with(f, text, seed, LINE_WIDTH, None, None)
}

/// The line model that reads previews back (greedy decoding), as the
/// synthetic corpus checks do.
pub const READ_BACK_MODEL: &str = "m2.9-preview";

/// The read-back model from the model cache, loaded once. None without a
/// cache or when the bundle is missing: the preview then has no read-back.
pub fn reader(cache: Option<&std::path::Path>) -> Option<std::sync::Arc<CtcRecognizer>> {
    model(cache, READ_BACK_MODEL)
}

/// A pinned line model from the model cache, loaded once per cache and tag.
/// A failed load is remembered too, so a missing bundle costs one attempt.
pub fn model(cache: Option<&std::path::Path>, tag: &str) -> Option<std::sync::Arc<CtcRecognizer>> {
    use std::collections::BTreeMap;
    use std::path::PathBuf;
    use std::sync::{Arc, Mutex, OnceLock};
    type Loaded = BTreeMap<(PathBuf, String), Option<Arc<CtcRecognizer>>>;
    static MODELS: OnceLock<Mutex<Loaded>> = OnceLock::new();
    let cache = cache?;
    let mut loaded = MODELS.get_or_init(Default::default).lock().ok()?;
    loaded
        .entry((cache.to_path_buf(), tag.to_string()))
        .or_insert_with(|| {
            crate::graphometry::alignment_model(Some(cache), tag)
                .ok()
                .map(Arc::new)
        })
        .clone()
}

/// Lines read back by the line model in a preview, from the first.
pub const READ_BACK_LINES: usize = 8;

/// [`generate`] wrapped to `width` characters per line (the page's box),
/// with the line spacing of `profile` in x-heights, if measured, and
/// coherence measures of the generated ink against the profile. `reader`,
/// when given, reads the first [READ_BACK_LINES] lines back.
pub fn generate_with(
    f: &Fitted,
    text: &str,
    seed: u64,
    width: usize,
    profile: Option<&Value>,
    reader: Option<&CtcRecognizer>,
) -> Result<Value, String> {
    render(f, text, seed, width, profile, reader).map(|r| r.0)
}

/// One generated line before stacking: text, ink and letter index per point.
type Line = (String, Ink, Vec<Vec<u32>>);

/// A preview, its lines as written and the page they make (ink, a
/// character index per point, text), with the layout used.
type Rendered = (Value, Vec<Line>, PageLine, LayoutStyle);

/// [`generate_with`], with every generated line kept as written.
fn render(
    f: &Fitted,
    text: &str,
    seed: u64,
    width: usize,
    profile: Option<&Value>,
    reader: Option<&CtcRecognizer>,
) -> Result<Rendered, String> {
    let measure = |key: &str| profile.and_then(|p| central(&p["measures"][key]));
    let style = profile.map_or_else(LayoutStyle::default, LayoutStyle::from_profile);
    // Engine units are about one x-height: scale so the page's rounding keeps the shapes.
    const SCALE: f64 = 40.0;
    let mut parts = Vec::new();
    let mut page = Vec::new();
    for (i, line) in lines(text, width).into_iter().enumerate() {
        if line.is_empty() {
            // A paragraph break: an empty line on the page.
            page.push((Ink::default(), Vec::new(), String::new()));
            continue;
        }
        let points = f
            .write(&line, seed.wrapping_add(i as u64))
            .map_err(|e| format!("the engine cannot write this text: {e:?}"))?;
        let (ink, letters) = ink_of(&points, SCALE);
        page.push((ink.clone(), letters.clone(), line.clone()));
        parts.push((i, line, ink, letters));
    }
    let coherence = coherence(&parts, measure, profile, reader);
    let written: Vec<Line> = parts
        .iter()
        .map(|(_, line, ink, letters)| (line.clone(), ink.clone(), letters.clone()))
        .collect();
    let (ink, page_letters, page_text) = write_page(&page, &style, seed);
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
    let preview = json!({
        "ink": crate::store::ink_json(&ink), "fitted": fitted, "fallback": fallback,
        "coherence": coherence, "layout": layout_json(&style),
    });
    Ok((preview, written, (ink, page_letters, page_text), style))
}

/// The page layout used, in x-heights, each value with whether it is a
/// default (not measured in the profile) for the page to label.
fn layout_json(style: &LayoutStyle) -> Value {
    let round = |v: f64| (v * 1000.0).round() / 1000.0;
    let mut out = serde_json::Map::new();
    for (key, value) in [
        ("line_spacing", Some(style.line_spacing)),
        ("margin_drift", Some(style.margin_drift)),
        ("margin_sd", Some(style.margin_sd)),
        ("baseline_bow", Some(style.baseline_bow)),
        ("word_offset_sd", Some(style.word_offset_sd)),
        ("size_along_line", Some(style.size_along_line)),
        ("size_down_page", Some(style.size_down_page)),
        ("line_length", style.line_length),
    ] {
        out.insert(
            key.into(),
            json!({ "value": value.map(round), "default": style.is_default(key) }),
        );
    }
    Value::Object(out)
}

/// The text of a real sample generated in the writer's style, compared with
/// the sample: the preview of [`generate_with`] (one line per line of the
/// sample) with a `comparison` from graphometry `fidelity::compare`: the
/// mean DTW distance per letter in x-heights and the line measures of both.
/// The comparison needs the sample's letter alignment (`real_letters`) and a
/// single line; otherwise it gives the reason it is unavailable.
pub fn same_text(
    f: &Fitted,
    real: &Ink,
    real_letters: Option<&[Vec<u32>]>,
    text: &str,
    seed: u64,
    profile: Option<&Value>,
    reader: Option<&CtcRecognizer>,
) -> Result<Value, String> {
    // As wide as the sample's longest line, so that it is not wrapped again.
    let width = text
        .lines()
        .map(|l| l.chars().count())
        .max()
        .unwrap_or(0)
        .clamp(MIN_LINE_WIDTH, ENGINE_MAX);
    let (mut preview, written, page, style) = render(f, text, seed, width, profile, reader)?;
    let comparison = match (real_letters, written.as_slice()) {
        (None, _) => json!({ "unavailable": "the sample has no accepted letter alignment" }),
        (Some(_), [_, _, ..]) | (Some(_), []) => {
            json!({ "unavailable": "the sample has more than one line" })
        }
        (Some(letters), [(line, ink, generated)]) => {
            // Letters are compared by index: the same characters on both sides.
            let real_line = AlignedLine {
                ink: real,
                letters,
                text,
            };
            let generated_line = AlignedLine {
                ink,
                letters: generated,
                text: line,
            };
            match (text == line.as_str()).then(|| compare(&real_line, &generated_line)) {
                None => json!({ "unavailable": "the sample does not fit on one engine line" }),
                Some(Err(e)) => json!({ "unavailable": format!("{e:?}") }),
                Some(Ok(c)) => json!({
                    "letters": c.letters,
                    "dtw": round3(c.dtw),
                    "measures": c.measures.iter().map(|d| json!({
                        "name": d.name, "real": round3(d.real), "generated": round3(d.generated),
                    })).collect::<Vec<_>>(),
                }),
            }
        }
    };
    preview["comparison"] = comparison;
    let real_page = real_letters.map(|l| (real, l, text));
    preview["comparison"]["multiscale"] =
        multiscale(real_page, (&page.0, &page.1, &page.2), &style, profile);
    Ok(preview)
}

/// Line and page measures of a sample, as the comparison shows them.
#[derive(Default)]
struct Scales {
    line: Vec<LineStyle>,
    spacing: Option<f64>,
    left_margin: Option<f64>,
    margin_drift: Option<f64>,
    size_drift: Option<f64>,
}

fn scales(ink: &Ink, letters: &[Vec<u32>], text: &str) -> Scales {
    let lines = split_lines(ink, letters, text);
    let line: Vec<LineStyle> = lines
        .iter()
        .filter_map(|(ink, letters, text)| measure_line(&AlignedLine { ink, letters, text }).ok())
        .collect();
    let mut out = Scales {
        line,
        ..Scales::default()
    };
    if lines.len() >= 2 {
        if let Ok(p) = measure_page(&lines) {
            out.spacing = median(p.line_spacing.clone());
            out.left_margin = median(p.left_margin.clone());
            out.margin_drift = p.margin_drift;
            out.size_drift = p.size_drift;
        }
    }
    out
}

/// Median of a line measure over the lines of a sample.
fn line(s: &Scales, f: fn(&LineStyle) -> Option<f64>) -> Option<f64> {
    median(s.line.iter().filter_map(f).collect())
}

/// The multi-scale comparison: line measures (median over the lines) and
/// page measures (from two lines; margin drift and size drift from three)
/// of the sample and of its generated page, with the value the generator
/// was given and whether it is a default (not measured in the profile).
fn multiscale(
    real: Option<(&Ink, &[Vec<u32>], &str)>,
    generated: (&Ink, &[Vec<u32>], &str),
    style: &LayoutStyle,
    profile: Option<&Value>,
) -> Value {
    let real = real.map(|(i, l, t)| scales(i, l, t));
    let generated = scales(generated.0, generated.1, generated.2);
    let measured = |key: &str| profile.and_then(|p| central(&p["measures"][key]));
    // (name, line measure or page measure, target, layout key for the default label)
    type Pick = fn(&Scales) -> Option<f64>;
    let rows: [(&str, Pick, Option<f64>, Option<&str>); 10] = [
        (
            "baseline_angle_deg",
            |s| line(s, |l| l.baseline_angle),
            measured("line.baseline_angle"),
            None,
        ),
        (
            "baseline_sd",
            |s| line(s, |l| l.baseline_sd),
            measured("line.baseline_sd"),
            None,
        ),
        (
            "baseline_bow",
            |s| line(s, |l| l.baseline_bow),
            Some(style.baseline_bow),
            Some("baseline_bow"),
        ),
        (
            "word_gap",
            |s| line(s, |l| l.word_gap),
            measured("word.gap"),
            None,
        ),
        (
            "word_offset_sd",
            |s| line(s, |l| l.word_offset_sd),
            Some(style.word_offset_sd),
            Some("word_offset_sd"),
        ),
        (
            "size_along_line",
            |s| line(s, |l| l.size_slope),
            Some(style.size_along_line),
            Some("size_along_line"),
        ),
        (
            "line_spacing",
            |s| s.spacing,
            Some(style.line_spacing),
            Some("line_spacing"),
        ),
        ("left_margin", |s| s.left_margin, None, None),
        (
            "margin_drift",
            |s| s.margin_drift,
            Some(style.margin_drift),
            Some("margin_drift"),
        ),
        (
            "size_down_page",
            |s| s.size_drift,
            Some(style.size_down_page),
            Some("size_down_page"),
        ),
    ];
    rows.iter()
        .map(|(name, pick, target, key)| {
            json!({
                "name": name,
                "real": round3(real.as_ref().and_then(pick)),
                "generated": round3(pick(&generated)),
                "profile": round3(*target),
                // The engine's own value when the profile has no measure;
                // the left margin has no setting.
                "default": match key {
                    Some(k) => style.is_default(k),
                    None => target.is_none() && *name != "left_margin",
                },
            })
        })
        .collect()
}

/// Median of finite values.
fn median(mut v: Vec<f64>) -> Option<f64> {
    v.retain(|x| x.is_finite());
    v.sort_by(f64::total_cmp);
    (!v.is_empty()).then(|| v[v.len() / 2])
}

fn round3(v: Option<f64>) -> Value {
    v.map_or(Value::Null, |v| json!((v * 1000.0).round() / 1000.0))
}

/// Character edit distance.
fn edits(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut diag = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let next = (row[j + 1] + 1)
                .min(row[j] + 1)
                .min(diag + usize::from(ca != cb));
            diag = row[j + 1];
            row[j + 1] = next;
        }
    }
    row[b.len()]
}

/// Bigrams compared for their connection rate in a preview: the most
/// frequent in the generated text that the profile has its own entry for.
pub const CONNECTION_PAIRS: usize = 6;

/// Coherence of the generated lines (graphometry `coherence`), against the
/// profile's ascender and descender ratios, stroke tremor and connection
/// rates (overall and for the most frequent bigrams), and the read-back of
/// the first lines by the line model.
fn coherence(
    parts: &[(usize, String, Ink, Vec<Vec<u32>>)],
    measure: impl Fn(&str) -> Option<f64>,
    profile: Option<&Value>,
    reader: Option<&CtcRecognizer>,
) -> Value {
    let measured: Vec<Coherence> = parts
        .iter()
        .filter_map(|(_, text, ink, letters)| {
            measure_coherence(&AlignedLine { ink, letters, text }).ok()
        })
        .collect();
    let read_back = reader.map(|model| {
        let options = inkcommons_recognizer::Options::default();
        let (mut errors, mut chars, mut lines) = (0, 0, 0);
        for (_, text, ink, _) in parts.iter().take(READ_BACK_LINES) {
            let read = model
                .recognize_greedy(ink, &options)
                .ok()
                .and_then(|r| r.candidates.first().map(|c| c.text.clone()))
                .unwrap_or_default();
            errors += edits(text, &read);
            chars += text.chars().count();
            lines += 1;
        }
        json!({ "model": READ_BACK_MODEL, "lines": lines,
                "cer": round3((chars > 0).then_some(errors as f64 / chars as f64)) })
    });
    json!({
        "overlap": {
            "pairs": measured.iter().map(|c| c.pairs).sum::<usize>(),
            "piled": measured.iter().map(|c| c.overlapping).sum::<usize>(),
            "worst": round3(Some(measured.iter().map(|c| c.worst_overlap).fold(0.0, f64::max))),
            "tolerance": OVERLAP_TOLERANCE,
        },
        "x_height_cv": round3(median(measured.iter().filter_map(|c| c.x_height_cv).collect())),
        "ascender_ratio": {
            "generated": round3(median(measured.iter().filter_map(|c| c.ascender_ratio).collect())),
            "profile": round3(measure("letter.ascender_ratio")),
        },
        "descender_ratio": {
            "generated": round3(median(measured.iter().filter_map(|c| c.descender_ratio).collect())),
            "profile": round3(measure("letter.descender_ratio")),
        },
        "arches": {
            "letters": measured.iter().map(|c| c.arch_letters).sum::<usize>(),
            "mismatched": measured.iter().map(|c| c.arch_mismatches.len()).sum::<usize>(),
        },
        "tremor": {
            "generated": round3(median(measured.iter().filter_map(|c| c.tremor).collect())),
            "profile": round3(measure("stroke.tremor")),
        },
        "connection": connection(&measured, parts, &measure, profile),
        "read_back": read_back,
    })
}

/// Generated connection rate against the profile's: per line as
/// `stroke.connection_rate`, and per bigram as the profile's joins.
fn connection(
    measured: &[Coherence],
    parts: &[(usize, String, Ink, Vec<Vec<u32>>)],
    measure: &impl Fn(&str) -> Option<f64>,
    profile: Option<&Value>,
) -> Value {
    let rates: Vec<f64> = parts
        .iter()
        .filter_map(|(_, text, ink, letters)| {
            measure_line(&AlignedLine { ink, letters, text })
                .ok()
                .and_then(|s| s.connection_rate)
        })
        .collect();
    let mut tally: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    for (a, b, joined) in measured.iter().flat_map(|c| c.boundaries.iter()) {
        let e = tally.entry(format!("{a}{b}")).or_default();
        e.0 += 1;
        e.1 += usize::from(*joined);
    }
    let joins = profile.map(|p| &p["joins"]);
    let mut pairs: Vec<(String, usize, usize, f64, u64)> = tally
        .into_iter()
        .filter_map(|(pair, (n, joined))| {
            let entry = &joins?[pair.as_str()];
            let p = central(&entry["p_connect"])?;
            Some((pair, n, joined, p, entry["n"].as_u64().unwrap_or(0)))
        })
        .collect();
    pairs.sort_by(|a, b| b.1.cmp(&a.1).then(b.4.cmp(&a.4)).then(a.0.cmp(&b.0)));
    pairs.truncate(CONNECTION_PAIRS);
    json!({
        "generated": round3(median(rates)),
        "profile": round3(measure("stroke.connection_rate")),
        "pairs": pairs.into_iter().map(|(pair, n, joined, p, profile_n)| json!({
            "pair": pair, "n": n,
            "generated": round3(Some(joined as f64 / n as f64)),
            "profile": round3(Some(p)), "profile_n": profile_n,
        })).collect::<Vec<_>>(),
    })
}
