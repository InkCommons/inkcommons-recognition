//! Synthetic ink from the Cursive engine's hands (ADR 0046).
//!
//! Any text length: the text is wrapped into page lines as the style preview
//! of `crates/inbox` does (#340), each line is laid out with `seed + line
//! index`, the lines are stacked downwards, and the whole page is exported
//! once with the engine's own InkML writer, so every letter keeps its truth
//! span and the hand's stroke order.
//!
//! In place of a hand, a style profile (ADR 0043, 0048) drives the engine
//! through `inkcommons_graphometry::engine::fit`, as the style preview does.
use crate::engine::Failure;
use inkcommons_cursive::{export_inkml, layout_french_hand, FrenchHand, FrenchStyle, PenPoint};
use inkcommons_graphometry::engine::{central, fit, Fitted};
use serde::Deserialize;
use serde_json::Value;

/// The `hand` annotation of ink written from a style profile.
pub const PROFILE_HAND: &str = "style-profile";

/// Characters per laid-out line by default: about one line of a page.
pub const LINE_WIDTH: usize = 60;
/// The engine lays out at most this many characters per call.
pub const ENGINE_MAX: usize = 128;
/// Line pitch in x-heights by default: a ruled school page.
pub const LINE_SPACING: f64 = 4.0;
/// Pen-up time between two laid-out lines, in milliseconds.
pub const LINE_PAUSE_MS: f64 = 600.0;
/// Largest accepted text, in Unicode scalar values.
pub const MAX_TEXT: usize = 100_000;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SynthesisRequest {
    #[allow(dead_code)]
    version: u32,
    text: String,
    /// Engine name of the hand, such as `ecole` (`FrenchHand::name`).
    hand: Option<String>,
    /// A style profile v1, in place of `hand`.
    profile: Option<Value>,
    seed: u64,
    /// BCP 47 tag of the `language` annotation (default `fr`).
    language: Option<String>,
    /// Characters per line (default 60, at most 128).
    line_width: Option<usize>,
    /// Line pitch in x-heights (default 4, or the profile's line spacing;
    /// from 1.5 to 12).
    line_spacing: Option<f64>,
}

/// What writes the lines: a hand of the engine, or a fitted profile.
enum Writer {
    Hand(FrenchHand),
    Profile(Box<Fitted>),
}

impl Writer {
    fn write(&self, line: &str, seed: u64) -> Result<Vec<PenPoint>, String> {
        match self {
            Self::Hand(hand) => {
                layout_french_hand(line, seed, &hand.pen(), &FrenchStyle::default(), *hand)
            }
            Self::Profile(fitted) => fitted.write(line, seed),
        }
        .map_err(|e| format!("{e:?}"))
    }

    fn name(&self) -> &'static str {
        match self {
            Self::Hand(hand) => hand.name(),
            Self::Profile(_) => PROFILE_HAND,
        }
    }
}

/// The text as page lines: explicit newlines kept, each line wrapped at word
/// boundaries to `width` characters, a word longer than the engine's limit
/// cut. Blank lines stay as empty entries (paragraph breaks); trailing blank
/// lines are dropped. The same rule as `inkcommons_inbox::style_generate::lines`.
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
    while out.last().is_some_and(String::is_empty) {
        out.pop();
    }
    out
}

/// The x-height of laid-out points as the style preview measures it: the
/// height of the pen-down stroke at the median of the ink length, strokes
/// sorted by height.
fn x_height(points: &[PenPoint]) -> Option<f64> {
    let mut strokes: Vec<(f64, f64)> = points
        .chunk_by(|_, next| next.pen_down != 0)
        .filter_map(|s| {
            let (y0, y1) = s
                .iter()
                .fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p.y), b.max(p.y)));
            let length: f64 = s
                .windows(2)
                .map(|w| (w[1].x - w[0].x).hypot(w[1].y - w[0].y))
                .sum();
            (s.len() > 1 && y1 > y0).then_some((y1 - y0, length.max(1e-6)))
        })
        .collect();
    strokes.sort_by(|a, b| a.0.total_cmp(&b.0));
    let half = strokes.iter().map(|s| s.1).sum::<f64>() / 2.0;
    let mut acc = 0.0;
    strokes
        .iter()
        .find(|s| {
            acc += s.1;
            acc >= half
        })
        .map(|s| s.0)
}

