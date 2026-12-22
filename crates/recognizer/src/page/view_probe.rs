//! Campaign 190b. A global raster or stroke extents propose scope before
//! character recognition. Both branches share stroke matching and scoring.
use crate::{
    math::{MathCandidate, MathRecognition, Relation},
    math_parse::{recognize_n_rescored, Rescoring},
    offline::{render_ink, RenderOptions},
    symbol_mlp::StrokeModel,
    Ink, Model,
};

/// Frozen comparison arms. No model or parameter is fitted here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arm {
    Capture,
    Spatial,
    Image,
    Geometry,
}

#[derive(Default, PartialEq, Debug)]
struct Bands {
    roof: bool,
    separator: Option<f32>,
}

fn pixel_bands(ink: &Ink) -> Option<Bands> {
    let raster = render_ink(
        ink,
        RenderOptions {
            spread_px: 32.,
            pen_width_px: 2.6,
        },
    )
    .ok()?;
    // Only the binary image participates in the proposal. Take the longest
    // continuous horizontal run in each row, relative to the inked frame.
    let width = raster.width as usize;
    let (mut left, mut right) = (width, 0);
    let mut runs = Vec::new();
    for row in raster.rgb.chunks_exact(width * 3) {
        let (mut longest, mut run) = (0, 0);
        for (x, rgb) in row.chunks_exact(3).enumerate() {
            if rgb[0] < 137 {
                left = left.min(x);
                right = right.max(x);
                run += 1;
                longest = longest.max(run);
            } else {
                run = 0
            }
        }
        runs.push(longest);
    }
    let top = runs.iter().position(|&n| n > 0)?;
    let bottom = runs.iter().rposition(|&n| n > 0)?;
    if right - left < 8 || bottom - top < 8 {
        return None;
    }
    let mut bands = Bands::default();
    let mut best = 0;
    for (row, &run) in runs.iter().enumerate().take(bottom + 1).skip(top) {
        let y = (row - top) as f32 / (bottom - top) as f32;
        let span = run as f32 / (right - left + 1) as f32;
        if y <= 0.12 && span >= 0.48 {
            bands.roof = true;
        }
        if (0.18..=0.82).contains(&y) && span >= 0.42 && run > best {
            best = run;
            bands.separator = Some(y);
        }
    }
    Some(bands)
}

struct Box2 {
    l: f32,
    t: f32,
    r: f32,
    b: f32,
}
impl Box2 {
    fn w(&self) -> f32 {
        self.r - self.l
    }
    fn y(&self) -> f32 {
        (self.b + self.t) * 0.5
    }
    fn flat(&self) -> bool {
        self.b - self.t <= 0.10 && self.w() >= 0.36
    }
}
fn geometry_bands(boxes: &[Box2]) -> Bands {
    let roof = boxes
        .iter()
        .any(|b| b.t <= 0.12 && b.w() >= 0.48 && b.b >= 0.70);
    let separator = boxes
        .iter()
        .filter(|b| b.flat() && b.w() >= 0.42 && (0.18..=0.82).contains(&b.y()))
        .max_by(|a, b| a.w().total_cmp(&b.w()).then_with(|| b.t.total_cmp(&a.t)))
        .map(Box2::y);
    Bands { roof, separator }
}

