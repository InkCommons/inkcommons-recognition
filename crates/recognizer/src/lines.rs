//! Text line segmentation before line recognition (multi-line ink).
//!
//! The line model reads one line. Ink with several lines, such as a short
//! paragraph written on the demo pad, is first split into text lines here,
//! then each line is read on its own and the readings are joined with `\n`
//! ([`recognize_multiline`]).
//!
//! The method is deterministic and needs no model:
//!
//! 1. **Scale.** `h`, a typical body stroke height, from the stroke boxes.
//! 2. **Body and marks.** Small strokes (dots, accents, apostrophes,
//!    cedilla) and flat ones (t-bars) are marks; the rest is body.
//! 3. **Slant.** The page slope is the median slope between capture-
//!    consecutive body strokes that sit side by side.
//! 4. **Lines.** Body strokes are clustered by their deskewed centres: a gap
//!    larger than a fraction of `h` between sorted centres starts a line.
//!    Each line then gets its own track (a least-squares line through its
//!    centres, pulled towards the page slope when short) and every body
//!    stroke moves to the nearest track. This tolerates drifting and
//!    differently slanted baselines. Lines whose tracks meet are merged.
//! 5. **Marks.** A mark joins the line of the nearest body stroke under or
//!    over it, preferring the stroke below (a dot or accent sits above its
//!    letter) and, on a near tie, the line written just before the mark.
//!
//! Every non-empty stroke belongs to exactly one line; empty strokes belong
//! to none. Lines go from top to bottom, and their strokes keep capture
//! order. The page analyser ([`crate::page`]) does more (words, drawings,
//! formulas) but is larger than the browser budget; this stage only finds
//! lines.
use crate::{Error, Ink, Options, Recognition, Recognizer};

/// One text line: its strokes as page ordinals in capture order, the box of
/// its ink (`[min x, min y, max x, max y]`) and the slope of its track
/// (dy/dx, y down).
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct Line {
    pub strokes: Vec<u32>,
    #[cfg_attr(feature = "serde", serde(rename = "box"))]
    pub bbox: [f32; 4],
    pub slope: f32,
}

#[derive(Clone, Copy, Debug)]
struct Shape {
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    length: f32,
}

impl Shape {
    fn w(self) -> f32 {
        self.x1 - self.x0
    }
    fn h(self) -> f32 {
        self.y1 - self.y0
    }
    fn cx(self) -> f32 {
        (self.x0 + self.x1) / 2.
    }
    fn cy(self) -> f32 {
        (self.y0 + self.y1) / 2.
    }
}

fn shapes(ink: &Ink) -> Vec<Option<Shape>> {
    ink.strokes
        .iter()
        .map(|s| {
            let first = s.points.first()?;
            let mut shape = Shape {
                x0: first.x,
                y0: first.y,
                x1: first.x,
                y1: first.y,
                length: 0.,
            };
            for pair in s.points.windows(2) {
                shape.length += (pair[1].x - pair[0].x).hypot(pair[1].y - pair[0].y);
            }
            for p in &s.points {
                shape.x0 = shape.x0.min(p.x);
                shape.y0 = shape.y0.min(p.y);
                shape.x1 = shape.x1.max(p.x);
                shape.y1 = shape.y1.max(p.y);
            }
            [shape.x0, shape.y0, shape.x1, shape.y1]
                .iter()
                .all(|v| v.is_finite())
                .then_some(shape)
        })
        .collect()
}

// Every sort here goes through this one insertion sort (by key, then
// index): a page has at most a few hundred strokes, and the standard sorts
// would add about 10 kB of code to the Wasm module per instantiation.
fn by_key(mut keyed: Vec<(f32, usize)>) -> Vec<(f32, usize)> {
    for i in 1..keyed.len() {
        let mut j = i;
        while j > 0
            && keyed[j - 1]
                .0
                .total_cmp(&keyed[j].0)
                .then(keyed[j - 1].1.cmp(&keyed[j].1))
                .is_gt()
        {
            keyed.swap(j - 1, j);
            j -= 1;
        }
    }
    keyed
}

fn median(values: Vec<f32>) -> Option<f32> {
    let sorted = by_key(values.into_iter().map(|v| (v, 0)).collect());
    sorted.get(sorted.len() / 2).map(|v| v.0)
}

