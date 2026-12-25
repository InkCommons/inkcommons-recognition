//! Deterministic, single-column page analysis before line preprocessing.
//! Every source ordinal belongs to one text line, drawing, formula or the
//! unresolved list. Layout order never changes capture order within a group.
#[cfg(feature = "formula-alternatives")]
mod alternatives;
#[cfg(feature = "math-braced-rows")]
mod braced_rows;
mod edit;
mod formula;
mod graph;
#[cfg(feature = "math-late-comma")]
mod late_comma;
#[cfg(feature = "math-late-minus")]
mod late_minus;
#[cfg(feature = "math-late-rank")]
mod late_rank;
mod math;
#[cfg(feature = "mixed-math")]
mod mixed;
#[cfg(feature = "product-scope")]
mod product;
mod read;
#[cfg(any(
    feature = "math-minus-row",
    feature = "math-nine-tail",
    feature = "math-late-row"
))]
mod row;
#[cfg(feature = "math-script-return")]
mod script_return;
#[cfg(feature = "math-script-seven")]
mod script_seven;
#[cfg(any(
    feature = "uncrossed-seven",
    feature = "math-script-seven",
    feature = "math-return-seven"
))]
mod seven;
#[cfg(feature = "math-shape-context")]
mod shape_context;
#[cfg(feature = "math-signed-power")]
mod signed_power;
#[cfg(feature = "math-signed-script")]
mod signed_script;
#[cfg(feature = "spatial-math")]
mod spatial;
mod system;
#[cfg(any(feature = "math-upper-bowl", feature = "math-late-rank"))]
mod upper_bowl;
#[cfg(feature = "view-probe")]
pub mod view_probe;

use crate::{Error, Ink};
pub use edit::{apply_overrides, Override, StrokeClass};
use graph::{median, Graph, Node};
pub use math::{
    recognize_math_page, recognize_math_page_rescored, recognize_math_region,
    recognize_math_region_rescored, region_ink, MathPage,
};
pub(crate) use read::project;
pub use read::{recognize_layout, recognize_page, OverrideId, PageRecognition, PageRecognizer};
use std::collections::BTreeMap;
pub use system::{
    read_system, recognize_math_system, MathSystem, ModelReader, SystemReader, SystemRow,
    MATH_SYSTEM_VERSION,
};

/// Main baselines in ink units, y increasing downwards. Give the vertical
/// distance at fixed x, and dy/dx (the tangent of the paper angle).
#[derive(Clone, Copy, Debug)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Deserialize, serde::Serialize),
    serde(deny_unknown_fields)
)]
pub struct Ruling {
    pub origin: [f32; 2],
    pub slope: f32,
    pub spacing: f32,
}

impl Ruling {
    // Reward a shared row only when both lower edges support the hint.
    fn aligned(self, a: Node, b: Node, h: f64) -> bool {
        let [x, y] = self.origin.map(f64::from);
        let step = self.spacing as f64;
        if !(0.65 * h..=12. * h).contains(&step) || self.slope.abs() > 0.3 {
            return false;
        }
        let offset = |n: Node| n.baseline - y - (n.x() - x) * self.slope as f64;
        let row = (offset(a) / step).round() * step;
        (offset(a) - row).abs() < 0.23 * h && (offset(b) - row).abs() < 0.23 * h
    }
}

#[derive(Clone, Copy, Debug)]
pub struct PageOptions {
    pub ruling: Option<Ruling>,
    /// Disable to measure grouping with detached marks left unresolved.
    pub attach_marks: bool,
}

