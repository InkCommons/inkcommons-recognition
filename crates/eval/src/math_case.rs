//! Letter case confusions of maths readings (M8.16 x case).
//!
//! Reads `latex.tsv` files of `inkrec math-recognize` (`id`, canonical
//! reference LaTeX, canonical first reading) and counts, for every
//! reference letter whose two cases look alike when written (`c`, `k`,
//! `o`, `p`, `s`, `u`, `v`, `w`, `x`, `y`, `z`), how the reading wrote it:
//! the same symbol, the other case, another symbol, or nothing. Tokens are
//! aligned by edit distance (unit costs, ties to substitutions). Each
//! reference letter also gets a context: where it sits in the layout
//! (`baseline`, `exponent`, `subscript`, `fraction`, `root`, or `system` for
//! a `\begin{cases}` formula) and what is next to it on its row (`digit`,
//! `letter` or `other`). Only aggregates are written, never a formula.

use std::collections::BTreeMap;

/// Letters whose lowercase and uppercase forms differ mostly by size.
pub const LOOK_ALIKE: [char; 11] = ['c', 'k', 'o', 'p', 's', 'u', 'v', 'w', 'x', 'y', 'z'];
/// M8.17b: also counted, as `same` when read as `\times` (the times sign).
pub const TIMES: &str = "\\times";

/// How a reference letter was read.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Outcome {
    Same,
    OtherCase,
    Other,
    Missing,
}

/// Counts of [`Outcome`]s.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub same: usize,
    pub other_case: usize,
    pub other: usize,
    pub missing: usize,
}

impl Counts {
    pub fn total(&self) -> usize {
        self.same + self.other_case + self.other + self.missing
    }
    fn add(&mut self, o: Outcome) {
        match o {
            Outcome::Same => self.same += 1,
            Outcome::OtherCase => self.other_case += 1,
            Outcome::Other => self.other += 1,
            Outcome::Missing => self.missing += 1,
        }
    }
}

/// Tallies by `(letter, place, neighbour)` and per formula.
#[derive(Clone, Debug, Default)]
pub struct CaseTally {
    pub letters: BTreeMap<(String, &'static str, &'static str), Counts>,
    pub formulas: usize,
    pub exact: usize,
    /// Formulas whose reading differs from the reference only by the case of
    /// look-alike letters.
    pub case_only: usize,
    /// Formulas whose reading differs from the reference only by `x` read
    /// as `X` or `X` read as `x`.
    pub x_only: usize,
}

fn tokens(latex: &str) -> Vec<&str> {
    latex.split_whitespace().collect()
}

fn swap_case(t: &str) -> Option<String> {
    let mut chars = t.chars();
    let c = chars.next()?;
    if chars.next().is_some() || !LOOK_ALIKE.contains(&c.to_ascii_lowercase()) {
        return None;
    }
    Some(
        if c.is_ascii_lowercase() {
            c.to_ascii_uppercase()
        } else {
            c.to_ascii_lowercase()
        }
        .to_string(),
    )
}

fn is_look_alike(t: &str) -> bool {
    swap_case(t).is_some()
}

/// Layout place and row neighbour of every token, `None` for structure
/// tokens.
fn contexts(t: &[&str]) -> Vec<Option<(&'static str, &'static str)>> {
    let system = t.contains(&"\\begin{cases}");
    // Stack of the kinds of the open groups.
    let mut stack: Vec<&'static str> = Vec::new();
    let mut pending: Vec<&'static str> = Vec::new();
    let mut place = vec![""; t.len()];
    for (i, tok) in t.iter().enumerate() {
        match *tok {
            "^" => pending.push("exponent"),
            "_" => pending.push("subscript"),
            "\\frac" => {
                pending.push("fraction");
                pending.push("fraction");
            }
            "\\sqrt" => pending.push("root"),
            "{" => stack.push(if pending.is_empty() {
                stack.last().copied().unwrap_or("baseline")
            } else {
                pending.remove(0)
            }),
            "}" => {
                stack.pop();
            }
            _ => {}
        }
        place[i] = stack
            .iter()
            .rev()
            .find(|k| **k != "baseline")
            .copied()
            .unwrap_or(if system { "system" } else { "baseline" });
    }
    let structural = |s: &str| matches!(s, "{" | "}" | "^" | "_" | "\\frac" | "\\sqrt");
    let kind = |s: &str| {
        if s.chars().all(|c| c.is_ascii_digit()) {
            "digit"
        } else if s.chars().count() == 1 && s.chars().all(char::is_alphabetic) {
            "letter"
        } else {
            "other"
        }
    };
    (0..t.len())
        .map(|i| {
            if structural(t[i]) {
                return None;
            }
            // Row neighbours: the nearest non-structure tokens of the same
            // group (skipping nested groups), a digit before a letter.
            let walk = |range: &mut dyn Iterator<Item = usize>, open: &str, close: &str| {
                let mut level = 0i64;
                for j in range {
                    if t[j] == open {
                        level += 1;
                    } else if t[j] == close {
                        if level == 0 {
                            return None;
                        }
                        level -= 1;
                    } else if level == 0 && !structural(t[j]) {
                        return Some(j);
                    }
                }
                None
            };
            let left = walk(&mut (0..i).rev(), "}", "{");
            let right = walk(&mut (i + 1..t.len()), "{", "}");
            let near: Vec<&str> = [left, right]
                .into_iter()
                .flatten()
                .map(|j| kind(t[j]))
                .collect();
            let neighbour = if near.contains(&"digit") {
                "digit"
            } else if near.contains(&"letter") {
                "letter"
            } else {
                "other"
            };
            Some((place[i], neighbour))
        })
        .collect()
}