/// `{version, inkml, lines}`: one InkCommons profile v1 document for the
/// whole text, whose truth is the wrapped text with lines joined by `\n`,
/// and the page lines.
pub fn synthesize(r: SynthesisRequest) -> Result<Vec<u8>, Failure> {
    let request = |m: String| Failure::Request(m);
    let (writer, profile_spacing) = match (&r.hand, &r.profile) {
        (Some(name), None) => (
            Writer::Hand(
                FrenchHand::from_name(name)
                    .ok_or_else(|| request(format!("unknown hand {name:?}")))?,
            ),
            None,
        ),
        (None, Some(p)) => {
            if p["format"] != "inkcommons-style-profile" || p["version"] != 1 {
                return Err(request("profile is not a version 1 style profile".into()));
            }
            let spacing = central(&p["layout"]["line"]["spacing"])
                .filter(|s| s.is_finite() && (1.5..=12.0).contains(s));
            (Writer::Profile(Box::new(fit(p))), spacing)
        }
        _ => return Err(request("expected exactly one of hand and profile".into())),
    };
    if r.text.chars().count() > MAX_TEXT {
        return Err(request(format!("text longer than {MAX_TEXT} characters")));
    }
    let width = r.line_width.unwrap_or(LINE_WIDTH);
    if !(1..=ENGINE_MAX).contains(&width) {
        return Err(request(format!(
            "lineWidth must be between 1 and {ENGINE_MAX}"
        )));
    }
    let spacing = r.line_spacing.or(profile_spacing).unwrap_or(LINE_SPACING);
    if !(spacing.is_finite() && (1.5..=12.0).contains(&spacing)) {
        return Err(request("lineSpacing must be between 1.5 and 12".into()));
    }
    let language = r.language.as_deref().unwrap_or("fr");
    let lines = lines(&r.text, width);
    let mut parts = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        if line.is_empty() {
            continue;
        }
        let seed = r.seed.wrapping_add(i as u64);
        let points = writer
            .write(line, seed)
            .map_err(|e| Failure::Failed(format!("the engine cannot write line {}: {e}", i + 1)))?;
        parts.push((i, points));
    }
    if parts.is_empty() {
        return Err(Failure::Failed(
            "the engine cannot write this text: Empty".into(),
        ));
    }
    let pitch = spacing * parts.iter().find_map(|(_, p)| x_height(p)).unwrap_or(0.6);
    // Letter indices of each line within the joined truth.
    let mut offsets = Vec::with_capacity(lines.len());
    let mut offset = 0u32;
    for line in &lines {
        offsets.push(offset);
        offset += line.chars().count() as u32 + 1;
    }
    let mut points = Vec::new();
    let mut clock = 0.0f64;
    for (i, mut part) in parts {
        let start = clock;
        // A new line always starts a new stroke.
        if let Some(first) = part.first_mut() {
            first.pen_down = 0;
        }
        for mut p in part {
            p.y += i as f64 * pitch;
            p.time_ms += start;
            p.letter += offsets[i];
            clock = clock.max(p.time_ms);
            points.push(p);
        }
        clock += LINE_PAUSE_MS;
    }
    let truth = lines.join("\n");
    let inkml = export_inkml(&truth, &points, writer.name(), r.seed, language)
        .map_err(|e| Failure::Failed(format!("cannot export the ink: {e:?}")))?;
    serde_json::to_vec(&serde_json::json!({
        "version": crate::REQUEST_VERSION,
        "inkml": inkml,
        "lines": lines,
    }))
    .map_err(|e| Failure::Failed(e.to_string()))
}