struct Plan {
    root: Option<u32>,
    bar: Option<u32>,
    // 0 sign, 1 numerator, 2 separator, 3 denominator.
    roles: Vec<u8>,
    order: Vec<u32>,
}
fn plan(ink: &Ink, arm: Arm) -> Option<Plan> {
    if !(3..=128).contains(&ink.strokes.len()) {
        return None;
    }
    let image = match arm {
        Arm::Image => Some(pixel_bands(ink)?),
        Arm::Geometry => None,
        _ => return None,
    };
    let (x, y, r, b) = ink.bounds()?;
    let (w, h) = (r - x, b - y);
    if w <= 0. || h <= 0. || !w.is_finite() || !h.is_finite() {
        return None;
    }
    let boxes: Vec<_> = ink
        .strokes
        .iter()
        .map(|s| {
            s.points.iter().fold(
                Box2 {
                    l: 1.,
                    r: 0.,
                    t: 1.,
                    b: 0.,
                },
                |a, p| {
                    let (u, v) = ((p.x - x) / w, (p.y - y) / h);
                    Box2 {
                        l: a.l.min(u),
                        r: a.r.max(u),
                        t: a.t.min(v),
                        b: a.b.max(v),
                    }
                },
            )
        })
        .collect();
    let bands = image.unwrap_or_else(|| geometry_bands(&boxes));
    let mut roles = vec![1; boxes.len()];
    let root = if bands.roof {
        let mut ids = boxes
            .iter()
            .enumerate()
            .filter(|(_, s)| s.l < 0.12 && s.r > 0.88 && s.t < 0.12 && s.b > 0.70);
        let (i, _) = ids.next()?;
        if ids.next().is_some() {
            return None;
        }
        roles[i] = 0;
        Some(i as u32)
    } else {
        None
    };
    let mut bar = None;
    if let Some(level) = bands.separator {
        let mut candidates = boxes
            .iter()
            .enumerate()
            .filter(|(_, s)| s.flat() && (s.y() - level).abs() <= 0.08);
        if let Some((i, sep)) = candidates.next() {
            if candidates.next().is_some() {
                return None;
            }
            roles[i] = 2;
            bar = Some(i as u32);
            for (s, role) in boxes.iter().zip(&mut roles) {
                if *role != 1 {
                    continue;
                }
                if s.l < sep.l - 0.05 || s.r > sep.r + 0.05 {
                    return None;
                }
                *role = if s.b < sep.y() + 0.025 && s.y() < sep.y() - 0.04 {
                    1
                } else if s.t > sep.y() - 0.025 && s.y() > sep.y() + 0.04 {
                    3
                } else {
                    return None;
                };
            }
            if !roles.contains(&1) || !roles.contains(&3) {
                return None;
            }
        }
    }
    if bar.is_none() && root.is_none() {
        return None;
    }
    let mut order: Vec<_> = (0..boxes.len() as u32).collect();
    order.sort_by_key(|&i| roles[i as usize]);
    Some(Plan {
        root,
        bar,
        roles,
        order,
    })
}

impl Plan {
    // Match complete subtrees to the actual pen strokes. The structure
    // proposal never supplies a character or rewrites a graph.
    fn accepts(&self, c: &MathCandidate) -> bool {
        if !c.unassigned.is_empty() || c.symbols.is_empty() {
            return false;
        }
        let owns = |i: usize, label: &str, id: u32| {
            c.symbols
                .get(i)
                .is_some_and(|s| s.label == label && s.ink.len() == 1 && s.ink[0].stroke == id)
        };
        let mut head = 0;
        if let Some(id) = self.root {
            let mut links = c.relations.iter().filter(|e| e.parent == 0);
            let Some(edge) = links.next() else {
                return false;
            };
            if !owns(0, r"\sqrt", id) || edge.relation != Relation::Inside || links.next().is_some()
            {
                return false;
            }
            head = edge.child as usize;
        }
        let Some(id) = self.bar else { return true };
        if !owns(head, "-", id) {
            return false;
        }
        let mut children = vec![Vec::new(); c.symbols.len()];
        for e in &c.relations {
            children[e.parent as usize].push((e.child as usize, e.relation))
        }
        let mut stack = vec![(head, 2)];
        while let Some((i, role)) = stack.pop() {
            if c.symbols[i]
                .ink
                .iter()
                .any(|s| self.roles[s.stroke as usize] != role)
            {
                return false;
            }
            for &(j, rel) in &children[i] {
                let next = if i != head {
                    role
                } else {
                    match rel {
                        Relation::Above => 1,
                        Relation::Below => 3,
                        _ => return false,
                    }
                };
                stack.push((j, next));
            }
        }
        true
    }
}

/// One experimental full-region reading, number of decoder passes and
/// proposed indices (root, bar). Only for small, bounded lab inputs.
pub struct Reading {
    pub result: MathRecognition,
    pub passes: usize,
    pub proposed: [Option<u32>; 2],
}

