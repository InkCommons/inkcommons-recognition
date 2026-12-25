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
        let local = local_heights(&nodes, &neighbours, height, |i| {
            wider_row(&nodes, i, &occupied[i], &grid, height)
        });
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
// thresholds stay as loose as on the rest of the page. When the neighbours
// hold too few row strokes, `wider` searches again at the stroke's own scale.
fn local_heights(
    nodes: &[Node],
    neighbours: &[Vec<usize>],
    height: f64,
    wider: impl Fn(usize) -> Vec<usize>,
) -> Vec<f64> {
    nodes
        .iter()
        .zip(neighbours)
        .enumerate()
        .map(|(i, (&a, ids))| {
            let row = |ids: &[usize]| {
                std::iter::once(&i)
                    .chain(ids)
                    .map(|&j| nodes[j])
                    .filter(|b| {
                        moving(b) && (a.baseline - b.baseline).abs() <= 0.4 * a.h().min(b.h())
                    })
                    .map(|b| b.h())
                    .collect::<Vec<_>>()
            };
            let mut sizes = row(ids);
            // The stroke itself and at least three others.
            if sizes.len() < 3 {
                sizes = row(&wider(i));
            }
            if sizes.len() < 3 {
                return height;
            }
            let size = median(sizes).unwrap();
            if size <= 1.5 * height {
                height
            } else {
                size.min(3. * height)
            }
        })
        .collect()
}

// Largest reach of the row search, in grid cells: the writing size is capped
// at three page heights, so a stroke never needs to look further.
const ROW_REACH: i64 = 3;

// Row candidates for a stroke taller than the page height. The neighbour
// grid has cells of four page heights, so the gaps between the words of a
// larger row can put its other words out of reach. Here the horizontal reach
// is four of the stroke's own heights, the ratio of the grid cell to the
// page height, so the row is searched at its own scale (#323). A stroke no
// taller than the page height gets no candidates: its neighbours already
// cover that reach.
fn wider_row(
    nodes: &[Node],
    i: usize,
    keys: &[(i64, i64)],
    grid: &BTreeMap<(i64, i64), Vec<usize>>,
    height: f64,
) -> Vec<usize> {
    let a = nodes[i];
    let ratio = a.h() / height;
    if ratio.is_nan() || ratio <= 1. {
        return vec![];
    }
    let reach = (ratio.ceil() as i64).min(ROW_REACH);
    let mut ids = Vec::new();
    for &(x, y) in keys {
        for dx in -reach..=reach {
            for dy in -reach..=reach {
                if let Some(bucket) = grid.get(&(x.saturating_add(dx), y.saturating_add(dy))) {
                    ids.extend(
                        bucket
                            .iter()
                            .filter(|&&j| j != i && a.gap(nodes[j]) <= 4. * a.h()),
                    );
                }
            }
        }
    }
    ids.sort_unstable();
    ids.dedup();
    ids
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Point;

    // A wavy body like a cursive run: `h` high, `w` wide, from (x, top).
    fn run(x: f32, top: f32, w: f32, h: f32) -> Stroke {
        let points = (0..=40)
            .map(|k| {
                let t = k as f32 / 40.;
                Point {
                    x: x + w * t,
                    y: top + h * (0.5 - 0.5 * (t * 6. * std::f32::consts::PI).cos()),
                    t: None,
                    pressure: None,
                }
            })
            .collect();
        Stroke { points }
    }

    // A row written three times larger than the page, with word gaps wider
    // than the reach of the page-height grid, keeps its own writing size
    // (#323).
    #[test]
    fn a_larger_row_with_wide_word_gaps_keeps_its_size() {
        let mut strokes: Vec<Stroke> = (0..12)
            .flat_map(|line| {
                (0..4).map(move |word| run(5. * word as f32, 3. * line as f32, 3., 1.))
            })
            .collect();
        let large = strokes.len();
        // Words of two letters 3 wide, 9 apart: more than two grid cells.
        strokes.extend((0..4).flat_map(|word| {
            let x = 15. * word as f32;
            [run(x, 60., 3., 3.), run(x + 3., 60., 3., 3.)]
        }));
        let graph = Graph::new(&Ink { strokes }).unwrap();
        assert!(
            (graph.height - 1.).abs() < 1e-6,
            "page height {}",
            graph.height
        );
        for i in large..graph.nodes.len() {
            assert!(
                (graph.local[i] - 3.).abs() < 1e-6,
                "stroke {i}: local {}",
                graph.local[i]
            );
        }
        // The page-size rows keep the page height.
        assert!(graph.local[..large].iter().all(|&h| (h - 1.).abs() < 1e-6));
    }
}
