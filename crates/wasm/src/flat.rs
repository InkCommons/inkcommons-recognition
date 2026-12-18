//! Flat point channels shared by the line and maths modules.
use inkcommons_recognizer::{Ink, Point, Stroke};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Flat {
    pub(crate) x: Vec<f32>,
    y: Vec<f32>,
    t: Option<Vec<Option<f32>>>,
    pressure: Option<Vec<Option<f32>>>,
    pub(crate) offsets: Vec<usize>,
}

impl Flat {
    pub(crate) fn validate(&self) -> Result<(), &'static str> {
        let n = self.x.len();
        if self.y.len() != n {
            return Err("unequal coordinate lengths");
        }
        for channel in [self.t.as_ref(), self.pressure.as_ref()]
            .into_iter()
            .flatten()
        {
            if channel.len() != n || channel.iter().flatten().any(|v| !v.is_finite()) {
                return Err("invalid time or pressure channel");
            }
        }
        if self.offsets.first() != Some(&0)
            || self.offsets.last() != Some(&n)
            || !self.offsets.is_sorted()
        {
            return Err("invalid stroke offsets");
        }
        Ok(())
    }

    pub(crate) fn stroke(&self, range: std::ops::Range<usize>) -> Stroke {
        Stroke {
            points: range
                .map(|i| Point {
                    x: self.x[i],
                    y: self.y[i],
                    t: self.t.as_ref().and_then(|v| v[i]),
                    pressure: self.pressure.as_ref().and_then(|v| v[i]),
                })
                .collect(),
        }
    }

    pub(crate) fn ink(self) -> Result<Ink, &'static str> {
        self.validate()?;
        let strokes = self
            .offsets
            .windows(2)
            .map(|w| self.stroke(w[0]..w[1]))
            .collect();
        Ok(Ink { strokes })
    }
}
