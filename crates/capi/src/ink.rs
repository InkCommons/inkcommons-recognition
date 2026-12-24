//! Ink in a request: flat point channels or an InkML document.
use inkcommons_recognizer::{Ink, Point, Stroke};
use serde::Deserialize;

/// The same flat channels as the WebAssembly wrapper. `offsets` holds one
/// more entry than there are strokes: zero, then each stroke's end.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Flat {
    x: Vec<f32>,
    y: Vec<f32>,
    t: Option<Vec<Option<f32>>>,
    pressure: Option<Vec<Option<f32>>>,
    offsets: Vec<usize>,
}

impl Flat {
    fn ink(self) -> Result<Ink, String> {
        let n = self.x.len();
        if self.y.len() != n {
            return Err("unequal coordinate lengths".into());
        }
        if self.x.iter().chain(&self.y).any(|v| !v.is_finite()) {
            return Err("non-finite coordinate".into());
        }
        for channel in [self.t.as_ref(), self.pressure.as_ref()]
            .into_iter()
            .flatten()
        {
            if channel.len() != n || channel.iter().flatten().any(|v| !v.is_finite()) {
                return Err("invalid time or pressure channel".into());
            }
        }
        if self.offsets.first() != Some(&0)
            || self.offsets.last() != Some(&n)
            || !self.offsets.is_sorted()
        {
            return Err("invalid stroke offsets".into());
        }
        let point = |i: usize| Point {
            x: self.x[i],
            y: self.y[i],
            t: self.t.as_ref().and_then(|v| v[i]),
            pressure: self.pressure.as_ref().and_then(|v| v[i]),
        };
        let strokes = self
            .offsets
            .windows(2)
            .map(|w| Stroke {
                points: (w[0]..w[1]).map(point).collect(),
            })
            .collect();
        Ok(Ink { strokes })
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase", deny_unknown_fields)]
pub(crate) enum Input {
    Flat(Flat),
    /// Read with the generic InkML reader of `crates/inkml`. Truth spans
    /// and earlier results in the document are never used for prediction.
    Inkml(String),
}

impl Input {
    pub(crate) fn ink(self) -> Result<Ink, String> {
        match self {
            Self::Flat(flat) => flat.ink(),
            Self::Inkml(xml) => Ok(inkcommons_inkml::read(&xml).map_err(|e| e.to_string())?.ink),
        }
    }
}
