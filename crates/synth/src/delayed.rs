//! M2.9 augmentations for real delayed strokes and letter shapes: the top
//! bar of 5 written after its body, separate marks (accents, cedilla,
//! diaeresis, dots, t bars, the crossbar of 7, the crossing of 4, the
//! second stroke of x) moved, rotated and resized, and school letter forms
//! drawn per sample (loops or none, short loops, script r, eyelets on v
//! and w, broken e, print capitals).
//!
//! Decisions come from a generator seeded from the sample's augmentation
//! seed with its own salt, so the M2.8 `[robustness]` draws and every other
//! draw stay unchanged: a corpus with `[delayed]` is a paired twin of the
//! same corpus without it. Nothing relabels a point, and every scalar keeps
//! its points, so the engine's truth spans stay valid. Distances are in
//! engine x-heights (about 0.42 engine units).
use crate::config::Bounds;
use fastrand::Rng;
use inkcommons_cursive::{
    EForm, FrenchHand, LeadIn, PenPoint, RForm, SForm, SchoolFeatures, SchoolProportions, ZForm,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

const SALT: u64 = 0x6d32_395f_6465_6c61; // "m29_dela"
/// Engine x-height, in engine units.
const X_HEIGHT: f64 = 0.42;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Delayed {
    /// Per 5: write the body first and the top bar as a later stroke.
    pub five_bar: f64,
    /// Given a separate bar: draw it left to right, against the engine.
    pub five_bar_reverse: f64,
    /// Per sample: move, rotate and resize every separate mark.
    pub marks: f64,
    /// Mark offset, in x-heights.
    pub mark_shift_x: Bounds,
    pub mark_shift_y: Bounds,
    /// Rotation about the mark's centre. Bounds stay well inside ±45° so
    /// an acute accent never becomes a grave one.
    pub mark_angle_deg: Bounds,
    pub mark_scale: Bounds,
    /// Marks wider or taller than this many x-heights (bars, crossings, the
    /// second stroke of x) move and turn by a quarter of the drawn amount.
    pub large_mark: f64,
    /// Per sample: school letter forms instead of the hand's own.
    pub shapes: f64,
    /// Height of b, f, h, k and l with school forms, in x-heights. The
    /// freehand engine draws about 2.5.
    pub upper_height: Bounds,
}

impl Delayed {
    pub fn validate(&self) -> Result<(), String> {
        for (key, p) in [
            ("five_bar", self.five_bar),
            ("five_bar_reverse", self.five_bar_reverse),
            ("marks", self.marks),
            ("shapes", self.shapes),
        ] {
            if !(0.0..=1.0).contains(&p) {
                return Err(format!("delayed {key}: expected a probability in [0, 1]"));
            }
        }
        for (key, [lo, hi], allowed) in [
            ("mark_shift_x", self.mark_shift_x, -1.0..=1.0),
            ("mark_shift_y", self.mark_shift_y, -1.0..=1.0),
            ("mark_angle_deg", self.mark_angle_deg, -40.0..=40.0),
            ("mark_scale", self.mark_scale, 0.3..=3.0),
            ("upper_height", self.upper_height, 1.0..=5.0),
        ] {
            if lo > hi || !allowed.contains(&lo) || !allowed.contains(&hi) {
                return Err(format!(
                    "delayed {key}: expected ordered bounds within {allowed:?}"
                ));
            }
        }
        if !(0.0..=5.0).contains(&self.large_mark) {
            return Err("delayed large_mark: expected 0 to 5 x-heights".into());
        }
        Ok(())
    }

    pub fn plan(&self, seed: u64) -> Plan {
        let mut rng = Rng::with_seed(seed ^ SALT);
        let marks = rng.f64() < self.marks;
        let shapes = rng.f64() < self.shapes;
        let features = shapes.then(|| school_shapes(self, &mut rng));
        Plan {
            marks,
            features,
            fives: Vec::new(),
            moved: 0,
            rng,
        }
    }
}

fn draw([lo, hi]: Bounds, rng: &mut Rng) -> f64 {
    lo + rng.f64() * (hi - lo)
}

/// School letter forms drawn at random from the engine's options. Each
/// choice is one the engine documents for French school hands.
pub fn school_shapes(d: &Delayed, rng: &mut Rng) -> SchoolFeatures {
    let bases = [
        FrenchHand::Ecole,
        FrenchHand::Anglaise1900,
        FrenchHand::Traditionnelle,
        FrenchHand::Eduscol2013A,
        FrenchHand::Eduscol2013B,
    ];
    let base = bases[rng.usize(..bases.len())].school_features().unwrap();
    let pick = |rng: &mut Rng, p: f64| rng.f64() < p;
    let upper_loops = pick(rng, 0.8);
    let proportions = pick(rng, 0.7).then(|| SchoolProportions {
        upper_height: draw(d.upper_height, rng),
        lower_depth: 1.25 + rng.f64() * 1.0,
        t_height: 1.5 + rng.f64() * 0.6,
        d_height: 1.8 + rng.f64() * 0.8,
    });
    SchoolFeatures {
        lead_in: [LeadIn::Baseline, LeadIn::MidHeight, LeadIn::None][rng.usize(..3)],
        mid_height_joins: pick(rng, 0.3),
        eyelets: pick(rng, 0.5),
        upper_loops,
        broken_upper_loops: upper_loops && pick(rng, 0.3),
        lower_loops: pick(rng, 0.7),
        e_form: if pick(rng, 0.7) {
            EForm::Looped
        } else {
            EForm::Broken
        },
        r_form: if pick(rng, 0.6) {
            RForm::Cursive
        } else {
            RForm::Script
        },
        s_form: [
            SForm::Closed,
            SForm::DropFinalExit,
            SForm::Open,
            SForm::Script,
        ][rng.usize(..4)],
        z_form: if pick(rng, 0.6) {
            ZForm::Looped
        } else {
            ZForm::Script
        },
        lift_before_rounds: pick(rng, 0.5),
        marks_after_word: pick(rng, 0.5),
        print_capitals: pick(rng, 0.3),
        slant: -0.05 + rng.f64() * 0.2,
        proportions: proportions.or(base.proportions),
        ..base
    }
}

/// A 5 split into a body and a later bar.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Five {
    pub letter: u32,
    pub reversed: bool,
}

