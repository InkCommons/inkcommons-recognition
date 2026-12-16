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