/// A line track: y = a + b x.
#[derive(Clone, Copy, Debug)]
struct Track {
    a: f32,
    b: f32,
}

impl Track {
    fn at(self, x: f32) -> f32 {
        self.a + self.b * x
    }
}

// Least squares through the centres, weighted by width, with the slope
// pulled towards the page slope when the line is short or has few strokes.
fn fit(members: &[usize], shapes: &[Shape], slope: f32, h: f32) -> Track {
    let weight = |s: &Shape| s.w().max(0.25 * h);
    let total: f32 = members.iter().map(|&i| weight(&shapes[i])).sum();
    let mx = members
        .iter()
        .map(|&i| weight(&shapes[i]) * shapes[i].cx())
        .sum::<f32>()
        / total;
    let my = members
        .iter()
        .map(|&i| weight(&shapes[i]) * shapes[i].cy())
        .sum::<f32>()
        / total;
    let (mut sxx, mut sxy) = (0., 0.);
    for &i in members {
        let (dx, dy) = (shapes[i].cx() - mx, shapes[i].cy() - my);
        sxx += weight(&shapes[i]) * dx * dx;
        sxy += weight(&shapes[i]) * dx * dy;
    }
    // A prior of a few body widths on the page slope.
    let prior = total * (2. * h) * (2. * h);
    let b = ((sxy + prior * slope) / (sxx + prior)).clamp(-0.5, 0.5);
    Track { a: my - b * mx, b }
}