/// Outcome of each reference token, by edit distance alignment.
fn align(r: &[&str], h: &[&str]) -> Vec<Outcome> {
    let (n, m) = (r.len(), h.len());
    let mut d = vec![vec![0usize; m + 1]; n + 1];
    for (i, row) in d.iter_mut().enumerate() {
        row[0] = i;
    }
    d[0] = (0..=m).collect();
    for i in 1..=n {
        for j in 1..=m {
            let sub = d[i - 1][j - 1] + usize::from(r[i - 1] != h[j - 1]);
            d[i][j] = sub.min(d[i - 1][j] + 1).min(d[i][j - 1] + 1);
        }
    }
    let mut out = vec![Outcome::Missing; n];
    let (mut i, mut j) = (n, m);
    while i > 0 {
        if j > 0 && d[i][j] == d[i - 1][j - 1] + usize::from(r[i - 1] != h[j - 1]) {
            out[i - 1] = if r[i - 1] == h[j - 1] {
                Outcome::Same
            } else if swap_case(r[i - 1]).as_deref() == Some(h[j - 1]) {
                Outcome::OtherCase
            } else {
                Outcome::Other
            };
            i -= 1;
            j -= 1;
        } else if d[i][j] == d[i - 1][j] + 1 {
            out[i - 1] = Outcome::Missing;
            i -= 1;
        } else {
            j -= 1;
        }
    }
    out
}

impl CaseTally {
    pub fn add(&mut self, reference: &str, hypothesis: &str) {
        let (r, h) = (tokens(reference), tokens(hypothesis));
        self.formulas += 1;
        if r == h {
            self.exact += 1;
        } else if r.len() == h.len() {
            let fold = |a: &&str, b: &&str, letters: &[char]| {
                a == b
                    || (swap_case(a).as_deref() == Some(*b)
                        && letters.contains(&a.chars().next().unwrap().to_ascii_lowercase()))
            };
            if r.iter().zip(&h).all(|(a, b)| fold(a, b, &LOOK_ALIKE)) {
                self.case_only += 1;
            }
            if r.iter().zip(&h).all(|(a, b)| fold(a, b, &['x'])) {
                self.x_only += 1;
            }
        }
        let outcomes = align(&r, &h);
        for ((tok, ctx), o) in r.iter().zip(contexts(&r)).zip(outcomes) {
            // M8.17b: `\times` too, whose crossed shape a crossed x can take.
            let counted = is_look_alike(tok) || *tok == TIMES;
            if let (true, Some((place, near))) = (counted, ctx) {
                self.letters
                    .entry((tok.to_string(), place, near))
                    .or_default()
                    .add(o);
            }
        }
    }

    /// Sum over the keys accepted by `keep`.
    pub fn sum(&self, keep: impl Fn(&str, &str, &str) -> bool) -> Counts {
        let mut c = Counts::default();
        for ((l, p, n), v) in &self.letters {
            if keep(l, p, n) {
                c.same += v.same;
                c.other_case += v.other_case;
                c.other += v.other;
                c.missing += v.missing;
            }
        }
        c
    }

