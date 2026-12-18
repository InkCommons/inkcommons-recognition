//! M2.8 robustness augmentations for everyday ink: a capital first letter,
//! print-like letters, pen lifts inside words and mouse-like capture.
//!
//! Every decision comes from one generator seeded from the sample's
//! augmentation seed, so a corpus whose probabilities are all zero is the
//! same ink as one without `[robustness]`, and a robust corpus is a paired
//! twin of the plain corpus with the same seeds: same prompts, hands,
//! writers and engine seeds. Augmentations never relabel a point, and every
//! scalar keeps at least one point, so every truth span stays valid.
use crate::config::Bounds;
use fastrand::Rng;
use inkcommons_cursive::{FrenchHand, LeadIn, PenPoint, SchoolFeatures};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeSet;

/// Base letters after which print-like writing ends the stroke: all of them.
/// Accented letters follow their base letter in the engine.
const PRINT_LETTERS: &str = "abcdefghijklmnopqrstuvwxyzœæ";
const SALT: u64 = 0x6d32_385f_726f_6275; // "m28_robu"

/// Probabilities are independent per sample; bounds are uniform draws.
/// Lift distances are in engine units (x-height about 0.42), mouse
/// distances in output units (engine units times the writer size).
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Robustness {
    /// Write the first letter as a capital, when the register has it, and
    /// lift the pen after it.
    pub capital: f64,
    /// Print-like letters: the engine's unjoined script forms.
    pub print: f64,
    /// Lift the pen inside words.
    pub lifts: f64,
    /// Share of joined letter boundaries that get a lift, given `lifts`.
    pub lift_rate: Bounds,
    /// Probability that a cut moves off the boundary, into the join.
    pub mid_join: f64,
    /// Arc length removed around the cut. Zero keeps every point.
    pub cut: Bounds,
    /// Offset of the restarted stroke: positive x leaves a gap, negative
    /// x overlaps the previous stroke.
    pub shift_x: Bounds,
    pub shift_y: Bounds,
    /// Pen-up time before the restart. The tablet clock re-times hovers.
    pub pause_ms: Bounds,
    /// Mouse-like capture.
    pub mouse: f64,
    /// Time factor: a mouse writes slower than a pen.
    pub mouse_slow: Bounds,
    /// Uneven event intervals, drawn per event.
    pub mouse_interval_ms: Bounds,
    /// Amplitude of smooth hand tremor.
    pub mouse_jitter: Bounds,
    /// Pixel grid the pointer positions snap to.
    pub mouse_grid: Bounds,
    /// Overshoot at sharp corners, along the incoming direction.
    pub mouse_overshoot: Bounds,
    /// Constant pressure of a pressed mouse button (pointer events give 0.5).
    pub mouse_pressure: f64,
}

impl Robustness {
    pub fn validate(&self) -> Result<(), String> {
        for (key, p) in [
            ("capital", self.capital),
            ("print", self.print),
            ("lifts", self.lifts),
            ("mid_join", self.mid_join),
            ("mouse", self.mouse),
            ("mouse_pressure", self.mouse_pressure),
        ] {
            if !(0.0..=1.0).contains(&p) {
                return Err(format!(
                    "robustness {key}: expected a probability in [0, 1]"
                ));
            }
        }
        for (key, [lo, hi], allowed) in [
            ("lift_rate", self.lift_rate, 0.0..=1.0),
            ("cut", self.cut, 0.0..=0.5),
            ("shift_x", self.shift_x, -0.2..=0.2),
            ("shift_y", self.shift_y, -0.2..=0.2),
            ("pause_ms", self.pause_ms, 0.0..=5000.0),
            ("mouse_slow", self.mouse_slow, 1.0..=10.0),
            ("mouse_interval_ms", self.mouse_interval_ms, 1.0..=200.0),
            ("mouse_jitter", self.mouse_jitter, 0.0..=0.1),
            ("mouse_grid", self.mouse_grid, 0.0..=0.1),
            ("mouse_overshoot", self.mouse_overshoot, 0.0..=0.2),
        ] {
            if lo > hi || !allowed.contains(&lo) || !allowed.contains(&hi) {
                return Err(format!(
                    "robustness {key}: expected ordered bounds within {allowed:?}"
                ));
            }
        }
        Ok(())
    }