/// Group the strokes of `ink` into text lines, top to bottom.
pub fn segment_lines(ink: &Ink) -> Vec<Line> {
    let shapes = shapes(ink);
    let present: Vec<usize> = (0..shapes.len()).filter(|&i| shapes[i].is_some()).collect();
    if present.is_empty() {
        return Vec::new();
    }
    let s: Vec<Shape> = shapes
        .iter()
        .map(|s| {
            s.unwrap_or(Shape {
                x0: 0.,
                y0: 0.,
                x1: 0.,
                y1: 0.,
                length: 0.,
            })
        })
        .collect();

    // 1. Scale: the median stroke height weighted by ink length, so that
    // words outweigh the dots, accents and bars around them.
    let h = {
        let weight = |i: usize| s[i].length.max(1e-6);
        let weighted = by_key(present.iter().map(|&i| (s[i].h(), i)).collect());
        let half = present.iter().map(|&i| weight(i)).sum::<f32>() / 2.;
        let mut acc = 0.;
        weighted
            .iter()
            .find(|&&(_, i)| {
                acc += weight(i);
                acc >= half
            })
            .map(|w| w.0)
            .filter(|&v| v > 0.)
            .or_else(|| median(present.iter().map(|&i| s[i].w()).collect()))
            .filter(|&v| v > 0.)
            .unwrap_or(1.)
    };

    // 2. Marks: small (dots, accents, apostrophes, cedilla) or flat (bars).
    let mark = |i: usize| {
        let a = s[i];
        let small = a.w().max(a.h()) < 0.45 * h && a.length < 1.6 * h;
        let bar = a.h() < 0.22 * h && a.w() < 2.5 * h;
        small || bar
    };
    let mut body: Vec<usize> = present.iter().copied().filter(|&i| !mark(i)).collect();
    if body.is_empty() {
        body = present.clone();
    }
    let marks: Vec<usize> = present
        .iter()
        .copied()
        .filter(|i| !body.contains(i))
        .collect();

    // 3. Page slope from capture-consecutive neighbours on one row.
    let slopes: Vec<f32> = body
        .windows(2)
        .filter_map(|pair| {
            let (a, b) = (s[pair[0]], s[pair[1]]);
            let (dx, dy) = (b.cx() - a.cx(), b.cy() - a.cy());
            (dx > 0.2 * h && dx < 4. * h && dy.abs() < 0.7 * h).then_some(dy / dx)
        })
        .collect();
    let slope = if slopes.len() >= 3 {
        median(slopes).unwrap_or(0.).clamp(-0.35, 0.35)
    } else {
        0.
    };

    // 4. Lines: split sorted deskewed centres at large gaps, then refine.
    let deskewed = |i: usize| s[i].cy() - slope * s[i].cx();
    let order = body.clone();
    let order: Vec<usize> = by_key(order.iter().map(|&i| (deskewed(i), i)).collect())
        .into_iter()
        .map(|(_, i)| i)
        .collect();
    let mut groups: Vec<Vec<usize>> = vec![vec![order[0]]];
    for pair in order.windows(2) {
        if deskewed(pair[1]) - deskewed(pair[0]) > 0.6 * h {
            groups.push(Vec::new());
        }
        groups.last_mut().unwrap().push(pair[1]);
    }
    let mut tracks: Vec<Track> = groups.iter().map(|g| fit(g, &s, slope, h)).collect();
    for _ in 0..4 {
        // Move each body stroke to its nearest track, then refit.
        let mut next: Vec<Vec<usize>> = vec![Vec::new(); tracks.len()];
        for &i in &body {
            let k = (0..tracks.len())
                .min_by(|&a, &b| {
                    let d = |t: Track| (s[i].cy() - t.at(s[i].cx())).abs();
                    d(tracks[a]).total_cmp(&d(tracks[b]))
                })
                .unwrap();
            next[k].push(i);
        }
        next.retain(|g| !g.is_empty());
        let mut fitted: Vec<Option<(Track, Vec<usize>)>> = next
            .into_iter()
            .map(|g| Some((fit(&g, &s, slope, h), g)))
            .collect();
        // Merge neighbours whose tracks are closer than a body height where
        // both have ink, e.g. one line split by a drifting baseline.
        let mid = |g: &[usize]| g.iter().map(|&i| s[i].cx()).sum::<f32>() / g.len() as f32;
        let keys = fitted
            .iter()
            .enumerate()
            .map(|(k, f)| {
                let (track, group) = f.as_ref().unwrap();
                (track.at(mid(group)), k)
            })
            .collect();
        let mut merged: Vec<(Track, Vec<usize>)> = Vec::new();
        for (_, k) in by_key(keys) {
            let (track, group) = fitted[k].take().unwrap();
            if let Some((last, members)) = merged.last_mut() {
                let x = (mid(members) + mid(&group)) / 2.;
                if (track.at(x) - last.at(x)).abs() < 0.75 * h {
                    members.extend(group);
                    *last = fit(members, &s, slope, h);
                    continue;
                }
            }
            merged.push((track, group));
        }
        tracks = merged.iter().map(|(t, _)| *t).collect();
        groups = merged.into_iter().map(|(_, g)| g).collect();
    }

    // Pieces of one line side by side (a long descender, a steep drift):
    // little horizontal overlap and tracks that meet where they join.
    loop {
        let span = |g: &[usize]| {
            g.iter().fold((f32::MAX, f32::MIN), |(lo, hi), &i| {
                (lo.min(s[i].x0), hi.max(s[i].x1))
            })
        };
        let mut best: Option<(f32, usize, usize)> = None;
        for p in 0..groups.len() {
            for q in p + 1..groups.len() {
                let ((a0, a1), (b0, b1)) = (span(&groups[p]), span(&groups[q]));
                let overlap = (a1.min(b1) - a0.max(b0)).max(0.);
                let narrower = (a1 - a0).min(b1 - b0).max(1e-6);
                if overlap > 0.25 * narrower {
                    continue;
                }
                let join = if a1 <= b0 {
                    (a1 + b0) / 2.
                } else {
                    (b1 + a0) / 2.
                };
                let gap = (b0 - a1).max(a0 - b1).max(0.);
                let distance = (tracks[p].at(join) - tracks[q].at(join)).abs();
                if gap < 3. * h && distance < h && best.is_none_or(|(d, _, _)| distance < d) {
                    best = Some((distance, p, q));
                }
            }
        }
        let Some((_, p, q)) = best else { break };
        let moved = groups.remove(q);
        tracks.remove(q);
        groups[p].extend(moved);
        groups[p] = by_key(groups[p].iter().map(|&i| (i as f32, i)).collect())
            .into_iter()
            .map(|(_, i)| i)
            .collect();
        tracks[p] = fit(&groups[p], &s, slope, h);
    }

    // A "line" with far less ink than the others is a stray stroke (a
    // capital's flourish, a large accent, a cedilla): its strokes become
    // marks and join a line below.
    let mut marks = marks;
    if groups.len() > 1 {
        let ink_of = |g: &[usize]| g.iter().map(|&i| s[i].length).sum::<f32>();
        let typical = median(groups.iter().map(|g| ink_of(g)).collect()).unwrap_or(0.);
        let (kept, stray): (Vec<_>, Vec<_>) = groups
            .into_iter()
            .zip(tracks)
            .partition(|(g, _)| ink_of(g) >= 0.2 * typical);
        for (g, _) in &stray {
            marks.extend(g.iter().copied());
            body.retain(|i| !g.contains(i));
        }
        marks = by_key(marks.iter().map(|&i| (i as f32, i)).collect())
            .into_iter()
            .map(|(_, i)| i)
            .collect();
        (groups, tracks) = kept.into_iter().unzip();
    }

    // 5. Marks: nearest body stroke below or above, by horizontal overlap.
    let line_of: Vec<Option<usize>> = {
        let mut line_of = vec![None; s.len()];
        for (k, g) in groups.iter().enumerate() {
            for &i in g {
                line_of[i] = Some(k);
            }
        }
        line_of
    };
    let mut assigned = line_of.clone();
    for &m in &marks {
        let a = s[m];
        let previous = (0..m).rev().find_map(|j| line_of[j]);
        let mut best: Option<(f32, usize)> = None;
        for &i in &body {
            let b = s[i];
            let reach = 0.3 * h;
            let overlap = a.x1 >= b.x0 - reach && a.x0 <= b.x1 + reach;
            if !overlap {
                continue;
            }
            // A mark above its host (dots, accents, bars) is the usual case;
            // one below (cedilla, comma) costs more.
            let distance = if a.cy() <= b.cy() {
                (b.y0 - a.y1).max(0.)
            } else {
                1.5 * (a.y0 - b.y1).max(0.)
            };
            let mut score = distance + 0.05 * (a.cx() - b.cx()).abs();
            if previous == line_of[i] {
                score *= 0.8;
            }
            if best.is_none_or(|(d, _)| score < d) {
                best = Some((score, line_of[i].unwrap()));
            }
        }
        // Nothing overlaps: the nearest track.
        let k = best.map(|(_, k)| k).unwrap_or_else(|| {
            (0..tracks.len())
                .min_by(|&x, &y| {
                    let d = |t: Track| (a.cy() - t.at(a.cx())).abs();
                    d(tracks[x]).total_cmp(&d(tracks[y]))
                })
                .unwrap()
        });
        assigned[m] = Some(k);
    }

    let centre = {
        let (x0, x1) = present.iter().fold((f32::MAX, f32::MIN), |(lo, hi), &i| {
            (lo.min(s[i].x0), hi.max(s[i].x1))
        });
        (x0 + x1) / 2.
    };
    let lines: Vec<(f32, Line)> = tracks
        .iter()
        .enumerate()
        .map(|(k, track)| {
            let strokes: Vec<u32> = (0..s.len())
                .filter(|&i| assigned[i] == Some(k))
                .map(|i| i as u32)
                .collect();
            let bbox = strokes.iter().fold(
                [f32::MAX, f32::MAX, f32::MIN, f32::MIN],
                |[x0, y0, x1, y1], &i| {
                    let b = s[i as usize];
                    [x0.min(b.x0), y0.min(b.y0), x1.max(b.x1), y1.max(b.y1)]
                },
            );
            (
                track.at(centre),
                Line {
                    strokes,
                    bbox,
                    slope: track.b,
                },
            )
        })
        .filter(|(_, line)| !line.strokes.is_empty())
        .collect();
    let keys = lines
        .iter()
        .enumerate()
        .map(|(k, (key, _))| (*key, k))
        .collect();
    let mut lines: Vec<Option<Line>> = lines.into_iter().map(|(_, line)| Some(line)).collect();
    by_key(keys)
        .into_iter()
        .map(|(_, k)| lines[k].take().unwrap())
        .collect()
}

