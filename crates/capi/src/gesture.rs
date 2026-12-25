//! Gesture comparison through the C interface (ADR 0047): the per-letter
//! report v5 of `crates/gesture` (docs/spec/gesture-report.md) for one line
//! of ink and a hand of the Cursive engine.
//!
//! With `spans`, the supplied character links are trusted after the
//! structural checks of the report, as `inkcommons_gesture::compare` does:
//! no model is needed. Without them, the text is aligned to the ink with the
//! shared `text_align` of the recogniser and the loaded text model, then
//! checked for uncertain links, as `inkcommons_gesture::compare_text` does.
use crate::engine::{Engine, Failure};
use crate::ink::Input;
use inkcommons_gesture::{compare, compare_text, FrenchHand, Settings};
use inkcommons_recognizer::Span;
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GestureRequest {
    #[allow(dead_code)]
    version: u32,
    /// One line of ink, in capture order.
    ink: Input,
    /// The exact text of the line.
    text: String,
    /// Case-sensitive Cursive hand name, such as `ecole`.
    hand: String,
    /// Seed of the reference layout.
    seed: u64,
    /// v1 spans linking the text to the ink, such as InkML truth spans.
    spans: Option<Vec<Span>>,
    /// Writer and mark settings of the model; omitted fields take the
    /// hand's defaults.
    #[serde(default)]
    settings: Settings,
}

/// The report for `r`. `engine` is needed only without `spans`.
pub fn compare_gesture(engine: Option<&Engine>, r: GestureRequest) -> Result<Vec<u8>, Failure> {
    let hand = FrenchHand::from_name(&r.hand)
        .ok_or_else(|| Failure::Request(format!("unknown hand {:?}", r.hand)))?;
    let ink = r.ink.ink().map_err(Failure::Failed)?;
    let report = match &r.spans {
        Some(spans) => compare(&ink, &r.text, spans, hand, r.seed, &r.settings)
            .map_err(|e| Failure::Failed(e.into()))?,
        None => {
            let model = engine.and_then(Engine::text_model).ok_or_else(|| {
                Failure::Request(
                    "text alignment needs an engine with a text model; pass spans otherwise".into(),
                )
            })?;
            compare_text(&ink, &r.text, model, hand, r.seed, &r.settings)
                .map_err(Failure::Failed)?
        }
    };
    serde_json::to_vec(&report).map_err(|e| Failure::Failed(e.to_string()))
}