    /// Aggregate rows: `group`, `letter`, `total`, `same`, `other_case`,
    /// `other`, `missing`.
    pub fn report(&self) -> String {
        let mut out = String::from("group\tletter\ttotal\tsame\tother_case\tother\tmissing\n");
        let mut row = |group: &str, letter: &str, c: Counts| {
            if c.total() > 0 {
                out += &format!(
                    "{group}\t{letter}\t{}\t{}\t{}\t{}\t{}\n",
                    c.total(),
                    c.same,
                    c.other_case,
                    c.other,
                    c.missing
                );
            }
        };
        for letter in ["x", "X"] {
            row("all", letter, self.sum(|l, _, _| l == letter));
            for place in [
                "baseline",
                "system",
                "exponent",
                "subscript",
                "fraction",
                "root",
            ] {
                row(place, letter, self.sum(|l, p, _| l == letter && p == place));
            }
            for near in ["digit", "letter", "other"] {
                row(
                    &format!("next-to-{near}"),
                    letter,
                    self.sum(|l, _, n| l == letter && n == near),
                );
            }
        }
        for c in LOOK_ALIKE.iter().filter(|c| **c != 'x') {
            for letter in [c.to_string(), c.to_ascii_uppercase().to_string()] {
                row("all", &letter, self.sum(|l, _, _| l == letter));
            }
        }
        row("all", TIMES, self.sum(|l, _, _| l == TIMES));
        let lower = self.sum(|l, _, _| l.chars().all(|c| c.is_ascii_lowercase()));
        let upper = self.sum(|l, _, _| l.chars().all(|c| c.is_ascii_uppercase()));
        row("all", "lowercase", lower);
        row("all", "uppercase", upper);
        out += &format!(
            "formulas\t\t{}\t{}\t\t\t\nformulas_case_only\t\t{}\t\t\t\t\nformulas_x_only\t\t{}\t\t\t\t\n",
            self.formulas, self.exact, self.case_only, self.x_only
        );
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outcomes_and_contexts() {
        let mut t = CaseTally::default();
        t.add("x ^ { 2 } + 1", "X ^ { 2 } + 1");
        t.add("2 ^ { x } = y", "2 ^ { X } = y");
        t.add("\\frac { x } { 2 }", "\\frac { x } { 2 }");
        t.add("a x = 1", "a = 1");
        let x = |p: &str, n: &str| t.letters[&("x".to_string(), p, n)];
        assert_eq!(x("baseline", "other").other_case, 1);
        assert_eq!(x("exponent", "other").other_case, 1);
        assert_eq!(x("fraction", "other").same, 1);
        assert_eq!(x("baseline", "letter").missing, 1);
        assert_eq!(t.letters[&("y".to_string(), "baseline", "other")].same, 1);
        assert_eq!((t.formulas, t.exact, t.case_only, t.x_only), (4, 1, 2, 2));
        let report = t.report();
        assert!(report.contains("all\tx\t4\t1\t2\t0\t1\n"), "{report}");
    }

    /// M8.17b: `\times` is counted (kept, or read as another symbol) and
    /// does not change the case-only counts.
    #[test]
    fn times_signs_are_counted_without_changing_case_counts() {
        let mut t = CaseTally::default();
        t.add("2 \\times 3 = 6", "2 \\times 3 = 6");
        t.add("a \\times b = c", "a x b = c");
        t.add("x \\times y", "X \\times y");
        assert_eq!((t.formulas, t.exact, t.case_only, t.x_only), (3, 1, 1, 1));
        let times = t.sum(|l, _, _| l == TIMES);
        assert_eq!((times.total(), times.same, times.other), (3, 2, 1));
        let report = t.report();
        assert!(report.contains("all\t\\times\t3\t2\t0\t1\t0\n"), "{report}");
        assert!(
            report.contains("all\tlowercase\t3\t2\t1\t0\t0\n"),
            "{report}"
        );
    }

    #[test]
    fn digits_win_over_letters_and_systems_are_marked() {
        let ctx = contexts(&tokens("\\begin{cases} x = 1 \\\\ 2 y = 3 \\end{cases}"));
        assert_eq!(ctx[1], Some(("system", "other")));
        assert_eq!(ctx[6], Some(("system", "digit")));
        let ctx = contexts(&tokens("a x 2"));
        assert_eq!(ctx[1], Some(("baseline", "digit")));
        let ctx = contexts(&tokens("x _ { k x }"));
        assert_eq!(ctx[4], Some(("subscript", "letter")));
    }
}