/// All arms share the same frozen trajectory model and prior.
pub fn run(
    arm: Arm,
    model: &StrokeModel,
    ink: &Ink,
    id: &Model,
    n: usize,
    prior: Option<&Rescoring>,
) -> Result<Reading, String> {
    if ink.strokes.is_empty()
        || ink.strokes.len() > 128
        || ink.point_count() > 32768
        || !(1..=16).contains(&n)
        || ink.strokes.iter().any(|s| {
            s.points.is_empty()
                || s.points.iter().any(|p| {
                    !p.x.is_finite() || !p.y.is_finite() || p.x.abs() > 1e5 || p.y.abs() > 1e5
                })
        })
    {
        return Err("invalid or oversized probe input".into());
    }
    let proposal = plan(ink, arm);
    let indices: Vec<_> = (0..ink.strokes.len() as u32).collect();
    let mut passes = 0;
    let mut decode = |order: &[u32], count| {
        passes += 1;
        recognize_n_rescored(model, ink, order, id, count, prior).map_err(|e| e.to_string())
    };
    let mut result = decode(&indices, n)?;
    let mut proposed = [None, None];
    if arm == Arm::Spatial {
        let mut error = None;
        super::spatial::repair(ink, &indices, n, &mut result, |order, k| {
            decode(order, k).map_err(|e| error = Some(e)).ok()
        });
        if let Some(e) = error {
            return Err(e);
        }
    } else if let Some(p) = proposal {
        proposed = [p.root, p.bar];
        let mut trial = if p.order != indices {
            let mut alternate = decode(&p.order, n)?;
            for c in &mut alternate.candidates {
                for link in c
                    .symbols
                    .iter_mut()
                    .flat_map(|s| &mut s.ink)
                    .chain(&mut c.unassigned)
                {
                    link.stroke = p.order[link.stroke as usize];
                }
            }
            alternate
        } else {
            result.clone()
        };
        trial.validate_for(ink).map_err(str::to_string)?;
        if let Some(i) = trial.candidates.iter().position(|c| p.accepts(c)) {
            let floor = trial.candidates[i].score;
            for c in &mut trial.candidates[..i] {
                c.score = floor
            }
            trial.candidates[..=i].rotate_right(1);
            result = trial;
        }
    }
    result.validate_for(ink).map_err(str::to_string)?;
    Ok(Reading {
        result,
        passes,
        proposed,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Point, Stroke};
    fn shape() -> Ink {
        Ink {
            strokes: vec![
                vec![(34., 70.), (41., 98.)],
                vec![(52., 16.), (56., 45.)],
                vec![(22., 54.), (98., 54.)],
                vec![(0., 72.), (9., 110.), (19., 0.), (110., 0.)],
            ]
            .into_iter()
            .map(|points| Stroke {
                points: points.into_iter().map(|(x, y)| Point::new(x, y)).collect(),
            })
            .collect(),
        }
    }
    #[test]
    fn pixels_and_coordinates_nominate_the_same_nested_permutation() {
        let ink = shape();
        for view in [Arm::Image, Arm::Geometry] {
            let p = plan(&ink, view).unwrap();
            assert_eq!(p.order, [3, 1, 2, 0]);
            assert_eq!((p.root, p.bar), (Some(3), Some(2)));
        }
        let mut rotated = ink.clone();
        rotated.strokes.rotate_right(1);
        assert_eq!(pixel_bands(&ink), pixel_bands(&rotated));
        assert_eq!(plan(&rotated, Arm::Image).unwrap().order, [0, 2, 3, 1]);
    }

    #[test]
    fn no_reordering_for_unmatched_cover_or_separator() {
        for view in [Arm::Image, Arm::Geometry] {
            let mut ink = shape();
            ink.strokes.remove(3);
            ink.strokes[0].points[0].x = 145.;
            assert!(plan(&ink, view).is_none());
            assert!(plan(&Ink::default(), view).is_none());
        }
    }
}
