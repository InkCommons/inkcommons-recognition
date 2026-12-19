/// One sample of the pen while it touches the surface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    /// Horizontal position. Units are those of the source ink.
    pub x: f32,
    /// Vertical position, increasing downwards as on screens and in InkML from most devices.
    pub y: f32,
    /// Time in milliseconds since the first point of the ink, if known.
    pub t: Option<f32>,
    /// Normalised pressure from 0 to 1, if known.
    pub pressure: Option<f32>,
}

impl Point {
    pub fn new(x: f32, y: f32) -> Self {
        Self {
            x,
            y,
            t: None,
            pressure: None,
        }
    }
}

/// Points recorded between pen down and pen up, in writing order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stroke {
    pub points: Vec<Point>,
}

/// Strokes in writing order. This mirrors the traces of an InkML document.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ink {
    pub strokes: Vec<Stroke>,
}

impl Ink {
    pub fn point_count(&self) -> usize {
        self.strokes.iter().map(|s| s.points.len()).sum()
    }

    /// Lowest and highest pressure while writing, as `(min, max)`, or `None`
    /// when no point has a pressure. Points with pressure 0 are lift points
    /// (a PointerEvent reports 0 when no button is pressed, as at pen up) and
    /// are left out. If every point is 0, the range is `(0, 0)`.
    pub fn pressure_range(&self) -> Option<(f32, f32)> {
        let values = || {
            self.strokes
                .iter()
                .flat_map(|s| &s.points)
                .filter_map(|p| p.pressure)
                .filter(|f| f.is_finite())
        };
        values().next()?;
        let writing = values().filter(|&f| f != 0.0);
        Some(
            writing
                .fold(None, |range: Option<(f32, f32)>, f| {
                    Some(range.map_or((f, f), |(lo, hi)| (lo.min(f), hi.max(f))))
                })
                .unwrap_or((0.0, 0.0)),
        )
    }

    /// Smallest rectangle containing every point, as `(min_x, min_y, max_x, max_y)`.
    pub fn bounds(&self) -> Option<(f32, f32, f32, f32)> {
        let mut points = self.strokes.iter().flat_map(|s| &s.points);
        let first = points.next()?;
        Some(
            points.fold((first.x, first.y, first.x, first.y), |(a, b, c, d), p| {
                (a.min(p.x), b.min(p.y), c.max(p.x), d.max(p.y))
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ink(strokes: &[&[Option<f32>]]) -> Ink {
        Ink {
            strokes: strokes
                .iter()
                .map(|s| Stroke {
                    points: s
                        .iter()
                        .map(|&pressure| Point {
                            pressure,
                            ..Point::new(0.0, 0.0)
                        })
                        .collect(),
                })
                .collect(),
        }
    }

    #[test]
    fn pressure_range_leaves_out_lift_points() {
        let writing = ink(&[
            &[Some(0.25), Some(0.75), Some(0.0)],
            &[Some(0.5), Some(0.0)],
        ]);
        assert_eq!(writing.pressure_range(), Some((0.25, 0.75)));
        // A mouse: constant 0.5 while pressed, 0 at the button release.
        assert_eq!(
            ink(&[&[Some(0.5), Some(0.5), Some(0.0)]]).pressure_range(),
            Some((0.5, 0.5))
        );
        assert_eq!(
            ink(&[&[Some(0.0), Some(0.0)]]).pressure_range(),
            Some((0.0, 0.0))
        );
        assert_eq!(ink(&[&[None, None]]).pressure_range(), None);
    }
}
