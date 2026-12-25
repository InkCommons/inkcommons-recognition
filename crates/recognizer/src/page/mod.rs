//! Deterministic, single-column page analysis before line preprocessing.
//! Every source ordinal belongs to one text line, drawing, formula or the
//! unresolved list. Layout order never changes capture order within a group.
#[cfg(feature = "formula-alternatives")]
mod alternatives;
#[cfg(feature = "math-braced-rows")]
mod braced_rows;
mod drawing;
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
            // The height limit of bodies follows the writing size of the row
            // (#323). Contours, bars and marks, which belong to drawings, maths
            // and accents of any size, keep the page height.
            let (h, page_h) = (g.local[i], g.height);
            if ink.strokes[i].points.is_empty() {
                return Kind::Other;
            }
            if a.h() > 1.6 * page_h && a.w() > 1.6 * page_h && a.chord < 0.15 * a.w().max(a.h()) {
                page.drawings.push(vec![i as u32]);
                Kind::Other
            } else if a.flat() && a.w() > 0.85 * page_h {
                Kind::Bar
            } else if a.h() < 0.36 * page_h && a.w() <= 0.85 * page_h && a.length <= 1.2 * page_h {
                Kind::Mark
            } else if a.h() == 0. || a.h() > 2.7 * h || a.flat() {
                Kind::Other
            } else {
                Kind::Body
            }
        })
        .collect();
    let mut taken = vec![false; kinds.len()];
    for &i in page.drawings.iter().flatten() {
        taken[i as usize] = true;
    }
    drawing::open(&ink.strokes, g, &mut taken, &mut page.drawings);
    drawing::diagrams(&ink.strokes, g, &mut taken, &mut page.drawings);
    for &i in page.drawings.iter().flatten() {
        kinds[i as usize] = Kind::Other;
    }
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
    // Distances are in the smaller writing size of the two strokes (#323).
    let size = |i: usize, j: usize| g.local[i].min(g.local[j]);
    // Band height along the ruled rows: on a turned sheet with its slope
    // given, a whole line keeps one level (#323).
    let tilt = ruling.map_or(0., |r| f64::from(r.slope));
    let tilt = if tilt.abs() <= 0.3 { tilt } else { 0. };
    let level = |a: Node| a.band() - tilt * a.x();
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
            let h = size(i, j);
            let aligned = ruling.is_some_and(|r| r.aligned(a, b, h));
            let gap = a.gap(b) / h;
            let mut residual = (a.band() - b.band()).abs() / h;
            if aligned {
                residual = residual.min((level(a) - level(b)).abs() / h);
            }
            let overlap = (a.bottom.min(b.bottom) - a.top.max(b.top)) / a.h().min(b.h());
            if gap > 4.
                || residual > if aligned { 0.92 } else { 0.72 }
                || (!aligned && overlap < 0.1)
            {
                continue;
            }
            let cost = residual + 0.1 * gap - 0.15 * overlap + 0.01 * i.abs_diff(j).min(10) as f64
                - if aligned { 0.25 } else { 0. };
            edges.push((cost, i.min(j), i.max(j), aligned));
        }
    }
    edges.sort_unstable_by(|a, b| a.partial_cmp(b).unwrap());
    let mut parent: Vec<_> = (0..g.nodes.len()).collect();
    let mut bounds: Vec<_> = g.nodes.iter().map(|a| (a.band(), a.band())).collect();
    let mut sizes = g.local.clone();
    let mut levels: Vec<_> = g.nodes.iter().map(|&a| (level(a), level(a))).collect();
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    for (_, i, j, aligned) in edges {
        let (u, v) = (root(&mut parent, i), root(&mut parent, j));
        if u == v {
            continue;
        }
        let lo = bounds[u].0.min(bounds[v].0);
        let hi = bounds[u].1.max(bounds[v].1);
        let h = sizes[u].min(sizes[v]);
        let (low, high) = (levels[u].0.min(levels[v].0), levels[u].1.max(levels[v].1));
        if hi - lo <= 0.95 * h || (aligned && high - low <= 0.95 * h) {
            parent[v] = u;
            bounds[u] = (lo, hi);
            levels[u] = (low, high);
            sizes[u] = h;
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
    let size = median(ids.iter().map(|&i| g.local[i]).collect()).unwrap();
    let threshold = 0.25 * local.clamp(0.65 * size, 1.25 * size);
    let script = scripts(g, &ids, local);
    ids.sort_by(|&i, &j| g.nodes[i].left.total_cmp(&g.nodes[j].left));
    // A turned sheet widens each box along the line by about its height
    // times the slope, which closes the gaps between words (#323).
    let slope = slope(g, &ids, local);
    let widen = |a: Node| 0.5 * slope.abs() * a.h();
    let mut words = Vec::new();
    let mut right = f64::NEG_INFINITY;
    let mut previous = None;
    for i in ids {
        let a = g.nodes[i];
        // A raised or lowered symbol is a word of its own, so that it is
        // never read as a letter of the word on its baseline.
        if a.left + widen(a) - right > threshold || previous.is_some_and(|p| p != script(i)) {
            words.push(Vec::new());
        }
        previous = Some(script(i));
        words.last_mut().unwrap().push(i as u32);
        right = right.max(a.right - widen(a));
    }
    TextLine {
        strokes: vec![],
        words,
    }
}

// Slope of a line from the baselines of its strokes, sorted by `left`: the
// median over pairs of nearby strokes at least `size` apart, or 0 when the
// line is within the usual wander of a level sheet.
fn slope(g: &Graph, ids: &[usize], size: f64) -> f64 {
    let mut slopes = Vec::new();
    for (k, &i) in ids.iter().enumerate() {
        for &j in ids.iter().skip(k + 1).take(8) {
            let (a, b) = (g.nodes[i], g.nodes[j]);
            let dx = b.x() - a.x();
            if dx.abs() >= size {
                slopes.push((b.baseline - a.baseline) / dx);
            }
        }
    }
    median(slopes).filter(|s| s.abs() >= 0.03).unwrap_or(0.)
}

// The baseline under a body: its bottom unless a descender pulls it down.
fn reference(b: Node) -> f64 {
    if b.bottom - b.baseline <= 0.25 * b.h() {
        b.bottom
    } else {
        b.baseline
    }
}

// Whether `s` is raised or lowered against the baseline `base`.
fn shifted(s: Node, base: f64) -> bool {
    let raised = s.bottom <= base - 0.35 * s.h();
    let lowered = s.top >= base - 0.65 * s.h() && s.bottom >= base + 0.4 * s.h();
    raised || lowered
}

// A lowered or raised symbol can miss its line: its band is too far from
// the line's. Move a group of at most two small strokes into the line of
// the nearest body on its left, when it is shifted against that body and
// within reach of it (#322).
fn adopt_scripts(g: &Graph, groups: &mut Vec<Vec<usize>>) {
    let h = g.height;
    let mut line_of = vec![None; g.nodes.len()];
    for (l, group) in groups.iter().enumerate() {
        for &i in group {
            line_of[i] = Some(l);
        }
    }
    let mut moves = Vec::new();
    for (l, group) in groups.iter().enumerate() {
        if group.len() > 2 || group.iter().any(|&i| g.nodes[i].h() > 1.2 * h) {
            continue;
        }
        let &first = group
            .iter()
            .min_by(|&&a, &&b| g.nodes[a].left.total_cmp(&g.nodes[b].left))
            .unwrap();
        let s = g.nodes[first];
        let host = g.neighbours[first]
            .iter()
            .filter_map(|&j| Some((j, line_of[j]?)))
            .filter(|&(j, k)| {
                let b = g.nodes[j];
                let base = reference(b);
                k != l
                    && groups[k].len() > 2
                    && b.h() >= 0.5 * s.h()
                    && b.right <= s.left + 0.3 * s.w()
                    && s.left - b.right <= h
                    && s.top <= base + 0.3 * h
                    && s.bottom >= base - 1.2 * h
                    && s.bottom >= b.top - 0.3 * s.h()
                    && shifted(s, base)
            })
            .min_by(|a, b| {
                let gap = |j: usize| s.left - g.nodes[j].right;
                gap(a.0).total_cmp(&gap(b.0))
            });
        if let Some((_, k)) = host {
            moves.push((l, k));
        }
    }
    for &(from, to) in &moves {
        let ids = std::mem::take(&mut groups[from]);
        groups[to].extend(ids);
    }
    groups.retain(|group| !group.is_empty());
}

// Raised and lowered symbols of a line (#322). Walk left to right. A body
// no larger than the line's typical stroke is a script when its bottom is
// well above, or its top near and its bottom well below, the baseline of
// the nearest body on its left. A body over or under a letter that sits on
// that baseline is an accent or part of the letter, not a script. A body
// beside a script, at its height, continues it.
fn scripts(g: &Graph, ids: &[usize], local: f64) -> impl Fn(usize) -> bool {
    let mut sorted = ids.to_vec();
    sorted.sort_by(|&i, &j| g.nodes[i].left.total_cmp(&g.nodes[j].left));
    let mut flags = std::collections::BTreeSet::new();
    for (k, &i) in sorted.iter().enumerate() {
        let s = g.nodes[i];
        if s.h() > 1.2 * local || s.w() > 1.5 * local || s.h() <= 0. {
            continue;
        }
        let Some(&j) = sorted[..k].iter().rev().find(|&&j| {
            let b = g.nodes[j];
            b.h() >= 0.5 * s.h() && b.right <= s.left + 0.3 * s.w() && s.left - b.right <= local
        }) else {
            continue;
        };
        let b = g.nodes[j];
        if flags.contains(&j) {
            // Another stroke of the same script: beside it, at its height.
            if (s.y() - b.y()).abs() <= 0.3 * b.h().max(s.h()) && s.left - b.right <= 0.3 * local {
                flags.insert(i);
            }
            continue;
        }
        let base = reference(b);
        let on_base = |a: Node| a.top <= base - 0.2 * local && a.bottom >= base - 0.1 * local;
        // Over or under a letter that sits on the baseline: an accent or a
        // letter part. A lowered script written under a raised one does not
        // sit on the baseline.
        let covered = sorted.iter().any(|&o| {
            let a = g.nodes[o];
            o != i
                && !flags.contains(&o)
                && on_base(a)
                && (reference(a) - base).abs() <= 0.15 * local
                && a.right.min(s.right) - a.left.max(s.left) > 0.5 * s.w()
        });
        if !covered && shifted(s, base) {
            flags.insert(i);
        }
    }
    move |i| flags.contains(&i)
}

// Punctuation on a baseline (#322): a mark whose centre lies on the lower
// edge of a body it follows on its line. Such a mark is not a dot or an
// accent: it joins the word it follows, within a word space. Also report
// the line on whose baseline the mark lies, beside a body of that line.
fn punctuation(
    g: &Graph,
    i: usize,
    owners: &[Option<(usize, usize)>],
) -> (Option<(usize, usize)>, Option<usize>) {
    let m = g.nodes[i];
    let h = g.height;
    let mut best: Option<(f64, (usize, usize))> = None;
    let mut on_line = None;
    for &j in &g.neighbours[i] {
        let Some(owner) = owners[j] else {
            continue;
        };
        let b = g.nodes[j];
        let dx = m.left - b.right;
        let level = m.y() - b.baseline;
        let level_ok = (-0.2 * h..=0.35 * h).contains(&level) && b.h() >= 0.36 * h;
        if level_ok && m.gap(b) > 0. && m.gap(b) <= 1.5 * h {
            on_line = Some(owner.0);
        }
        if !level_ok || dx > h || m.x() < b.left + 0.5 * b.w() || m.x() < b.right - 0.2 * h {
            continue;
        }
        let cost = dx.max(0.) + 0.5 * level.abs();
        if best.is_none_or(|(c, _)| cost < c) {
            best = Some((cost, owner));
        }
    }
    // Punctuation sits between or after words, not inside one: a word that
    // continues past the mark does not own it.
    let inside = |owner: (usize, usize)| {
        g.neighbours[i]
            .iter()
            .any(|&j| owners[j] == Some(owner) && g.nodes[j].right > m.right + 0.2 * h)
    };
    let best = best.map(|(_, owner)| owner).filter(|&o| !inside(o));
    (best, on_line)
}

// The upper mark of a colon or semicolon: straight above a baseline
// punctuation mark, at about the x-height.
fn upper_dot(g: &Graph, i: usize, lower: &[Option<(usize, usize)>]) -> Option<(usize, usize)> {
    let m = g.nodes[i];
    let h = g.height;
    g.neighbours[i].iter().find_map(|&j| {
        let p = g.nodes[j];
        let owner = lower[j]?;
        ((m.x() - p.x()).abs() <= 0.3 * h && (0.25 * h..=1.2 * h).contains(&(p.y() - m.y())))
            .then_some(owner)
    })
}

// The word a dot or accent belongs to, with its rise over that word in page
// heights.
fn host(g: &Graph, i: usize, owners: &[Option<(usize, usize)>]) -> Option<((usize, usize), f64)> {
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
        // A dot or accent sits just above its word: higher, it belongs to
        // the line above (#322, was 1.05 page heights).
        if dx > 0.18 || rise < 0.2 || m.y() < b.top - 0.7 * h {
            continue;
        }
        let cost = 3. * dx + (rise - 0.8).abs() + 0.005 * i.abs_diff(j).min(10) as f64;
        let score = scores.entry(owner).or_insert((f64::INFINITY, rise));
        if cost < score.0 {
            *score = (cost, rise);
        }
    }
    let mut ranked: Vec<_> = scores.into_iter().collect();
    ranked.sort_by(|a, b| a.1 .0.total_cmp(&b.1 .0));
    let &(owner, (cost, rise)) = ranked.first()?;
    if ranked.get(1).is_some_and(|other| other.1 .0 - cost < 0.1) {
        None
    } else {
        Some((owner, rise))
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
    // Underlines (#322), once maths regions have taken their bars.
    let under: Vec<_> = (0..kinds.len())
        .filter(|&i| {
            matches!(kinds[i], Kind::Bar | Kind::Body)
                && drawing::underline(
                    &g,
                    &ink.strokes,
                    i,
                    |j| j != i && kinds[j] == Kind::Body,
                    |j| page.drawings.iter().flatten().any(|&d| d as usize == j),
                )
        })
        .collect();
    for i in under {
        kinds[i] = Kind::Other;
        page.drawings.push(vec![i as u32]);
    }
    let mut owners = vec![None; g.nodes.len()];
    let mut groups = lines(&g, &kinds, options.ruling);
    adopt_scripts(&g, &mut groups);
    for group in groups {
        let line = words(&g, group);
        for (w, word) in line.words.iter().enumerate() {
            for &j in word {
                owners[j as usize] = Some((page.lines.len(), w));
            }
        }
        page.lines.push(line);
    }
    if options.attach_marks {
        let marks: Vec<_> = (0..kinds.len())
            .filter(|&i| kinds[i] == Kind::Mark)
            .collect();
        let mut lower = vec![None; kinds.len()];
        let mut on_line = vec![None; kinds.len()];
        for &i in &marks {
            (lower[i], on_line[i]) = punctuation(&g, i, &owners);
        }
        for &i in &marks {
            let dot = host(&g, i, &owners);
            // A mark on one line's baseline that is also a plausible dot or
            // accent of another line is ambiguous: leave it unresolved, unless
            // it is unusually high for a dot. A mark on a baseline away from
            // any word is not a dot of another line either.
            let owner = match (lower[i], dot) {
                (Some(p), Some((d, rise))) if p.0 != d.0 => match rise {
                    r if r > 1.1 => Some(p),
                    r if (0.45..=1.05).contains(&r) => Some(d),
                    _ => None,
                },
                (Some(p), _) => Some(p),
                // Where lines are close, a typical dot height still wins.
                (None, Some((d, rise)))
                    if on_line[i].is_some_and(|l| l != d.0) && !(0.4..=1.2).contains(&rise) =>
                {
                    None
                }
                (None, _) => upper_dot(&g, i, &lower).or(dot.map(|(d, _)| d)),
            };
            if let Some((l, w)) = owner {
                page.lines[l].words[w].push(i as u32);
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