    /// Decide everything that does not depend on the ink, in a fixed order.
    pub fn plan(&self, seed: u64) -> Plan {
        let mut rng = Rng::with_seed(seed ^ SALT);
        let capital = rng.f64() < self.capital;
        let print = rng.f64() < self.print;
        let lifts = rng.f64() < self.lifts;
        let lift_rate = draw(self.lift_rate, &mut rng);
        let mouse = rng.f64() < self.mouse;
        let mouse = mouse.then(|| Mouse {
            slow: draw(self.mouse_slow, &mut rng),
            interval_ms: self.mouse_interval_ms,
            jitter: draw(self.mouse_jitter, &mut rng),
            grid: draw(self.mouse_grid, &mut rng),
            overshoot: draw(self.mouse_overshoot, &mut rng),
            pressure: self.mouse_pressure,
        });
        Plan {
            capital,
            print,
            lift_rate: lifts.then_some(lift_rate),
            mouse,
            lifts: Vec::new(),
            rng,
        }
    }
}

fn draw([lo, hi]: Bounds, rng: &mut Rng) -> f64 {
    lo + rng.f64() * (hi - lo)
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Mouse {
    pub slow: f64,
    pub interval_ms: Bounds,
    pub jitter: f64,
    pub grid: f64,
    pub overshoot: f64,
    pub pressure: f64,
}

/// One pen lift inserted inside a word.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Lift {
    /// Scalar index of the letter before the lift.
    pub after: u32,
    /// Points the cut moved off the boundary: negative into the previous
    /// letter's exit, positive into the next letter's entry.
    pub offset: i64,
    /// Removed points and their arc length.
    pub removed: usize,
    pub cut: f64,
    pub shift: [f64; 2],
    pub pause_ms: f64,
}

/// Per-sample decisions, then what was applied.
pub struct Plan {
    pub capital: bool,
    pub print: bool,
    pub lift_rate: Option<f64>,
    pub mouse: Option<Mouse>,
    pub lifts: Vec<Lift>,
    rng: Rng,
}

impl Plan {
    /// Names of the applied augmentations, for the corpus index.
    pub fn variants(&self) -> Vec<&'static str> {
        let mut out = Vec::new();
        if self.capital {
            out.push("capital");
        }
        if self.print {
            out.push("print");
        }
        if !self.lifts.is_empty() {
            out.push("lifts");
        }
        if self.mouse.is_some() {
            out.push("mouse");
        }
        out
    }

    /// Provenance recorded in the sample's source annotation.
    pub fn record(&self, seed: u64) -> Value {
        json!({
            "seed": seed, "variants": self.variants(), "capital": self.capital,
            "print": self.print, "lift_rate": self.lift_rate, "lifts": self.lifts,
            "mouse": self.mouse,
        })
    }

    /// Capitalise the first scalar if the plan asks for it and the
    /// register already contains the capital. Updates `capital`.
    pub fn text(&mut self, text: &str, capitals: &BTreeSet<char>) -> String {
        match self.capital.then(|| capitalize(text, capitals)).flatten() {
            Some(t) => t,
            None => {
                self.capital = false;
                text.to_owned()
            }
        }
    }

    /// Pen lifts on fresh engine points: after the capital when there is
    /// one, then at a drawn share of the other joined boundaries.
    pub fn lift(&mut self, points: Vec<PenPoint>, r: &Robustness) -> Vec<PenPoint> {
        let forced = self.capital.then_some(0);
        if self.lift_rate.is_none() && forced.is_none() {
            return points;
        }
        let rate = self.lift_rate.unwrap_or(0.0);
        let (points, lifts) = lift(points, rate, forced, r, &mut self.rng);
        self.lifts = lifts;
        points
    }

    /// Mouse-like capture on resampled, clocked output points.
    pub fn capture(&mut self, points: Vec<PenPoint>) -> Vec<PenPoint> {
        match &self.mouse {
            Some(m) => mouse(points, m, &mut self.rng),
            None => points,
        }
    }
}

/// The first scalar as a capital, if it is a lowercase letter whose single
/// uppercase scalar is in `allowed`. The scalar count never changes.
pub fn capitalize(text: &str, allowed: &BTreeSet<char>) -> Option<String> {
    let mut chars = text.chars();
    let first = chars.next()?;
    if !first.is_lowercase() {
        return None;
    }
    let mut upper = first.to_uppercase();
    let (Some(u), None) = (upper.next(), upper.next()) else {
        return None;
    };
    allowed
        .contains(&u)
        .then(|| std::iter::once(u).chain(chars).collect())
}

