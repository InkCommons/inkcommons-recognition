//! Sparse neighbourhoods. All calculations use f64 so differences and
//! squared lengths are finite even for points at opposite f32 extremes.
use crate::{Error, Ink, Stroke};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Default)]
pub(super) struct Node {
    pub left: f64,
    pub right: f64,
    pub top: f64,
    pub bottom: f64,
    pub length: f64,
    pub chord: f64,
    pub baseline: f64,
}

impl Node {
    pub(super) fn new(stroke: &Stroke) -> Result<Self, Error> {
        let Some(p) = stroke.points.first() else {
            return Ok(Self::default());
        };
        let (x, y) = (p.x as f64, p.y as f64);
        let mut node = Self {
            left: x,
            right: x,
            top: y,
            bottom: y,
            ..Self::default()
        };
        let (mut u, mut v) = (x, y);
        for point in &stroke.points {
            if !point.x.is_finite() || !point.y.is_finite() {
                return Err(Error::Backend("non-finite page coordinates".into()));
            }
            let (a, b) = (point.x as f64, point.y as f64);
            node.left = node.left.min(a);
            node.right = node.right.max(a);
            node.top = node.top.min(b);
            node.bottom = node.bottom.max(b);
            node.length += ((a - u) * (a - u) + (b - v) * (b - v)).sqrt();
            (u, v) = (a, b);
        }
        node.chord = ((x - u) * (x - u) + (y - v) * (y - v)).sqrt();
        // Estimate the lower edge of a dense cursive run without letting a
        // short descender determine the entire baseline.
        node.baseline = node.bottom;
        if stroke.points.len() >= 16 && node.length > 1.5 * node.chord {
            let mut ys: Vec<_> = stroke.points.iter().map(|p| p.y).collect();
            let rank = ys.len() - ys.len() / 6;
            node.baseline = f64::from(*ys.select_nth_unstable_by(rank, f32::total_cmp).1);
        }
        Ok(node)
    }
    pub fn h(self) -> f64 {
        self.bottom - self.top
    }
    pub fn w(self) -> f64 {
        self.right - self.left
    }
    pub fn x(self) -> f64 {
        (self.left + self.right) * 0.5
    }
    pub fn y(self) -> f64 {
        (self.top + self.bottom) * 0.5
    }
    pub fn gap(self, b: Self) -> f64 {
        (self.left.max(b.left) - self.right.min(b.right)).max(0.)
    }
    pub fn flat(self) -> bool {
        self.h() <= 0.1 * self.w() && self.length <= 1.1 * self.w()
    }
    // A lower-band estimate less sensitive to descenders than the box bottom.
    pub fn band(self) -> f64 {
        self.baseline - 0.15 * self.h()
    }
}

pub(super) fn median(mut values: Vec<f64>) -> Option<f64> {
    let n = values.len();
    if n == 0 {
        return None;
    }
    Some(*values.select_nth_unstable_by(n / 2, f64::total_cmp).1)
}

pub(super) struct Graph {
    pub nodes: Vec<Node>,
    pub height: f64,
    pub neighbours: Vec<Vec<usize>>,
    pub overflow: bool,
    /// Body height around each stroke: `height`, unless the moving bodies on
    /// its row are clearly larger (#323).
    pub local: Vec<f64>,
}

const BUCKET: usize = 24;
const NEAREST: usize = 16;

// Index long cursive strokes across their width so a later dot can
// find a word even when it is far from both ends.
fn cells(a: Node, size: f64, overflow: &mut bool) -> Vec<(i64, i64)> {
    let cell = |v: f64| (v / size).floor() as i64;
    let (left, right, y) = (cell(a.left), cell(a.right), cell(a.y()));
    if right.saturating_sub(left) > 12 {
        *overflow = true;
        vec![(left, y), (cell(a.x()), y), (right, y)]
    } else {
        (left..=right).map(|x| (x, y)).collect()
    }
}

