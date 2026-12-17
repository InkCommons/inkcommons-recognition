use crate::Ink;
use std::ops::Range;

/// Version of the recognition result contract in docs/spec/recognition-result.md.
pub const RESULT_VERSION: u32 = 1;

/// Points in `[start, end)` of one original stroke. All indices are zero-based.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
pub struct InkRange {
    pub stroke: u32,
    pub start: u32,
    pub end: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "lowercase")
)]
pub enum SpanKind {
    Word,
    /// Exactly one Unicode scalar value.
    Character,
}

/// Links part of a candidate to one or more ranges of the input ink.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
pub struct Span {
    pub kind: SpanKind,
    /// Zero-based, half-open range of Unicode scalar values in the exact text.
    pub chars: Range<u32>,
    pub ink: Vec<InkRange>,
}

/// One possible reading with v1 ink spans.
pub type Candidate = AlignedCandidate<Span>;

/// Both result versions rank candidates the same way.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
pub struct AlignedCandidate<S> {
    pub text: String,
    /// Confidence from 0 to 1. Comparable within this result only.
    pub score: f64,
    /// Empty when no alignment is available.
    pub spans: Vec<S>,
}

/// Model or backend identity, independent of the contract version.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
pub struct Model {
    pub id: String,
    pub version: String,
}

/// A complete snapshot for one input. An empty candidate list means no reading.
#[derive(Clone, Debug, PartialEq)]
pub struct Recognition {
    /// Must equal [`RESULT_VERSION`].
    pub version: u32,
    /// A later snapshot may replace this one in full.
    pub partial: bool,
    /// BCP 47 decoding language, or `und` if undetermined.
    pub language: String,
    pub model: Model,
    /// Highest confidence first. Array order breaks ties.
    pub candidates: Vec<Candidate>,
}

impl Span {
    /// Check a candidate or ground-truth alignment against its exact text and, if available, ink.
    pub fn validate_all(spans: &[Self], text: &str, ink: Option<&Ink>) -> Result<(), &'static str> {
        let len = text.chars().count();
        for span in spans {
            validate_chars(span.kind, &span.chars, len)?;
            validate_ink(&span.ink, ink)?;
        }
        Ok(())
    }
}

pub(crate) fn validate_chars(
    kind: SpanKind,
    chars: &Range<u32>,
    len: usize,
) -> Result<(), &'static str> {
    if chars.is_empty() || chars.end as usize > len {
        return Err("invalid character range");
    }
    if kind == SpanKind::Character && chars.end - chars.start != 1 {
        return Err("a character span must cover one Unicode scalar value");
    }
    Ok(())
}

pub(crate) fn validate_ink(ranges: &[InkRange], ink: Option<&Ink>) -> Result<(), &'static str> {
    if ranges.is_empty() || ranges.iter().any(|r| r.start >= r.end) {
        return Err("expected one or more non-empty ink ranges");
    }
    if let Some(ink) = ink {
        for range in ranges {
            let stroke = ink
                .strokes
                .get(range.stroke as usize)
                .ok_or("unknown stroke")?;
            if range.end as usize > stroke.points.len() {
                return Err("point range exceeds stroke length");
            }
        }
    }
    Ok(())
}

pub(crate) fn validate_candidates<S>(
    language: &str,
    model: &Model,
    candidates: &[AlignedCandidate<S>],
) -> Result<(), &'static str> {
    if oxilangtag::LanguageTag::parse(language).is_err() {
        return Err("expected a well-formed BCP 47 language tag");
    }
    if model.id.trim().is_empty() || model.version.trim().is_empty() {
        return Err("missing model id or version");
    }
    let mut previous = 1.0;
    for candidate in candidates {
        if !(0.0..=previous).contains(&candidate.score) {
            return Err("scores must be in [0, 1] and in non-increasing order");
        }
        previous = candidate.score;
        if candidate.text.is_empty() {
            return Err("empty candidate text");
        }
    }
    Ok(())
}

impl Recognition {
    pub fn best(&self) -> Option<&Candidate> {
        self.candidates.first()
    }

    /// Check the snapshot before encoding or after decoding, without the source ink.
    pub fn validate(&self) -> Result<(), &'static str> {
        self.check(None)
    }

    fn check(&self, ink: Option<&Ink>) -> Result<(), &'static str> {
        if self.version != RESULT_VERSION {
            return Err("unsupported recognition result version");
        }
        validate_candidates(&self.language, &self.model, &self.candidates)?;
        for candidate in &self.candidates {
            Span::validate_all(&candidate.spans, &candidate.text, ink)?;
        }
        Ok(())
    }

    /// Also check every stroke and point index against the original input.
    pub fn validate_for(&self, ink: &Ink) -> Result<(), &'static str> {
        self.check(Some(ink))
    }
}

#[cfg(feature = "serde")]
mod wire {
    use super::{Candidate, Model, Recognition};
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    // Derive the field mapping once, with validation on both sides of the wire.
    #[derive(Serialize, Deserialize)]
    #[serde(remote = "Recognition", deny_unknown_fields)]
    struct Snapshot {
        version: u32,
        partial: bool,
        language: String,
        model: Model,
        candidates: Vec<Candidate>,
    }

    impl Serialize for Recognition {
        fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            self.validate().map_err(serde::ser::Error::custom)?;
            Snapshot::serialize(self, serializer)
        }
    }

    impl<'de> Deserialize<'de> for Recognition {
        fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
            let result = Snapshot::deserialize(deserializer)?;
            result.validate().map_err(serde::de::Error::custom)?;
            Ok(result)
        }
    }
}