/// The lines of a page and one reading per line, in line order. Every span
/// of a reading indexes the page's strokes.
#[derive(Clone, Debug, PartialEq)]
pub struct MultilineRecognition {
    pub lines: Vec<Line>,
    pub results: Vec<Recognition>,
}

impl MultilineRecognition {
    /// The best reading of each line, joined with `\n`.
    pub fn text(&self) -> String {
        self.results
            .iter()
            .map(|r| r.candidates.first().map_or("", |c| c.text.as_str()))
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// The ink of one line, its strokes in capture order.
pub fn line_ink(ink: &Ink, line: &Line) -> Ink {
    Ink {
        strokes: line
            .strokes
            .iter()
            .map(|&i| ink.strokes[i as usize].clone())
            .collect(),
    }
}

/// Segment `ink` into lines and read each with `read`, which receives the
/// line's own ink. The readings are mapped back to page stroke ordinals.
pub fn recognize_lines(
    ink: &Ink,
    mut read: impl FnMut(&Ink) -> Result<Recognition, Error>,
) -> Result<MultilineRecognition, Error> {
    let lines = segment_lines(ink);
    let mut results = Vec::with_capacity(lines.len());
    for line in &lines {
        let local = line_ink(ink, line);
        let result = read(&local)?;
        results.push(crate::page::project(result, &local, &line.strokes, ink)?);
    }
    Ok(MultilineRecognition { lines, results })
}

/// [`recognize_lines`] with a model and its options.
pub fn recognize_multiline(
    model: &dyn Recognizer,
    ink: &Ink,
    options: &Options,
) -> Result<MultilineRecognition, Error> {
    recognize_lines(ink, |local| model.recognize(local, options))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Point, Stroke};

    // A word-like zigzag stroke of `width` at baseline y, x-height 1.
    fn word(x: f32, y: f32, width: f32) -> Stroke {
        let points = (0..=20)
            .map(|k| {
                let t = k as f32 / 20.;
                Point::new(x + t * width, y - if k % 2 == 0 { 0. } else { 1. })
            })
            .collect();
        Stroke { points }
    }
    fn dot(x: f32, y: f32) -> Stroke {
        Stroke {
            points: vec![Point::new(x, y), Point::new(x + 0.1, y + 0.1)],
        }
    }
    fn strokes(lines: &[Line]) -> Vec<Vec<u32>> {
        lines.iter().map(|l| l.strokes.clone()).collect()
    }

    #[test]
    fn three_lines_with_late_dots_and_a_slope() {
        let slope = 0.08;
        let mut ink = Ink::default();
        for row in 0..3 {
            let y = 3. * row as f32;
            for k in 0..3 {
                let x = 4. * k as f32;
                ink.strokes.push(word(x, y + slope * x, 3.));
            }
        }
        // Dots of line 1 written after line 2, above their words; one dot
        // of line 2 at the very end.
        ink.strokes.push(dot(1., 3. - 1.5 + slope));
        ink.strokes.push(dot(5., 3. - 1.5 + slope * 5.));
        ink.strokes.push(dot(9., 6. - 1.5 + slope * 9.));
        let lines = segment_lines(&ink);
        assert_eq!(
            strokes(&lines),
            [vec![0, 1, 2], vec![3, 4, 5, 9, 10], vec![6, 7, 8, 11]]
        );
        assert!(
            lines.iter().all(|l| (l.slope - slope).abs() < 0.03),
            "{lines:?}"
        );
        assert!(lines[0].bbox[1] < lines[1].bbox[1]);
    }

    #[test]
    fn one_line_and_empty_ink() {
        let mut ink = Ink::default();
        ink.strokes.push(word(0., 0., 3.));
        ink.strokes.push(Stroke::default());
        ink.strokes.push(dot(1., -1.6));
        ink.strokes.push(word(4., 0.2, 3.));
        assert_eq!(strokes(&segment_lines(&ink)), [vec![0, 2, 3]]);
        assert!(segment_lines(&Ink::default()).is_empty());
    }

    #[test]
    fn drifting_lines_stay_whole() {
        // Each line climbs by half a body height per word, but lines are
        // three body heights apart.
        let mut ink = Ink::default();
        for row in 0..2 {
            for k in 0..5 {
                let x = 4. * k as f32;
                ink.strokes.push(word(x, 3. * row as f32 - 0.12 * x, 3.));
            }
        }
        assert_eq!(
            strokes(&segment_lines(&ink)),
            [vec![0, 1, 2, 3, 4], vec![5, 6, 7, 8, 9]]
        );
    }
}