pub struct Plan {
    pub marks: bool,
    pub features: Option<SchoolFeatures>,
    pub fives: Vec<Five>,
    /// Marks moved.
    pub moved: usize,
    rng: Rng,
}

impl Plan {
    pub fn variants(&self) -> Vec<&'static str> {
        let mut out = Vec::new();
        if !self.fives.is_empty() {
            out.push("five-bar");
        }
        if self.moved > 0 {
            out.push("marks");
        }
        if self.features.is_some() {
            out.push("shapes");
        }
        out
    }

    pub fn record(&self) -> Value {
        json!({
            "variants": self.variants(), "fives": self.fives, "marks": self.marks,
            "moved": self.moved, "shapes": self.features.map(|f| format!("{f:?}")),
        })
    }

    /// Split bars of 5, then move the marks, on fresh engine points.
    pub fn apply(&mut self, text: &str, points: Vec<PenPoint>, d: &Delayed) -> Vec<PenPoint> {
        let chars: Vec<char> = text.chars().collect();
        let mut points = points;
        let fives: Vec<u32> = chars
            .iter()
            .enumerate()
            .filter(|(_, &c)| c == '5')
            .map(|(i, _)| i as u32)
            .collect();
        for letter in fives {
            // Draw for every 5 so one decision does not shift the others.
            let (split, reversed) = (
                self.rng.f64() < d.five_bar,
                self.rng.f64() < d.five_bar_reverse,
            );
            if split {
                if let Some(p) = split_five(&points, letter, reversed) {
                    points = p;
                    self.fives.push(Five { letter, reversed });
                }
            }
        }
        if self.marks {
            let (p, moved) = move_marks(points, d, &mut self.rng);
            points = p;
            self.moved = moved;
        }
        points
    }
}

fn stroke_end(points: &[PenPoint], mut i: usize) -> usize {
    i += 1;
    while i < points.len() && points[i].pen_down != 0 {
        i += 1;
    }
    i
}