impl Graph {
    pub fn new(ink: &Ink) -> Result<Self, Error> {
        let n = ink.strokes.len();
        if n > u32::MAX as usize
            || ink
                .strokes
                .iter()
                .any(|s| s.points.len() > u32::MAX as usize)
        {
            return Err(Error::Backend("page exceeds source index limits".into()));
        }
        let nodes = ink
            .strokes
            .iter()
            .map(Node::new)
            .collect::<Result<Vec<_>, _>>()?;
        // Prefer moving bodies over straight detached accents and crossbars.
        let bodies = nodes
            .iter()
            .filter(|a| a.h() > 0. && !a.flat() && a.length > 1.15 * a.chord);
        let height = median(bodies.map(|a| a.h()).collect())
            .or_else(|| {
                median(
                    nodes
                        .iter()
                        .filter(|a| a.h() > 0. && !a.flat())
                        .map(|a| a.h())
                        .collect(),
                )
            })
            .unwrap_or(1.);
        let mut overflow = false;
        let mut grid = BTreeMap::<_, Vec<usize>>::new();
        let occupied: Vec<_> = nodes
            .iter()
            .enumerate()
            .map(|(i, &a)| {
                if ink.strokes[i].points.is_empty() {
                    return vec![];
                }
                let keys = cells(a, 4. * height, &mut overflow);
                for &key in &keys {
                    let bucket = grid.entry(key).or_default();
                    if bucket.len() < BUCKET {
                        bucket.push(i);
                    } else {
                        overflow = true;
                    }
                }
                keys
            })
            .collect();

        let mut neighbours = Vec::with_capacity(n);
        for (i, &a) in nodes.iter().enumerate() {
            let mut ids = Vec::new();
            for &(x, y) in &occupied[i] {
                for dx in -1..=1 {
                    for dy in -1..=1 {
                        if let Some(bucket) =
                            grid.get(&(x.saturating_add(dx), y.saturating_add(dy)))
                        {
                            ids.extend_from_slice(bucket);
                        }
                    }
                }
            }
            ids.sort_unstable();
            ids.dedup();
            ids.retain(|&j| j != i);
            let distance = |j: usize| a.gap(nodes[j]) + (a.y() - nodes[j].y()).abs();
            ids.sort_unstable_by(|&j, &k| distance(j).total_cmp(&distance(k)).then(j.cmp(&k)));
            if ids.len() > NEAREST {
                overflow = true;
                ids.truncate(NEAREST);
            }
            for j in [i.checked_sub(1), (i + 1 < n).then_some(i + 1)]
                .into_iter()
                .flatten()
            {
                if !ids.contains(&j) && !occupied[j].is_empty() {
                    ids.push(j);
                }
            }
            ids.shrink_to_fit();
            neighbours.push(ids);
        }
        let local = local_heights(&nodes, &neighbours, height);
        Ok(Self {
            nodes,
            height,
            neighbours,
            overflow,
            local,
        })
    }
}

fn moving(a: &Node) -> bool {
    a.h() > 0. && !a.flat() && a.length > 1.15 * a.chord
}

// Writing size per stroke, from the moving bodies among its neighbours whose
// baseline is near its own: the strokes of its row. The page height is
// kept unless the row is at least half as large again, so a page of one
// writing size reads as before. Smaller rows keep the page height: their
// thresholds stay as loose as on the rest of the page.
fn local_heights(nodes: &[Node], neighbours: &[Vec<usize>], height: f64) -> Vec<f64> {
    nodes
        .iter()
        .zip(neighbours)
        .enumerate()
        .map(|(i, (&a, ids))| {
            let row = std::iter::once(&i)
                .chain(ids)
                .map(|&j| nodes[j])
                .filter(|b| moving(b) && (a.baseline - b.baseline).abs() <= 0.4 * a.h().min(b.h()))
                .map(|b| b.h())
                .collect::<Vec<_>>();
            // The stroke itself and at least three others.
            if row.len() < 3 {
                return height;
            }
            let size = median(row).unwrap();
            if size <= 1.5 * height {
                height
            } else {
                size.min(3. * height)
            }
        })
        .collect()
}