impl Default for PageOptions {
    fn default() -> Self {
        Self {
            ruling: None,
            attach_marks: true,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct TextLine {
    /// Local line ordinal to page ordinal, strictly increasing.
    pub strokes: Vec<u32>,
    /// Left to right, each containing page ordinals in capture order.
    pub words: Vec<Vec<u32>>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct PageLayout {
    /// Top to bottom.
    pub lines: Vec<TextLine>,
    pub drawings: Vec<Vec<u32>>,
    pub math: Vec<Vec<u32>>,
    /// Includes every empty stroke and ambiguous mark.
    pub unresolved: Vec<u32>,
    /// At least one spatial search hit a cell or neighbour limit.
    pub overflow: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Body,
    Mark,
    Bar,
    Other,
}

// Conservative region proposals. A label inside a contour stays eligible
// for text. Require distinct components above AND below a fraction bar.
fn regions(ink: &Ink, g: &Graph, page: &mut PageLayout) -> Vec<Kind> {
    let h = g.height;
    let mut kinds: Vec<_> = g
        .nodes
        .iter()
        .enumerate()
        .map(|(i, &a)| {
            if ink.strokes[i].points.is_empty() {
                return Kind::Other;
            }
            if a.h() > 1.6 * h && a.w() > 1.6 * h && a.chord < 0.15 * a.w().max(a.h()) {
                page.drawings.push(vec![i as u32]);
                Kind::Other
            } else if a.flat() && a.w() > 0.85 * h {
                Kind::Bar
            } else if a.h() < 0.36 * h && a.w() <= 0.85 * h && a.length <= 1.2 * h {
                Kind::Mark
            } else if a.h() == 0. || a.h() > 2.7 * h || a.flat() {
                Kind::Other
            } else {
                Kind::Body
            }
        })
        .collect();
    for (i, &bar) in g.nodes.iter().enumerate() {
        if kinds[i] != Kind::Bar {
            continue;
        }
        let mut region = vec![i as u32];
        let (mut above, mut below) = (false, false);
        for &j in &g.neighbours[i] {
            let b = g.nodes[j];
            if kinds[j] != Kind::Body
                || b.left < bar.left
                || b.right > bar.right
                || b.h() > 1.25 * h
            {
                continue;
            }
            if (0.0..0.45 * h).contains(&(bar.top - b.bottom)) {
                above = true;
            } else if (0.0..0.45 * h).contains(&(b.top - bar.bottom)) {
                below = true;
            } else {
                continue;
            }
            region.push(j as u32);
        }
        if above && below {
            region.sort_unstable();
            for &j in &region {
                kinds[j as usize] = Kind::Other;
            }
            page.math.push(region);
        }
    }
    kinds
}

// Merge strong edges first. The full spread of each refitted band limits
// transitive joins through a descender between two otherwise distinct rows.
fn lines(g: &Graph, kinds: &[Kind], ruling: Option<Ruling>) -> Vec<Vec<usize>> {
    let h = g.height;
    let mut edges = Vec::new();
    for (i, &a) in g.nodes.iter().enumerate() {
        if kinds[i] != Kind::Body {
            continue;
        }
        for &j in &g.neighbours[i] {
            if kinds[j] != Kind::Body {
                continue;
            }
            let b = g.nodes[j];
            let aligned = ruling.is_some_and(|r| r.aligned(a, b, h));
            let gap = a.gap(b) / h;
            let residual = (a.band() - b.band()).abs() / h;
            let overlap = (a.bottom.min(b.bottom) - a.top.max(b.top)) / a.h().min(b.h());
            if gap > 4.
                || residual > if aligned { 0.92 } else { 0.72 }
                || (!aligned && overlap < 0.1)
            {
                continue;
            }
            let cost = residual + 0.1 * gap - 0.15 * overlap + 0.01 * i.abs_diff(j).min(10) as f64
                - if aligned { 0.25 } else { 0. };
            edges.push((cost, i.min(j), i.max(j)));
        }
    }
    edges.sort_unstable_by(|a, b| a.partial_cmp(b).unwrap());
    let mut parent: Vec<_> = (0..g.nodes.len()).collect();
    let mut bounds: Vec<_> = g.nodes.iter().map(|a| (a.band(), a.band())).collect();
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    for (_, i, j) in edges {
        let (u, v) = (root(&mut parent, i), root(&mut parent, j));
        if u == v {
            continue;
        }
        let lo = bounds[u].0.min(bounds[v].0);
        let hi = bounds[u].1.max(bounds[v].1);
        if hi - lo <= 0.95 * h {
            parent[v] = u;
            bounds[u] = (lo, hi);
        }
    }
    let mut groups = BTreeMap::<_, Vec<_>>::new();
    for (i, &kind) in kinds.iter().enumerate() {
        if kind == Kind::Body {
            groups.entry(root(&mut parent, i)).or_default().push(i);
        }
    }
    // Sort by median lower band with spatial and source ties.
    let key = |group: &[usize]| {
        let y = median(group.iter().map(|&i| g.nodes[i].band()).collect()).unwrap();
        let x = group
            .iter()
            .map(|&i| g.nodes[i].left)
            .fold(f64::INFINITY, f64::min);
        (y, x, group[0])
    };
    let mut ordered: Vec<_> = groups.into_values().map(|ids| (key(&ids), ids)).collect();
    ordered.sort_unstable_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    ordered.into_iter().map(|(_, ids)| ids).collect()
}

fn words(g: &Graph, mut ids: Vec<usize>) -> TextLine {
    let local = median(ids.iter().map(|&i| g.nodes[i].h()).collect()).unwrap();
    let threshold = 0.25 * local.clamp(0.65 * g.height, 1.25 * g.height);
    ids.sort_by(|&i, &j| g.nodes[i].left.total_cmp(&g.nodes[j].left));
    let mut words = Vec::new();
    let mut right = f64::NEG_INFINITY;
    for i in ids {
        let a = g.nodes[i];
        if a.left - right > threshold {
            words.push(Vec::new());
        }
        words.last_mut().unwrap().push(i as u32);
        right = right.max(a.right);
    }
    TextLine {
        strokes: vec![],
        words,
    }
}

fn host(g: &Graph, i: usize, owners: &[Option<(usize, usize)>]) -> Option<(usize, usize)> {
    let m = g.nodes[i];
    let h = g.height;
    let mut scores = BTreeMap::new();
    for &j in &g.neighbours[i] {
        let Some(owner) = owners[j] else {
            continue;
        };
        let b = g.nodes[j];
        let dx = (b.left - m.x()).max(m.x() - b.right).max(0.) / h;
        let rise = (b.baseline - m.y()) / h;
        if dx > 0.18 || rise < 0.2 || m.y() < b.top - 1.05 * h {
            continue;
        }
        let cost = 3. * dx + (rise - 0.8).abs() + 0.005 * i.abs_diff(j).min(10) as f64;
        let score = scores.entry(owner).or_insert(f64::INFINITY);
        *score = cost.min(*score);
    }
    let mut ranked: Vec<_> = scores.into_iter().collect();
    ranked.sort_by(|a, b| a.1.total_cmp(&b.1));
    let &(owner, cost) = ranked.first()?;
    if ranked.get(1).is_some_and(|other| other.1 - cost < 0.1) {
        None
    } else {
        Some(owner)
    }
}

/// Analyse a snapshot. Empty and all-dot pages have no text lines.
/// Non-finite coordinates and unrepresentable source indices are errors.
pub fn analyze_page(ink: &Ink, options: PageOptions) -> Result<PageLayout, Error> {
    let g = Graph::new(ink)?;
    #[cfg(feature = "math-braced-rows")]
    if let Some(layout) = braced_rows::detect(ink, &g) {
        return Ok(layout);
    }
    let mut page = PageLayout {
        overflow: g.overflow,
        ..Default::default()
    };
    let mut kinds = regions(ink, &g, &mut page);
    formula::formulas(ink, &g, &mut kinds, &mut page);
    let mut owners = vec![None; g.nodes.len()];
    for group in lines(&g, &kinds, options.ruling) {
        let line = words(&g, group);
        for (w, word) in line.words.iter().enumerate() {
            for &j in word {
                owners[j as usize] = Some((page.lines.len(), w));
            }
        }
        page.lines.push(line);
    }
    if options.attach_marks {
        for (i, &kind) in kinds.iter().enumerate() {
            if kind == Kind::Mark {
                if let Some((l, w)) = host(&g, i, &owners) {
                    page.lines[l].words[w].push(i as u32);
                }
            }
        }
    }
    let mut used = vec![false; g.nodes.len()];
    for line in &mut page.lines {
        for word in &mut line.words {
            word.sort_unstable();
            line.strokes.extend_from_slice(word);
        }
        line.strokes.sort_unstable();
    }
    for &i in page
        .lines
        .iter()
        .flat_map(|l| &l.strokes)
        .chain(page.drawings.iter().chain(&page.math).flatten())
    {
        used[i as usize] = true;
    }
    page.unresolved = used
        .iter()
        .enumerate()
        .filter(|(_, taken)| !**taken)
        .map(|(i, _)| i as u32)
        .collect();
    #[cfg(feature = "mixed-math")]
    mixed::separate(&mut page, &g.nodes);
    Ok(page)
}