/// Write the 5 at `letter` body first, then its top bar as a new stroke.
/// The engine draws the bar first, right to left, and turns down into the
/// stem at a corner. Returns `None` if the 5 is not one such stroke.
pub fn split_five(points: &[PenPoint], letter: u32, reversed: bool) -> Option<Vec<PenPoint>> {
    let start = points.iter().position(|p| p.letter == letter)?;
    let end = start
        + points[start..]
            .iter()
            .take_while(|p| p.letter == letter)
            .count();
    if points[start + 1..end].iter().any(|p| p.pen_down == 0) || end - start < 6 {
        return None;
    }
    // Bar direction from its first points, corner where the path turns
    // more than 50° away from it.
    let a = &points[start];
    let b = &points[start + 2];
    let (bx, by) = (b.x - a.x, b.y - a.y);
    let lb = bx.hypot(by);
    if lb == 0.0 {
        return None;
    }
    let corner = (start + 2..end - 2).find(|&i| {
        let (p, q) = (&points[i], &points[i + 1]);
        let (vx, vy) = (q.x - p.x, q.y - p.y);
        let lv = vx.hypot(vy);
        lv > 0.0 && (vx * bx + vy * by) / (lv * lb) < 0.64
    })?;
    let mut bar: Vec<PenPoint> = points[start..=corner].to_vec();
    let mut body: Vec<PenPoint> = points[corner..end].to_vec();
    if bar.len() < 2 || body.len() < 3 {
        return None;
    }
    // The body starts when the bar did, at its own pace; it keeps the 5's
    // first pen state, so a 5 joined from the previous letter stays joined.
    let shift = bar[0].time_ms - body[0].time_ms;
    for p in &mut body {
        p.time_ms += shift;
    }
    body[0].pen_down = points[start].pen_down;
    // The bar follows after a pause, with its own duration, so it ends one
    // pause after the original 5 and later points move by that pause.
    let pause = 120.0;
    let body_end = body.last()?.time_ms;
    let t0 = bar[0].time_ms;
    let t1 = bar.last()?.time_ms;
    for p in &mut bar {
        p.time_ms = if reversed {
            t1 - p.time_ms
        } else {
            p.time_ms - t0
        };
    }
    if reversed {
        bar.reverse();
    }
    for p in &mut bar {
        p.time_ms += body_end + pause;
    }
    bar[0].pen_down = 0;
    for p in &mut bar[1..] {
        p.pen_down = 1;
    }
    let mut out = Vec::with_capacity(points.len() + 1);
    out.extend_from_slice(&points[..start]);
    out.extend(body);
    out.extend(bar);
    let mut rest: Vec<PenPoint> = points[end..].to_vec();
    if let Some(first) = rest.first_mut() {
        // A stroke that ran on past the 5 resumes as a new stroke.
        first.pen_down = 0;
    }
    for p in &mut rest {
        p.time_ms += pause;
    }
    out.extend(rest);
    Some(out)
}

/// A separate mark: a stroke whose points all belong to one scalar that
/// already has ink in an earlier stroke. The same rule as the evaluation's
/// truth marks.
pub fn mark_strokes(points: &[PenPoint]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut s = 0;
    while s < points.len() {
        let e = stroke_end(points, s);
        let letter = points[s].letter;
        if points[s..e].iter().all(|p| p.letter == letter)
            && points[..s].iter().any(|p| p.letter == letter)
        {
            out.push((s, e));
        }
        s = e;
    }
    out
}

/// Move, rotate and resize every separate mark about its centre.
pub fn move_marks(mut points: Vec<PenPoint>, d: &Delayed, rng: &mut Rng) -> (Vec<PenPoint>, usize) {
    let marks = mark_strokes(&points);
    for &(s, e) in &marks {
        let n = (e - s) as f64;
        let (cx, cy) = points[s..e]
            .iter()
            .fold((0.0, 0.0), |a, p| (a.0 + p.x / n, a.1 + p.y / n));
        let (mut x0, mut x1, mut y0, mut y1) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
        for p in &points[s..e] {
            x0 = x0.min(p.x);
            x1 = x1.max(p.x);
            y0 = y0.min(p.y);
            y1 = y1.max(p.y);
        }
        let large = (x1 - x0).max(y1 - y0) > d.large_mark * X_HEIGHT;
        let k = if large { 0.25 } else { 1.0 };
        let dx = k * draw(d.mark_shift_x, rng) * X_HEIGHT;
        let dy = k * draw(d.mark_shift_y, rng) * X_HEIGHT;
        let angle = (k * draw(d.mark_angle_deg, rng)).to_radians();
        let scale = if large { 1.0 } else { draw(d.mark_scale, rng) };
        let (sin, cos) = angle.sin_cos();
        for p in &mut points[s..e] {
            let (x, y) = ((p.x - cx) * scale, (p.y - cy) * scale);
            p.x = cx + x * cos - y * sin + dx;
            p.y = cy + x * sin + y * cos + dy;
        }
    }
    let moved = marks.len();
    (points, moved)
}

#[cfg(test)]
mod tests {
    use super::*;
    use inkcommons_cursive::{layout_french_hand, layout_school_with_options, FrenchStyle};
    use std::collections::BTreeSet;