/// The engine's unjoined script letters: École 2013 B shapes (no loops,
/// script r, s and z, print capitals) with every join removed.
pub fn print_features() -> SchoolFeatures {
    SchoolFeatures {
        lead_in: LeadIn::None,
        no_join_after: PRINT_LETTERS,
        join_capitals: false,
        lift_before_rounds: false,
        ..FrenchHand::Eduscol2013B.school_features().unwrap()
    }
}

/// Index of the first point of the stroke containing `i`.
fn stroke_start(points: &[PenPoint], mut i: usize) -> usize {
    while i > 0 && points[i].pen_down != 0 {
        i -= 1;
    }
    i
}

/// One past the last point of the stroke containing `i`.
fn stroke_end(points: &[PenPoint], mut i: usize) -> usize {
    i += 1;
    while i < points.len() && points[i].pen_down != 0 {
        i += 1;
    }
    i
}

fn distance(p: &PenPoint, q: &PenPoint) -> f64 {
    (p.x - q.x).hypot(p.y - q.y)
}

/// Insert pen lifts at joined letter boundaries: where the pen goes on
/// from one scalar to a later one inside a stroke. Each lift may move off
/// the boundary into the join, removes a short piece of it, offsets the
/// restarted stroke and pauses. `forced` names a letter after which the
/// pen always lifts, if it is joined to the next one.
pub fn lift(
    mut points: Vec<PenPoint>,
    rate: f64,
    forced: Option<u32>,
    r: &Robustness,
    rng: &mut Rng,
) -> (Vec<PenPoint>, Vec<Lift>) {
    let boundaries: Vec<usize> = (1..points.len())
        .filter(|&b| points[b].pen_down != 0 && points[b - 1].letter < points[b].letter)
        .collect();
    // Draw for every boundary so the choice at one boundary does not
    // depend on the others.
    let chosen: Vec<usize> = boundaries
        .into_iter()
        .filter(|&b| {
            let u = rng.f64();
            Some(points[b - 1].letter) == forced || u < rate
        })
        .collect();
    let mut count = std::collections::BTreeMap::<u32, usize>::new();
    for p in &points {
        *count.entry(p.letter).or_default() += 1;
    }
    let mut lifts = Vec::new();
    // From the end, so earlier indices stay valid and offsets compound in
    // writing order.
    for &b in chosen.iter().rev() {
        let (before, after) = (points[b - 1].letter, points[b].letter);
        let (start, end) = (stroke_start(&points, b), stroke_end(&points, b));
        let prev_run = (start..b)
            .rev()
            .take_while(|&i| points[i].letter == before)
            .count();
        let next_run = (b..end).take_while(|&i| points[i].letter == after).count();
        let mut offset = 0i64;
        if rng.f64() < r.mid_join {
            let lo = -((prev_run as i64 - 1) / 3);
            let hi = (next_run as i64 - 1) / 3;
            offset = rng.i64(lo..=hi);
        }
        // The new stroke starts at `c`; it is never the stroke's first point.
        let c = ((b as i64 + offset) as usize).clamp(start + 1, end - 1);
        let target = draw(r.cut, rng) / 2.0;
        let removable =
            |i: usize, count: &std::collections::BTreeMap<u32, usize>| count[&points[i].letter] > 1;
        // Remove up to half the cut length on each side of `c`.
        let mut left = c; // first removed index on the left
        let mut length = 0.0;
        while left - 1 > start {
            let d = distance(&points[left - 1], &points[left]);
            if length + d > target || !removable(left - 1, &count) {
                break;
            }
            length += d;
            left -= 1;
            *count.get_mut(&points[left].letter).unwrap() -= 1;
        }
        let mut right = c; // first kept index on the right
        let mut right_length = 0.0;
        while right + 1 < end {
            let d = distance(&points[right], &points[right + 1]);
            if right_length + d > target || !removable(right, &count) {
                break;
            }
            right_length += d;
            *count.get_mut(&points[right].letter).unwrap() -= 1;
            right += 1;
        }
        let shift = [draw(r.shift_x, rng), draw(r.shift_y, rng)];
        let pause_ms = draw(r.pause_ms, rng);
        let restart_end = stroke_end(&points, right);
        for (i, p) in points.iter_mut().enumerate().skip(right) {
            // The restarted stroke moves; later strokes move with it unless
            // they return to an earlier letter (a delayed mark).
            if i < restart_end || p.letter > before {
                p.x += shift[0];
                p.y += shift[1];
            }
            p.time_ms += pause_ms;
        }
        points[right].pen_down = 0;
        let removed = (right - c) + (c - left);
        points.drain(left..right);
        lifts.push(Lift {
            after: before,
            offset,
            removed,
            cut: length + right_length,
            shift,
            pause_ms,
        });
    }
    lifts.reverse();
    (points, lifts)
}

