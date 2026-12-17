//! Standalone recognition result v2. The online recogniser and InkML use v1.
//! With serde, reading promotes a valid v1 result and writing always emits v2.

use crate::result::{validate_candidates, validate_chars, validate_ink};
use crate::{Ink, InkRange, Model, SpanKind};
use std::ops::Range;

pub const RESULT_VERSION: u32 = 2;
pub type Candidate = crate::result::AlignedCandidate<Span>;

/// Identity and stored dimensions of one original page raster.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
pub struct ImageSource {
    pub id: String,
    pub revision: String,
    pub width: u32,
    pub height: u32,
    /// Clockwise degrees from stored pixels to upright display.
    pub orientation: u16,
}

/// A strictly convex polygon of [x, y] pixel edges, closed implicitly.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
pub struct Region {
    pub polygon: Vec<[u32; 2]>,
}

impl Region {
    fn validate(&self, image: &ImageSource) -> Result<(), &'static str> {
        let points = &self.polygon;
        let n = points.len();
        if !(3..=32).contains(&n)
            || points
                .iter()
                .any(|&[x, y]| x > image.width || y > image.height)
        {
            return Err("invalid vertex count or region outside image");
        }
        // Every other vertex must lie strictly on the same side of each
        // directed edge. Checking only consecutive turns would accept stars.
        let mut winding = 0;
        for i in 0..n {
            let next = (i + 1) % n;
            let [x, y] = points[i].map(i128::from);
            let [u, v] = points[next].map(i128::from);
            for (j, point) in points.iter().enumerate() {
                if j == i || j == next {
                    continue;
                }
                let [a, b] = point.map(i128::from);
                let side = ((u - x) * (b - y) - (v - y) * (a - x)).signum();
                if side == 0 || (winding != 0 && winding != side) {
                    return Err("expected a strictly convex polygon in boundary order");
                }
                winding = side;
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
pub struct Span {
    pub kind: SpanKind,
    /// Zero-based, half-open Unicode scalar range.
    pub chars: Range<u32>,
    pub ink: Vec<InkRange>,
    pub regions: Vec<Region>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Recognition {
    pub version: u32,
    pub partial: bool,
    pub language: String,
    pub model: Model,
    pub image: Option<ImageSource>,
    pub candidates: Vec<Candidate>,
}

impl Recognition {
    /// Check all self-contained constraints, including image bounds.
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.version != RESULT_VERSION {
            return Err("unsupported recognition result version");
        }
        validate_candidates(&self.language, &self.model, &self.candidates)?;
        if let Some(image) = &self.image {
            if image.id.trim().is_empty()
                || image.revision.trim().is_empty()
                || image.width == 0
                || image.height == 0
                || !matches!(image.orientation, 0 | 90 | 180 | 270)
            {
                return Err("invalid image source");
            }
        }
        for candidate in &self.candidates {
            let len = candidate.text.chars().count();
            for span in &candidate.spans {
                validate_chars(span.kind, &span.chars, len)?;
                if span.ink.is_empty() && span.regions.is_empty() {
                    return Err("span has no source links");
                }
                if !span.ink.is_empty() {
                    validate_ink(&span.ink, None)?;
                }
                for region in &span.regions {
                    region.validate(self.image.as_ref().ok_or("missing image source")?)?;
                }
            }
        }
        Ok(())
    }

    /// Check against the host's actual sources before using any links.
    pub fn validate_for(
        &self,
        ink: Option<&Ink>,
        image: Option<&ImageSource>,
    ) -> Result<(), &'static str> {
        self.validate()?;
        if self.image.as_ref() != image {
            return Err("missing or stale image source");
        }
        for span in self.candidates.iter().flat_map(|c| &c.spans) {
            if !span.ink.is_empty() {
                validate_ink(&span.ink, Some(ink.ok_or("missing source ink")?))?;
            }
        }
        Ok(())
    }
}

impl TryFrom<crate::Recognition> for Recognition {
    type Error = &'static str;

    fn try_from(v1: crate::Recognition) -> Result<Self, Self::Error> {
        v1.validate()?;
        Ok(Self {
            version: RESULT_VERSION,
            partial: v1.partial,
            language: v1.language,
            model: v1.model,
            image: None,
            candidates: v1
                .candidates
                .into_iter()
                .map(|c| Candidate {
                    text: c.text,
                    score: c.score,
                    spans: c
                        .spans
                        .into_iter()
                        .map(|s| Span {
                            kind: s.kind,
                            chars: s.chars,
                            ink: s.ink,
                            regions: Vec::new(),
                        })
                        .collect(),
                })
                .collect(),
        })
    }
}

#[cfg(feature = "serde")]
mod wire {
    use super::*;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    #[derive(Serialize, Deserialize)]
    #[serde(remote = "Recognition", deny_unknown_fields)]
    struct Snapshot {
        version: u32,
        partial: bool,
        language: String,
        model: Model,
        // Require the key even when the value is null.
        #[serde(deserialize_with = "Deserialize::deserialize")]
        image: Option<ImageSource>,
        candidates: Vec<Candidate>,
    }

    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Input {
        V2(#[serde(deserialize_with = "Snapshot::deserialize")] Recognition),
        V1(crate::Recognition),
    }

    impl<'de> Deserialize<'de> for Recognition {
        fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
            match Input::deserialize(deserializer)? {
                Input::V1(v1) => Self::try_from(v1).map_err(serde::de::Error::custom),
                Input::V2(result) => {
                    result.validate().map_err(serde::de::Error::custom)?;
                    Ok(result)
                }
            }
        }
    }

    impl Serialize for Recognition {
        fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            self.validate().map_err(serde::ser::Error::custom)?;
            Snapshot::serialize(self, serializer)
        }
    }
}