    fn config() -> Delayed {
        Delayed {
            five_bar: 1.0,
            five_bar_reverse: 0.5,
            marks: 1.0,
            mark_shift_x: [-0.25, 0.25],
            mark_shift_y: [-0.2, 0.3],
            mark_angle_deg: [-25.0, 25.0],
            mark_scale: [0.6, 1.5],
            large_mark: 0.6,
            shapes: 1.0,
            upper_height: [1.5, 2.5],
        }
    }

    fn layout(text: &str) -> Vec<PenPoint> {
        let hand = FrenchHand::Connected;
        layout_french_hand(text, 3, &hand.pen(), &FrenchStyle::default(), hand).unwrap()
    }

    fn strokes(points: &[PenPoint]) -> usize {
        points.iter().filter(|p| p.pen_down == 0).count()
    }

    fn letters(points: &[PenPoint]) -> BTreeSet<u32> {
        points.iter().map(|p| p.letter).collect()
    }

    #[test]
    fn five_bar_becomes_a_later_mark_of_its_five() {
        let points = layout("2 5 7");
        for reversed in [false, true] {
            let out = split_five(&points, 2, reversed).expect("engine 5 has a bar and a corner");
            assert_eq!(letters(&out), letters(&points));
            assert_eq!(strokes(&out), strokes(&points) + 1);
            // The bar is a truth mark of the 5, right after its body.
            let marks = mark_strokes(&out);
            let five: Vec<_> = marks.iter().filter(|&&(s, _)| out[s].letter == 2).collect();
            assert_eq!(five.len(), 1);
            let (s, e) = *five[0];
            assert!(out[e..].iter().all(|p| p.letter != 2));
            assert!(out[s - 1].letter == 2);
            assert!(out.windows(2).all(|w| w[0].time_ms <= w[1].time_ms));
        }
        // Only 5s are split.
        let d = Delayed {
            marks: 0.0,
            shapes: 0.0,
            ..config()
        };
        let mut plan = d.plan(3);
        let other = layout("2 7");
        assert_eq!(plan.apply("2 7", other.clone(), &d), other);
        let mut plan = d.plan(3);
        plan.apply("2 5 7", points.clone(), &d);
        assert_eq!(plan.fives.len(), 1);
    }

    #[test]
    fn marks_move_but_keep_their_scalar_and_count() {
        let points = layout("déjà tâche");
        let before = mark_strokes(&points);
        assert!(!before.is_empty());
        let mut rng = Rng::with_seed(4);
        let (out, moved) = move_marks(points.clone(), &config(), &mut rng);
        assert_eq!(moved, before.len());
        assert_eq!(mark_strokes(&out), before);
        assert_eq!(letters(&out), letters(&points));
        assert_ne!(out, points);
        // Bodies are untouched.
        let marked: BTreeSet<usize> = before.iter().flat_map(|&(s, e)| s..e).collect();
        for (i, (p, q)) in points.iter().zip(&out).enumerate() {
            if !marked.contains(&i) {
                assert_eq!(p, q);
            }
        }
    }

    #[test]
    fn plans_are_seeded_and_zero_probabilities_change_nothing() {
        let d = config();
        let (a, b) = (d.plan(11), d.plan(11));
        assert_eq!(a.features, b.features);
        let none = Delayed {
            five_bar: 0.0,
            marks: 0.0,
            shapes: 0.0,
            ..config()
        };
        let mut plan = none.plan(11);
        let points = layout("été 5");
        assert_eq!(plan.apply("été 5", points.clone(), &none), points);
        assert!(plan.variants().is_empty());
        assert!(plan.features.is_none());
    }

    #[test]
    fn school_shapes_draw_the_register() {
        let d = config();
        let text = "Élève aiguille wagon garçon nævus cœur 2026";
        for seed in 0..12 {
            let mut rng = Rng::with_seed(seed);
            let features = school_shapes(&d, &mut rng);
            let pen = FrenchHand::Ecole.pen();
            let points =
                layout_school_with_options(text, seed, &pen, &FrenchStyle::default(), &features)
                    .unwrap();
            assert_eq!(
                letters(&points).len(),
                text.chars().filter(|c| *c != ' ').count()
            );
        }
    }

    #[test]
    fn validate_rejects_bad_bounds() {
        let mut d = config();
        assert!(d.validate().is_ok());
        d.mark_angle_deg = [-60.0, 0.0];
        assert!(d.validate().is_err());
        d = config();
        d.shapes = 2.0;
        assert!(d.validate().is_err());
    }
}