/// Mouse-like capture: slower and uneven events, corner overshoot, smooth
/// tremor, a pixel grid and flat pressure. Keeps both ends of every
/// contiguous letter run, so no scalar loses its ink.
pub fn mouse(points: Vec<PenPoint>, m: &Mouse, rng: &mut Rng) -> Vec<PenPoint> {
    let mut out: Vec<PenPoint> = Vec::with_capacity(points.len());
    for run in points.chunk_by(|p, q| q.pen_down != 0 && p.letter == q.letter) {
        let last = run.len() - 1;
        let mut due = run[0].time_ms;
        for (i, p) in run.iter().enumerate() {
            if i == 0 || i == last || p.time_ms * m.slow >= due {
                let mut p = *p;
                p.time_ms *= m.slow;
                due = p.time_ms + draw(m.interval_ms, rng);
                out.push(p);
            }
        }
    }
    let source = out.clone();
    for i in 1..out.len().saturating_sub(1) {
        let (a, b, c) = (&source[i - 1], &source[i], &source[i + 1]);
        if b.pen_down == 0 || c.pen_down == 0 {
            continue;
        }
        let (ux, uy) = (b.x - a.x, b.y - a.y);
        let (vx, vy) = (c.x - b.x, c.y - b.y);
        let (lu, lv) = (ux.hypot(uy), vx.hypot(vy));
        if lu == 0.0 || lv == 0.0 || (ux * vx + uy * vy) / (lu * lv) > 0.5 {
            continue; // turns of less than 60 degrees
        }
        let reach = m.overshoot * (0.5 + 0.5 * rng.f64());
        out[i].x += reach * ux / lu;
        out[i].y += reach * uy / lu;
    }
    let (mut nx, mut ny) = (0.0, 0.0);
    for p in &mut out {
        nx = 0.7 * nx + 0.3 * (2.0 * rng.f64() - 1.0);
        ny = 0.7 * ny + 0.3 * (2.0 * rng.f64() - 1.0);
        p.x += m.jitter * nx;
        p.y += m.jitter * ny;
        if m.grid > 0.0 {
            p.x = (p.x / m.grid).round() * m.grid;
            p.y = (p.y / m.grid).round() * m.grid;
        }
        p.pressure = m.pressure;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use inkcommons_cursive::{layout_french_hand, layout_school_with_options, FrenchStyle};

    fn config() -> Robustness {
        Robustness {
            capital: 1.0,
            print: 0.0,
            lifts: 1.0,
            lift_rate: [1.0, 1.0],
            mid_join: 0.5,
            cut: [0.0, 0.08],
            shift_x: [-0.03, 0.05],
            shift_y: [-0.02, 0.02],
            pause_ms: [100.0, 300.0],
            mouse: 1.0,
            mouse_slow: [1.5, 2.5],
            mouse_interval_ms: [10.0, 40.0],
            mouse_jitter: [0.002, 0.01],
            mouse_grid: [0.004, 0.01],
            mouse_overshoot: [0.0, 0.03],
            mouse_pressure: 0.5,
        }
    }

    fn strokes(points: &[PenPoint]) -> usize {
        points.iter().filter(|p| p.pen_down == 0).count()
    }

    fn letters(points: &[PenPoint]) -> BTreeSet<u32> {
        points.iter().map(|p| p.letter).collect()
    }

    fn layout(text: &str, hand: FrenchHand) -> Vec<PenPoint> {
        layout_french_hand(text, 3, &hand.pen(), &FrenchStyle::default(), hand).unwrap()
    }

    #[test]
    fn capital_only_when_the_register_has_it() {
        let allowed: BTreeSet<char> = "CÉ".chars().collect();
        assert_eq!(
            capitalize("caravane", &allowed).as_deref(),
            Some("Caravane")
        );
        assert_eq!(capitalize("été", &allowed).as_deref(), Some("Été"));
        assert_eq!(capitalize("ville", &allowed), None);
        assert_eq!(capitalize("Vu", &allowed), None);
        assert_eq!(capitalize("ßa", &"S".chars().collect()), None);
    }

    #[test]
    fn lifts_break_joins_and_keep_every_letter() {
        let points = layout("caravane", FrenchHand::Connected);
        let joined = strokes(&points);
        let r = config();
        for seed in 0..20 {
            let mut rng = Rng::with_seed(seed);
            let (out, lifts) = lift(points.clone(), 1.0, None, &r, &mut rng);
            assert_eq!(letters(&out), letters(&points));
            assert_eq!(strokes(&out), joined + lifts.len());
            assert!(!lifts.is_empty());
            assert!(out.windows(2).all(|w| w[0].time_ms <= w[1].time_ms));
            // Same seed, same ink.
            let mut again = Rng::with_seed(seed);
            assert_eq!(lift(points.clone(), 1.0, None, &r, &mut again).0, out);
        }
        // No rate: only the forced boundary after the first letter.
        let mut rng = Rng::with_seed(1);
        let (out, lifts) = lift(points.clone(), 0.0, Some(0), &r, &mut rng);
        assert!(lifts.iter().all(|l| l.after == 0));
        assert!(strokes(&out) <= joined + 1);
        let mut rng = Rng::with_seed(1);
        assert_eq!(lift(points.clone(), 0.0, None, &r, &mut rng).0, points);
    }

    #[test]
    fn print_features_write_each_lowercase_letter_alone() {
        let text = "caravane";
        let pen = FrenchHand::Connected.pen();
        let points =
            layout_school_with_options(text, 3, &pen, &FrenchStyle::default(), &print_features())
                .unwrap();
        assert_eq!(letters(&points).len(), text.chars().count());
        // No stroke runs from one letter into the next.
        assert!(points
            .windows(2)
            .all(|w| w[1].pen_down == 0 || w[0].letter >= w[1].letter));
        assert!(strokes(&points) >= text.chars().count());
    }

    #[test]
    fn mouse_keeps_letters_and_flattens_pressure() {
        let points = layout("canne", FrenchHand::Everyday);
        let mut plan = config().plan(9);
        let m = plan.mouse.clone().unwrap();
        let out = plan.capture(points.clone());
        assert_eq!(letters(&out), letters(&points));
        assert_eq!(strokes(&out), strokes(&points));
        assert!(out.len() < points.len());
        assert!(out.iter().all(|p| p.pressure == 0.5));
        assert!(out.windows(2).all(|w| w[0].time_ms <= w[1].time_ms));
        let last = |p: &[PenPoint]| p.last().unwrap().time_ms;
        assert!((last(&out) - m.slow * last(&points)).abs() < 1e-9);
        let grid = m.grid;
        assert!(out
            .iter()
            .all(|p| ((p.x / grid).round() * grid - p.x).abs() < 1e-12));
    }

    #[test]
    fn plans_are_seeded_and_zero_probabilities_change_nothing() {
        let r = config();
        let (a, b) = (r.plan(5), r.plan(5));
        assert_eq!(
            (a.capital, a.print, a.lift_rate),
            (b.capital, b.print, b.lift_rate)
        );
        assert_eq!(a.mouse, b.mouse);
        let none = Robustness {
            capital: 0.0,
            lifts: 0.0,
            mouse: 0.0,
            ..config()
        };
        let mut plan = none.plan(5);
        let points = layout("caravane", FrenchHand::Connected);
        assert_eq!(plan.text("caravane", &"C".chars().collect()), "caravane");
        let out = plan.lift(points.clone(), &none);
        assert_eq!(plan.capture(out), points);
        assert!(plan.variants().is_empty());
    }

    #[test]
    fn validate_rejects_bad_bounds() {
        let mut r = config();
        assert!(r.validate().is_ok());
        r.cut = [0.1, 0.0];
        assert!(r.validate().is_err());
        r = config();
        r.mouse = 1.5;
        assert!(r.validate().is_err());
    }
}
