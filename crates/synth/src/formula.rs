//! Seeded page generators `inksynth-math-1`, `inksynth-math-2` and
//! `inksynth-math-3` (vocabulary v2, templates in `formula/v2.rs`). A page is
//! a short piece of coherent mathematics: an equation solved step by step, a
//! derivative or an integral worked out, related identities, a formula
//! applied to numbers. Grammar 1 computes every value, so each line is true.
//! Grammar 2 (M8.11e) adds templates for integrals with bounds, named
//! functions, Greek letters and capitals in fractions, and never draws a
//! formula of a held-out prompt list. Lines are written in LaTeX here and read
//! with the vocabulary v1 parser. They carry the project's licence and need
//! no external source.

mod logic;
mod v2;

use fastrand::Rng;
use inkcommons_math::{latex, Node, Row, Version};
#[cfg(test)]
use std::collections::BTreeSet;
#[cfg(test)]
use std::sync::OnceLock;

/// Name of grammar 1, recorded in manifests. Change it whenever its
/// templates change; the held-out formula filter is recorded apart
/// (`held_out_formulas`, `heldout::FORMULA_FILTER`).
pub const GRAMMAR: &str = "inksynth-math-1";

/// Name of grammar 2 (M8.11e).
pub const GRAMMAR_2: &str = "inksynth-math-2";

/// Name of grammar 3 (M8.12): grammar 2 and the templates of vocabulary v2.
pub const GRAMMAR_3: &str = "inksynth-math-3";

/// A page grammar: which templates are drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grammar {
    /// `inksynth-math-1`: the first 20 templates, as before.
    One,
    /// `inksynth-math-2`: every template.
    Two,
    /// `inksynth-math-3` (M8.12): every template, with those of vocabulary
    /// v2.
    Three,
    // Every grammar leaves out the formulas of the real prompt lists
    // ([`sample`]); manifests record the filter as `held_out_formulas`.
}

impl Grammar {
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            GRAMMAR => Some(Self::One),
            GRAMMAR_2 => Some(Self::Two),
            GRAMMAR_3 => Some(Self::Three),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::One => GRAMMAR,
            Self::Two => GRAMMAR_2,
            Self::Three => GRAMMAR_3,
        }
    }

    /// The maths vocabulary the grammar writes.
    pub fn vocabulary(self) -> Version {
        match self {
            Self::One | Self::Two => Version::V1,
            Self::Three => Version::V2,
        }
    }

    fn templates(self) -> &'static [(&'static str, Template)] {
        match self {
            Self::One => &TEMPLATES[..GRAMMAR_1_TEMPLATES],
            Self::Two => &TEMPLATES[..GRAMMAR_2_TEMPLATES],
            Self::Three => TEMPLATES,
        }
    }
}

/// Bounds of each line.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub max_depth: usize,
    pub max_symbols: usize,
}

/// One page: its lines in writing order and the template that made them.
pub struct Page {
    pub template: &'static str,
    pub lines: Vec<Row>,
    /// For each line, the top-level nodes written after a non-breaking
    /// space, such as a unit after its value. LaTeX writes it `~`.
    pub spaces: Vec<Vec<usize>>,
}

type Template = fn(&mut Rng) -> Vec<String>;

/// Templates of grammar 1: the first entries of [`TEMPLATES`].
const GRAMMAR_1_TEMPLATES: usize = 20;

/// Templates of grammar 2: the first entries of [`TEMPLATES`].
const GRAMMAR_2_TEMPLATES: usize = 25;

const TEMPLATES: &[(&str, Template)] = &[
    ("linear-equation", linear_equation),
    ("quadratic-equation", quadratic_equation),
    ("fractions", fractions),
    ("derivative", derivative),
    ("integral", integral),
    ("sums", sums),
    ("factorials", factorials),
    ("limits", limits),
    ("trigonometry", trigonometry),
    ("logarithms", logarithms),
    ("inequalities", inequalities),
    ("approximations", approximations),
    ("powers-and-roots", powers_and_roots),
    ("identities", identities),
    ("physics", physics),
    ("statistics", statistics),
    ("coordinates", coordinates),
    ("arithmetic", arithmetic),
    ("pythagoras", pythagoras),
    ("differential-equation", differential_equation),
    // Grammar 2 only.
    ("integral-bounds", integral_bounds),
    ("named-functions", named_functions),
    ("greek-quantities", greek_quantities),
    ("capital-fractions", capital_fractions),
    ("conditions", conditions),
    // Grammar 3 only (vocabulary v2).
    ("vectors-plane", v2::vectors_plane),
    ("vectors-algebra", v2::vectors_algebra),
    ("vectors-physics", v2::vectors_physics),
    ("sets", v2::sets),
    ("equivalences", v2::equivalences),
    ("partial-derivatives", v2::partial_derivatives),
    ("double-integrals", v2::double_integrals),
    ("arc-functions", v2::arc_functions),
    ("greek-v2", v2::greek_v2),
    ("overlines", v2::overlines),
    ("algorithms", v2::algorithms),
    ("factorial-values", v2::factorial_values),
    ("probability", v2::probability),
    ("control", v2::control),
    ("quantified", logic::quantified),
    // ADR 0039, amendment 1: number sets, `\arg` and `\ell`.
    ("number-sets", v2::number_sets),
    ("complex-arg", v2::complex_arg),
    ("limits-ell", v2::limits_ell),
];

/// Template names of a grammar, in sampling order.
pub fn template_names(grammar: Grammar) -> impl Iterator<Item = &'static str> {
    grammar.templates().iter().map(|(name, _)| *name)
}

/// Canonical forms of every prompt of the held-out maths lists (versions 1 to
/// 4 of `inkcommons-math-prompts`): test and dev formulas that no synthetic
/// line of grammar 2 may be. Frozen for M8.11e: list 5 is in
/// [`diagnostic_held_out`].
#[cfg(test)]
pub fn held_out() -> &'static BTreeSet<String> {
    static HELD: OnceLock<BTreeSet<String>> = OnceLock::new();
    HELD.get_or_init(|| {
        use inkcommons_eval::math_prompts;
        (1..=4)
            .flat_map(|v| {
                math_prompts::list_in(math_prompts::LIST_ID, v)
                    .expect("known list")
                    .prompts
            })
            .map(|p| p.canonical)
            .collect()
    })
}

/// Canonical forms of the diagnostic list (version 5 of
/// `inkcommons-math-prompts`, dev and test prompts). Grammar 2 stays as
/// registered for M8.11e; grammars after it must leave these out too.
#[cfg(test)]
pub fn diagnostic_held_out() -> &'static BTreeSet<String> {
    static HELD: OnceLock<BTreeSet<String>> = OnceLock::new();
    HELD.get_or_init(|| {
        use inkcommons_eval::math_prompts;
        math_prompts::list_in(math_prompts::LIST_ID, 5)
            .expect("known list")
            .prompts
            .into_iter()
            .map(|p| p.canonical)
            .collect()
    })
}

/// Sample one page. Every line respects `limits`. Templates of `grammar` are
/// drawn uniformly, or in proportion to `weights` (one per template, in the
/// order of [`template_names`]) when given. Every grammar leaves out the
/// lines whose canonical LaTeX is a formula of a real prompt list
/// (`inkcommons_eval::heldout::math_formulas`: dev and test halves of every
/// maths list, the Evaluate list, held-out line and multi-line texts; filter
/// `heldout::FORMULA_FILTER`, recorded in manifests), and draws again a page
/// left empty. Before this filter, grammar 1 left out none and grammars 2
/// and 3 only lists 1 to 4 (and 5).
pub fn sample(rng: &mut Rng, limits: Limits, weights: Option<&[f64]>, grammar: Grammar) -> Page {
    sample_with(rng, limits, weights, grammar, 0.)
}

/// [`sample`], where a page other than a physics page writes every letter
/// `x` as `z` with probability `x_as_z` (M8.17), before the held-out filter.
/// The draw is made only when `x_as_z` is positive, so that a zero gives
/// exactly the pages of [`sample`].
pub fn sample_with(
    rng: &mut Rng,
    limits: Limits,
    weights: Option<&[f64]>,
    grammar: Grammar,
    x_as_z: f64,
) -> Page {
    sample_parametric(rng, limits, weights, grammar, x_as_z, 0.)
}

/// [`sample_with`], where a page is a page of [`parametric`] rows with
/// probability `parametric` (M8.18), in place of a template of the grammar.
/// The draw is made only when `parametric` is positive, so that a zero gives
/// exactly the pages of [`sample_with`].
pub fn sample_parametric(
    rng: &mut Rng,
    limits: Limits,
    weights: Option<&[f64]>,
    grammar: Grammar,
    x_as_z: f64,
    parametric: f64,
) -> Page {
    let templates = grammar.templates();
    loop {
        let (template, mut texts) = if parametric > 0. && rng.f64() < parametric {
            (PARAMETRIC, parametric_rows(rng))
        } else {
            let index = match weights {
                None => rng.usize(..templates.len()),
                Some(w) => weighted(rng, w),
            };
            let (template, make) = templates[index];
            (template, make(rng))
        };
        if x_as_z > 0. && template != "physics" && rng.f64() < x_as_z {
            texts = texts.iter().map(|t| x_to_z(t)).collect();
        }
        let mut lines: Vec<Row> = texts
            .iter()
            .map(|line| latex::parse(line).unwrap_or_else(|e| panic!("{template}: {line}: {e}")))
            .collect();
        {
            // Leave out the lines that are formulas of a real prompt list;
            // the rest of the page stays.
            let held = inkcommons_eval::heldout::math_formulas();
            let keep: Vec<bool> = lines
                .iter()
                .map(|row| !held.contains(&inkcommons_eval::heldout::key(&latex::canonical(row))))
                .collect();
            let mut k = keep.iter();
            texts.retain(|_| *k.next().expect("one per line"));
            let mut k = keep.iter();
            lines.retain(|_| *k.next().expect("one per line"));
            if lines.is_empty() {
                continue;
            }
        }
        if lines
            .iter()
            .all(|row| row.symbol_count() <= limits.max_symbols && depth(row) <= limits.max_depth)
        {
            let spaces = texts
                .iter()
                .zip(&lines)
                .map(|(t, r)| spaced(t, r))
                .collect();
            return Page {
                template,
                lines,
                spaces,
            };
        }
    }
}

/// A template line with every letter `x` written as `z`. Command names
/// (`\exp`, `\max`…) keep their letters.
fn x_to_z(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut command = false;
    for c in text.chars() {
        command = if c == '\\' {
            true
        } else {
            command && c.is_ascii_alphabetic()
        };
        out.push(if c == 'x' && !command { 'z' } else { c });
    }
    out
}

/// Index drawn in proportion to `weights` (non-negative, positive sum).
fn weighted(rng: &mut Rng, weights: &[f64]) -> usize {
    let mut x = rng.f64() * weights.iter().sum::<f64>();
    for (i, w) in weights.iter().enumerate() {
        if x < *w {
            return i;
        }
        x -= w;
    }
    weights
        .iter()
        .rposition(|w| *w > 0.0)
        .expect("positive sum")
}

/// Top-level nodes of `row` preceded by `~` in `source`.
fn spaced(source: &str, row: &Row) -> Vec<usize> {
    let mut after = 0;
    let mut out = Vec::new();
    for (i, node) in row.0.iter().enumerate() {
        let span = node.span().expect("parsed from LaTeX");
        if source[after..span.start].contains('~') {
            out.push(i);
        }
        after = span.end;
    }
    out
}

/// Nesting depth of a row: scripts, fraction parts, radicands and indices.
pub fn depth(row: &Row) -> usize {
    let inner = |rows: &[Option<&Row>]| {
        rows.iter()
            .flatten()
            .map(|r| 1 + depth(r))
            .max()
            .unwrap_or(0)
    };
    row.0
        .iter()
        .map(|node| match node {
            Node::Symbol { scripts, .. } => inner(&[scripts.sub.as_ref(), scripts.sup.as_ref()]),
            Node::Fraction {
                numerator,
                denominator,
                ..
            } => inner(&[Some(numerator), Some(denominator)]),
            Node::Root {
                index,
                radicand,
                scripts,
                ..
            } => inner(&[
                index.as_ref(),
                Some(radicand),
                scripts.sub.as_ref(),
                scripts.sup.as_ref(),
            ]),
            Node::Decorated { body, scripts, .. } => {
                inner(&[Some(body), scripts.sub.as_ref(), scripts.sup.as_ref()])
            }
        })
        .max()
        .unwrap_or(0)
}

// Formatting helpers. LaTeX braces are doubled inside format strings.

fn pick<'a>(rng: &mut Rng, items: &[&'a str]) -> &'a str {
    items[rng.usize(..items.len())]
}

fn pick_owned(rng: &mut Rng, items: &[String]) -> String {
    items[rng.usize(..items.len())].clone()
}

/// A lowercase letter used as an unknown. `e` and `i` appear elsewhere, and
/// `o` reads as a zero.
fn unknown(rng: &mut Rng) -> &'static str {
    const LETTERS: &[&str] = &[
        "x", "x", "x", "x", "y", "t", "z", "u", "a", "b", "c", "d", "f", "g", "h", "j", "k", "l",
        "m", "n", "p", "q", "r", "s", "v", "w",
    ];
    pick(rng, LETTERS)
}

fn gcd(a: i64, b: i64) -> i64 {
    if b == 0 {
        a.abs()
    } else {
        gcd(b, a % b)
    }
}

/// A reduced fraction, or an integer when exact.
fn frac(p: i64, q: i64) -> String {
    let g = gcd(p, q).max(1);
    let (mut p, mut q) = (p / g, q / g);
    if q < 0 {
        (p, q) = (-p, -q);
    }
    match (p < 0, q) {
        (_, 1) => p.to_string(),
        (true, _) => format!("- \\frac {{ {} }} {{ {q} }}", -p),
        (false, _) => format!("\\frac {{ {p} }} {{ {q} }}"),
    }
}

/// A decimal with a French comma or a point.
fn decimal(value: f64, places: usize, comma: bool) -> String {
    let text = format!("{value:.places$}");
    if comma {
        text.replace('.', " , ")
    } else {
        text
    }
}

/// A polynomial in `x`, highest degree first, without zero terms.
fn polynomial(coefficients: &[i64], x: &str) -> String {
    let degree = coefficients.len() - 1;
    let mut out = String::new();
    for (i, &c) in coefficients.iter().enumerate() {
        let k = degree - i;
        if c == 0 {
            continue;
        }
        if out.is_empty() {
            if c < 0 {
                out.push_str("- ");
            }
        } else {
            out.push_str(if c < 0 { " - " } else { " + " });
        }
        let power = match k {
            0 => String::new(),
            1 => x.to_string(),
            _ => format!("{x} ^ {{ {k} }}"),
        };
        match (c.abs(), k) {
            (a, 0) => out.push_str(&a.to_string()),
            (1, _) => out.push_str(&power),
            (a, _) => out.push_str(&format!("{a} {power}")),
        }
    }
    if out.is_empty() {
        "0".into()
    } else {
        out
    }
}

fn nonzero(rng: &mut Rng, range: std::ops::RangeInclusive<i64>) -> i64 {
    loop {
        let n = rng.i64(range.clone());
        if n != 0 {
            return n;
        }
    }
}

// Templates.

/// Name of the page of [`parametric_rows`], drawn by its own share and not
/// by the template list, so that no grammar changes.
pub const PARAMETRIC: &str = "parametric";

/// M8.18: two or three rows `v(p) = …` of one parameter `p`, `t` or `s`,
/// one of them a fraction, as a parametric curve or a braced system writes
/// them: `x ( t ) = 2 t + 1`, `y ( t ) = \frac { t - 3 } { 2 }`.
fn parametric_rows(rng: &mut Rng) -> Vec<String> {
    let p = pick(rng, &["t", "s"]);
    let names = [["x", "y", "z"], ["u", "v", "w"]][rng.usize(..2)];
    let n = 2 + usize::from(rng.f64() < 0.5);
    let fraction = rng.usize(..n);
    names[..n]
        .iter()
        .enumerate()
        .map(|(k, v)| {
            let a = nonzero(rng, -9..=9);
            let b = rng.i64(-9..=9);
            let right = polynomial(&[a, b], p);
            let right = if k == fraction {
                format!("\\frac {{ {right} }} {{ {} }}", rng.i64(2..=9))
            } else {
                right
            };
            format!("{v} ( {p} ) = {right}")
        })
        .collect()
}

/// `a x + b = c x + d`, solved.
fn linear_equation(rng: &mut Rng) -> Vec<String> {
    let x = unknown(rng);
    let solution = rng.i64(-9..=9);
    let c = rng.i64(1..=6);
    let mut a = nonzero(rng, -9..=9);
    if a == c {
        a += 1;
    }
    let b = rng.i64(-20..=20);
    let d = (a - c) * solution + b;
    let mut lines = vec![
        format!("{} = {}", polynomial(&[a, b], x), polynomial(&[c, d], x)),
        format!("{} = {} - {}", polynomial(&[a - c, 0], x), d, b).replace("- -", "+ "),
        format!("{} = {}", polynomial(&[a - c, 0], x), d - b),
        format!("{x} = {}", frac(d - b, a - c)),
    ];
    if b == 0 {
        lines.remove(1);
    }
    // With a coefficient of one, the last two lines are the same.
    lines.dedup();
    lines
}

/// A quadratic equation with its discriminant and roots.
fn quadratic_equation(rng: &mut Rng) -> Vec<String> {
    let x = pick(rng, &["x", "x", "t", "z"]);
    let (r1, r2) = (rng.i64(-6..=6), rng.i64(-6..=6));
    let a: i64 = pick(rng, &["1", "1", "2", "3"]).parse().unwrap();
    let (b, c) = (-a * (r1 + r2), a * r1 * r2);
    let delta = b * b - 4 * a * c;
    let root = a * (r1 - r2).abs();
    let mut lines = vec![
        format!("{} = 0", polynomial(&[a, b, c], x)),
        format!("\\Delta = b ^ {{ 2 }} - 4 a c = {delta}"),
    ];
    if delta == 0 {
        lines.push(format!(
            "{x} _ {{ 0 }} = - \\frac {{ b }} {{ 2 a }} = {}",
            frac(-b, 2 * a)
        ));
        return lines;
    }
    if rng.bool() {
        lines.push(format!(
            "{x} = \\frac {{ - b \\pm \\sqrt {{ \\Delta }} }} {{ 2 a }}"
        ));
    } else {
        lines.push(format!("\\sqrt {{ \\Delta }} = {root}"));
    }
    lines.push(format!(
        "{x} _ {{ 1 }} = \\frac {{ {} - {root} }} {{ {} }} = {}",
        -b,
        2 * a,
        frac(-b - root, 2 * a)
    ));
    lines.push(format!(
        "{x} _ {{ 2 }} = \\frac {{ {} + {root} }} {{ {} }} = {}",
        -b,
        2 * a,
        frac(-b + root, 2 * a)
    ));
    if rng.bool() {
        lines.push(format!(
            "{x} _ {{ 1 }} {x} _ {{ 2 }} = \\frac {{ c }} {{ a }} = {}",
            frac(c, a)
        ));
    }
    lines
}

/// Operations on fractions, with intermediate steps.
fn fractions(rng: &mut Rng) -> Vec<String> {
    let (a, b) = (rng.i64(1..=9), rng.i64(2..=9));
    let (c, d) = (rng.i64(1..=9), rng.i64(2..=9));
    let f = |p: i64, q: i64| format!("\\frac {{ {p} }} {{ {q} }}");
    match rng.u32(0..3) {
        0 => {
            let sum = f(a * d + c * b, b * d);
            let reduced = frac(a * d + c * b, b * d);
            let mut lines = vec![
                format!(
                    "{} + {} = \\frac {{ {a} \\times {d} + {c} \\times {b} }} {{ {b} \\times {d} }}",
                    f(a, b),
                    f(c, d)
                ),
                format!("= {sum}"),
            ];
            if reduced != sum {
                lines.push(format!("= {reduced}"));
            }
            lines
        }
        1 => vec![
            format!(
                "{} \\times {} = \\frac {{ {a} \\times {c} }} {{ {b} \\times {d} }} = {}",
                f(a, b),
                f(c, d),
                frac(a * c, b * d)
            ),
            format!(
                "{} \\div {} = {} \\times {} = {}",
                f(a, b),
                f(c, d),
                f(a, b),
                f(d, c),
                frac(a * d, b * c)
            ),
        ],
        _ => vec![
            format!("{} - {} = {}", f(a, b), f(c, d), frac(a * d - c * b, b * d)),
            format!(
                "{} \\approx {}",
                f(a, b),
                decimal(a as f64 / b as f64, 2, rng.bool())
            ),
        ],
    }
}

/// A polynomial, its derivatives and a value.
fn derivative(rng: &mut Rng) -> Vec<String> {
    let name = pick(rng, &["f", "g", "h", "P"]);
    let x = pick(rng, &["x", "x", "t"]);
    let degree = rng.usize(2..=3);
    let mut c: Vec<i64> = (0..=degree).map(|_| rng.i64(-9..=9)).collect();
    if c[0] == 0 {
        c[0] = 1;
    }
    let derive = |p: &[i64]| -> Vec<i64> {
        let n = p.len() - 1;
        p[..n]
            .iter()
            .enumerate()
            .map(|(i, &a)| a * (n - i) as i64)
            .collect()
    };
    let d = derive(&c);
    let mut lines = vec![
        format!("{name} ( {x} ) = {}", polynomial(&c, x)),
        format!("{name} ' ( {x} ) = {}", polynomial(&d, x)),
    ];
    if degree == 3 {
        lines.push(format!(
            "{name} ' ' ( {x} ) = {}",
            polynomial(&derive(&d), x)
        ));
    }
    let at = rng.i64(-3..=3);
    let value = d.iter().fold(0, |acc, &a| acc * at + a);
    lines.push(format!("{name} ' ( {at} ) = {value}"));
    lines
}

/// The integral of `k x^n` between two bounds.
fn integral(rng: &mut Rng) -> Vec<String> {
    let x = pick(rng, &["x", "x", "t", "u"]);
    let n = rng.i64(1..=3);
    let k = rng.i64(1..=5);
    let (a, b) = (rng.i64(0..=1), rng.i64(2..=3));
    let m = n + 1;
    let coefficient = match (k % m, k / m) {
        (0, 1) => String::new(),
        (0, q) => format!("{q} "),
        _ => format!("{} ", frac(k, m)),
    };
    let power = |e: i64| {
        if e == 1 {
            x.to_string()
        } else {
            format!("{x} ^ {{ {e} }}")
        }
    };
    let integrand = if k == 1 {
        power(n)
    } else {
        format!("{k} {}", power(n))
    };
    let value = frac(k * (b.pow(m as u32) - a.pow(m as u32)), m);
    vec![
        format!(
            "\\int _ {{ {a} }} ^ {{ {b} }} {integrand} d {x} = [ {coefficient}{} ] _ {{ {a} }} ^ {{ {b} }}",
            power(m)
        ),
        format!(
            "= {coefficient}( {b} ^ {{ {m} }} - {a} ^ {{ {m} }} )"
        ),
        format!("= {value}"),
    ]
}

/// A summation formula and an instance.
fn sums(rng: &mut Rng) -> Vec<String> {
    let k = pick(rng, &["k", "i", "j"]);
    let n = rng.i64(3..=12);
    match rng.u32(0..3) {
        0 => vec![
            format!("\\sum _ {{ {k} = 1 }} ^ {{ n }} {k} = \\frac {{ n ( n + 1 ) }} {{ 2 }}"),
            format!("\\sum _ {{ {k} = 1 }} ^ {{ {n} }} {k} = \\frac {{ {n} \\times {} }} {{ 2 }} = {}", n + 1, n * (n + 1) / 2),
        ],
        1 => vec![
            format!(
                "\\sum _ {{ {k} = 1 }} ^ {{ n }} {k} ^ {{ 2 }} = \\frac {{ n ( n + 1 ) ( 2 n + 1 ) }} {{ 6 }}"
            ),
            format!(
                "\\sum _ {{ {k} = 1 }} ^ {{ {n} }} {k} ^ {{ 2 }} = {}",
                n * (n + 1) * (2 * n + 1) / 6
            ),
        ],
        _ => {
            let q = rng.i64(2..=3);
            let m = rng.i64(3..=6);
            vec![
                format!(
                    "\\sum _ {{ {k} = 0 }} ^ {{ n }} q ^ {{ {k} }} = \\frac {{ 1 - q ^ {{ n + 1 }} }} {{ 1 - q }}"
                ),
                format!(
                    "\\sum _ {{ {k} = 0 }} ^ {{ {m} }} {q} ^ {{ {k} }} = {}",
                    (q.pow(m as u32 + 1) - 1) / (q - 1)
                ),
                format!(
                    "\\sum _ {{ {k} = 0 }} ^ {{ \\infty }} \\frac {{ 1 }} {{ {q} ^ {{ {k} }} }} = {}",
                    frac(q, q - 1)
                ),
            ]
        }
    }
}

/// Factorials as products, and a binomial coefficient.
fn factorials(rng: &mut Rng) -> Vec<String> {
    let n = rng.i64(3..=7);
    let k = rng.i64(1..n);
    let fact = |m: i64| (1..=m).product::<i64>();
    let product: Vec<String> = (1..=n).map(|i| i.to_string()).collect();
    vec![
        "n ! = \\prod _ { k = 1 } ^ { n } k".into(),
        format!("{n} ! = {} = {}", product.join(" \\times "), fact(n)),
        format!(
            "\\frac {{ {n} ! }} {{ {k} ! ( {n} - {k} ) ! }} = {}",
            fact(n) / (fact(k) * fact(n - k))
        ),
    ]
}

/// A known limit or expansion, then two computed limits.
fn limits(rng: &mut Rng) -> Vec<String> {
    let x = pick(rng, &["x", "x", "t"]);
    let known = [
        format!("\\lim _ {{ {x} \\to 0 }} \\frac {{ \\sin {x} }} {{ {x} }} = 1"),
        format!("\\lim _ {{ {x} \\to 0 }} \\frac {{ e ^ {{ {x} }} - 1 }} {{ {x} }} = 1"),
        format!("\\lim _ {{ {x} \\to + \\infty }} \\frac {{ 1 }} {{ {x} }} = 0"),
        "\\lim _ { n \\to \\infty } ( 1 + \\frac { 1 } { n } ) ^ { n } = e".to_string(),
        format!("\\lim _ {{ {x} \\to + \\infty }} \\frac {{ \\ln {x} }} {{ {x} }} = 0"),
        format!("\\lim _ {{ {x} \\to 0 }} \\frac {{ \\ln ( 1 + {x} ) }} {{ {x} }} = 1"),
        format!("\\lim _ {{ {x} \\to - \\infty }} e ^ {{ {x} }} = 0"),
        format!("e ^ {{ {x} }} = 1 + {x} + o ( {x} )"),
        format!(
            "\\ln ( 1 + {x} ) = {x} - \\frac {{ {x} ^ {{ 2 }} }} {{ 2 }} + o ( {x} ^ {{ 2 }} )"
        ),
        format!("\\cos {x} = 1 - \\frac {{ {x} ^ {{ 2 }} }} {{ 2 }} + o ( {x} ^ {{ 2 }} )"),
    ];
    let mut lines = vec![pick_owned(rng, &known)];
    let a = rng.i64(-3..=3);
    let c = [rng.i64(1..=4), rng.i64(-5..=5), rng.i64(-9..=9)];
    let value = (c[0] * a + c[1]) * a + c[2];
    lines.push(format!(
        "\\lim _ {{ {x} \\to {a} }} ( {} ) = {value}",
        polynomial(&c, x)
    ));
    let p = rng.i64(1..=5);
    lines.push(
        format!("\\lim _ {{ {x} \\to + \\infty }} \\frac {{ {p} {x} + 1 }} {{ {x} - 2 }} = {p}")
            .replace("{ 1 x", "{ x"),
    );
    lines
}

/// Trigonometric identities and exact values.
fn trigonometry(rng: &mut Rng) -> Vec<String> {
    let t = pick(rng, &["x", "\\theta", "\\alpha", "\\beta", "\\phi", "t"]);
    let identities = [
        format!("\\cos ^ {{ 2 }} {t} + \\sin ^ {{ 2 }} {t} = 1"),
        format!("\\tan {t} = \\frac {{ \\sin {t} }} {{ \\cos {t} }}"),
        format!("\\cos ( 2 {t} ) = 2 \\cos ^ {{ 2 }} {t} - 1"),
        format!("\\sin ( 2 {t} ) = 2 \\sin {t} \\cos {t}"),
        "\\sin ( a + b ) = \\sin a \\cos b + \\cos a \\sin b".to_string(),
        "\\cos ( a - b ) = \\cos a \\cos b + \\sin a \\sin b".to_string(),
        format!("\\cos ( \\pi - {t} ) = - \\cos {t}"),
        format!("\\sin ( - {t} ) = - \\sin {t}"),
        format!("\\tan ( - {t} ) = - \\tan {t}"),
        format!("\\tan ( \\pi + {t} ) = \\tan {t}"),
        "\\alpha + \\beta + \\gamma = \\pi".to_string(),
        // Not a formula of any real prompt list, unlike the line above.
        "\\alpha + \\beta = \\pi - \\gamma".to_string(),
    ];
    let comma = rng.bool();
    let values = [
        "\\sin \\frac { \\pi } { 6 } = \\frac { 1 } { 2 }".to_string(),
        "\\cos \\frac { \\pi } { 3 } = \\frac { 1 } { 2 }".to_string(),
        "\\cos \\frac { \\pi } { 4 } = \\frac { \\sqrt { 2 } } { 2 }".to_string(),
        "\\tan \\frac { \\pi } { 4 } = 1".to_string(),
        format!(
            "\\cos \\frac {{ \\pi }} {{ 6 }} \\approx {}",
            decimal(0.866, 3, comma)
        ),
        "\\sin \\pi = 0".to_string(),
    ];
    let mut lines: Vec<String> = Vec::new();
    for _ in 0..rng.usize(2..=3) {
        let line = pick_owned(rng, &identities);
        if !lines.contains(&line) {
            lines.push(line);
        }
    }
    lines.push(pick_owned(rng, &values));
    lines
}

/// Rules of logarithms and exponentials with numbers.
fn logarithms(rng: &mut Rng) -> Vec<String> {
    let (a, b) = (rng.i64(2..=9), rng.i64(2..=9));
    let base = rng.i64(2..=3);
    let power = rng.i64(2..=5);
    let mut lines = vec![
        "\\ln ( a b ) = \\ln a + \\ln b".to_string(),
        format!("\\ln {} = \\ln {a} + \\ln {b}", a * b),
        format!("\\log _ {{ {base} }} {} = {power}", base.pow(power as u32)),
        format!("\\log ( 1 0 ^ {{ {power} }} ) = {power}"),
        pick(
            rng,
            &[
                "\\exp ( \\ln x ) = x",
                "e ^ { \\ln 2 } = 2",
                "\\ln e = 1",
                "\\ln \\frac { 1 } { x } = - \\ln x",
                "\\exp ( a + b ) = \\exp ( a ) \\exp ( b )",
            ],
        )
        .to_string(),
    ];
    lines.truncate(rng.usize(3..=5));
    lines
}

/// An absolute value inequality, a linear inequality and a classic.
fn inequalities(rng: &mut Rng) -> Vec<String> {
    let x = unknown(rng);
    let (c, r) = (rng.i64(-5..=5), rng.i64(1..=6));
    let (a, b) = (rng.i64(2..=5), rng.i64(1..=12));
    vec![
        format!("| {} | < {r}", polynomial(&[1, -c], x)),
        format!("{} < {x} < {}", c - r, c + r),
        format!("{a} {x} + {b} \\geq {}", a * c + b),
        format!("{x} \\geq {c}"),
        pick(
            rng,
            &[
                "x ^ { 2 } \\geq 0",
                "\\frac { a + b } { 2 } \\geq \\sqrt { a b }",
                "| a + b | \\leq | a | + | b |",
                "| f ( x ) - L | < \\epsilon",
                "| x - a | < \\delta",
                "x \\neq 0",
                "e ^ { x } > 0",
                "x ^ { 2 } + 1 > 0",
            ],
        )
        .to_string(),
    ]
}

/// Approximate values of constants.
fn approximations(rng: &mut Rng) -> Vec<String> {
    let comma = rng.bool();
    let all = [
        format!("\\pi \\approx {}", decimal(std::f64::consts::PI, 4, comma)),
        format!(
            "\\sqrt {{ 2 }} \\approx {}",
            decimal(std::f64::consts::SQRT_2, 3, comma)
        ),
        format!("e \\approx {}", decimal(std::f64::consts::E, 3, comma)),
        format!(
            "\\frac {{ 1 }} {{ 3 }} \\approx {}",
            decimal(1. / 3., 3, comma)
        ),
        format!(
            "\\ln 2 \\approx {}",
            decimal(std::f64::consts::LN_2, 3, comma)
        ),
        format!("\\sqrt {{ 3 }} \\approx {}", decimal(3f64.sqrt(), 3, comma)),
    ];
    let mut lines: Vec<String> = Vec::new();
    for _ in 0..3 {
        let line = pick_owned(rng, &all);
        if !lines.contains(&line) {
            lines.push(line);
        }
    }
    lines
}

/// Powers and roots computed, and rules.
fn powers_and_roots(rng: &mut Rng) -> Vec<String> {
    let n = rng.i64(2..=15);
    let m = rng.i64(2..=5);
    let p = rng.i64(2..=10);
    let (a, b) = (rng.i64(2..=4), rng.i64(2..=4));
    let mut lines = vec![
        format!("\\sqrt {{ {} }} = {n}", n * n),
        format!("\\sqrt [ 3 ] {{ {} }} = {m}", m * m * m),
        format!("2 ^ {{ {p} }} = {}", 2i64.pow(p as u32)),
        format!("x ^ {{ {a} }} \\cdot x ^ {{ {b} }} = x ^ {{ {} }}", a + b),
        format!("( x ^ {{ {a} }} ) ^ {{ {b} }} = x ^ {{ {} }}", a * b),
        pick(
            rng,
            &[
                "\\sqrt { a b } = \\sqrt { a } \\sqrt { b }",
                "x ^ { - n } = \\frac { 1 } { x ^ { n } }",
                "\\sqrt [ n ] { x } = x ^ { \\frac { 1 } { n } }",
            ],
        )
        .to_string(),
    ];
    lines.truncate(rng.usize(3..=6));
    lines
}

/// Remarkable identities and their use.
fn identities(rng: &mut Rng) -> Vec<String> {
    let (a, b) = pick(rng, &["a b", "x y", "u v"]).split_once(' ').unwrap();
    let all = [
        format!("( {a} + {b} ) ^ {{ 2 }} = {a} ^ {{ 2 }} + 2 {a} {b} + {b} ^ {{ 2 }}"),
        format!("( {a} - {b} ) ^ {{ 2 }} = {a} ^ {{ 2 }} - 2 {a} {b} + {b} ^ {{ 2 }}"),
        format!("( {a} - {b} ) ( {a} + {b} ) = {a} ^ {{ 2 }} - {b} ^ {{ 2 }}"),
        format!(
            "( {a} + {b} ) ^ {{ 3 }} = {a} ^ {{ 3 }} + 3 {a} ^ {{ 2 }} {b} + 3 {a} {b} ^ {{ 2 }} + {b} ^ {{ 3 }}"
        ),
    ];
    let k = rng.i64(2..=9);
    vec![
        pick_owned(rng, &all),
        format!(
            "( x + {k} ) ^ {{ 2 }} = x ^ {{ 2 }} + {} x + {}",
            2 * k,
            k * k
        ),
        format!("x ^ {{ 2 }} - {} = ( x - {k} ) ( x + {k} )", k * k),
    ]
}

/// Physics formulas, then Ohm's law with numbers.
fn physics(rng: &mut Rng) -> Vec<String> {
    let all = [
        "E = m c ^ { 2 }",
        "F = m a",
        "P = U I",
        "v = \\frac { d } { t }",
        "\\omega = 2 \\pi f",
        "T = \\frac { 1 } { f }",
        "T = 2 \\pi \\sqrt { \\frac { L } { g } }",
        "\\rho = \\frac { m } { V }",
        // Lines with \rho and \sigma that are in no real prompt list.
        "m = \\rho V",
        "p = \\rho g h",
        "P = \\sigma S T ^ { 4 }",
        "\\lambda = \\frac { c } { f }",
        "\\tau = R C",
        "\\phi = B S \\cos \\theta",
        "W = F d \\cos \\alpha",
        "E _ { c } = \\frac { 1 } { 2 } m v ^ { 2 }",
        "Q = m c \\Delta T",
        "p = \\frac { F } { S }",
        "N = \\frac { m } { M } N _ { A }",
        "K = \\frac { 1 } { 2 } k x ^ { 2 }",
        "G = \\frac { 1 } { R }",
        "H = U + p V",
        "y ( t ) = Y \\cos ( \\omega t + \\phi )",
        "Z = \\sqrt { R ^ { 2 } + X ^ { 2 } }",
        "J = \\frac { I } { S }",
        "\\gamma = \\frac { 1 } { \\sqrt { 1 - \\frac { v ^ { 2 } } { c ^ { 2 } } } }",
    ];
    let mut lines = Vec::new();
    for _ in 0..rng.usize(1..=2) {
        let line = pick(rng, &all).to_string();
        if !lines.contains(&line) {
            lines.push(line);
        }
    }
    let (u, r) = (rng.i64(1..=24), rng.i64(1..=10) * 10);
    let exact = (u * 100) % r == 0;
    lines.push("U = R I".into());
    lines.push(format!("R = {r} ~ \\Omega"));
    lines.push(format!("U = {u} ~ V"));
    lines.push(format!(
        "I = \\frac {{ U }} {{ R }} = \\frac {{ {u} }} {{ {r} }} {} {} ~ A",
        if exact { "=" } else { "\\approx" },
        decimal(u as f64 / r as f64, 2, rng.bool())
    ));
    lines
}

/// Mean and variance, with a computed mean.
fn statistics(rng: &mut Rng) -> Vec<String> {
    let n = rng.usize(3..=5);
    let values: Vec<i64> = (0..n).map(|_| rng.i64(0..=20)).collect();
    let sum: i64 = values.iter().sum();
    let list: Vec<String> = values.iter().map(|v| v.to_string()).collect();
    vec![
        "\\mu = \\frac { 1 } { n } \\sum _ { i = 1 } ^ { n } x _ { i }".into(),
        pick(
            rng,
            &[
                "\\sigma ^ { 2 } = \\frac { 1 } { n } \\sum _ { i = 1 } ^ { n } ( x _ { i } - \\mu ) ^ { 2 }",
                // Not formulas of any real prompt list.
                "V = \\sigma ^ { 2 }",
                "z = \\frac { x - \\mu } { \\sigma }",
                "\\sigma = \\sqrt { \\frac { 1 } { n } \\sum _ { i = 1 } ^ { n } ( x _ { i } - \\mu ) ^ { 2 } }",
            ],
        )
        .into(),
        format!(
            "\\mu = \\frac {{ {} }} {{ {n} }} = {}",
            list.join(" + "),
            frac(sum, n as i64)
        ),
        pick(
            rng,
            &[
                "\\Sigma = \\sum _ { i = 1 } ^ { n } x _ { i }",
                "\\Pi = \\prod _ { i = 1 } ^ { n } x _ { i }",
                "P ( A ) = \\frac { 1 } { 6 }",
                "P ( X = k ) = \\frac { \\lambda ^ { k } } { k ! } e ^ { - \\lambda }",
            ],
        )
        .into(),
    ]
}

/// Two named points, their distance and midpoint, and a set of integers.
fn coordinates(rng: &mut Rng) -> Vec<String> {
    const NAMES: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";
    let mut names: Vec<char> = NAMES.chars().collect();
    rng.shuffle(&mut names);
    let (p, q, m, s) = (names[0], names[1], names[2], names[3]);
    let (x1, y1) = (rng.i64(-5..=5), rng.i64(-5..=5));
    let (x2, y2) = (x1 + nonzero(rng, -6..=6), y1 + rng.i64(-6..=6));
    let (dx, dy) = (x2 - x1, y2 - y1);
    let square = dx * dx + dy * dy;
    let root = (square as f64).sqrt();
    let paren = |v: i64| {
        if v < 0 {
            format!("( {v} )")
        } else {
            v.to_string()
        }
    };
    let distance = if root.fract() == 0.0 {
        format!("= {}", root as i64)
    } else {
        format!("\\approx {}", decimal(root, 2, rng.bool()))
    };
    let (lo, hi) = (rng.i64(-3..=2), rng.i64(3..=6));
    let members: Vec<String> = (lo..=hi).map(|n| n.to_string()).collect();
    let mut lines = vec![
        format!("{p} ( {x1} , {y1} )"),
        format!("{q} ( {x2} , {y2} )"),
        format!(
            "{p} {q} = \\sqrt {{ ( {x2} - {} ) ^ {{ 2 }} + ( {y2} - {} ) ^ {{ 2 }} }}",
            paren(x1),
            paren(y1)
        ),
        format!("{p} {q} = \\sqrt {{ {square} }} {distance}"),
        format!("{m} ( {} , {} )", frac(x1 + x2, 2), frac(y1 + y2, 2)),
    ];
    if rng.bool() {
        lines.push(format!(
            "{s} = \\{{ n | {lo} \\leq n \\leq {hi} \\}} = \\{{ {} \\}}",
            members.join(" , ")
        ));
    }
    lines
}

/// Integer arithmetic.
fn arithmetic(rng: &mut Rng) -> Vec<String> {
    let (a, b) = (rng.i64(2..=12), rng.i64(2..=12));
    let c = rng.i64(1..=9);
    let comma = rng.bool();
    let mut lines = vec![
        format!("{a} \\times {b} = {}", a * b),
        format!("{} \\div {a} = {b}", a * b),
        format!(
            "{a} \\cdot ( {b} + {c} ) = {a} \\cdot {b} + {a} \\cdot {c} = {}",
            a * (b + c)
        ),
        format!("{} / 2 = {}", 2 * c + 1, decimal(c as f64 + 0.5, 1, comma)),
        format!("{a} - {b} \\times {c} = {}", a - b * c),
    ];
    lines.truncate(rng.usize(3..=5));
    lines
}

/// A right triangle at B.
fn pythagoras(rng: &mut Rng) -> Vec<String> {
    let triples = [(3, 4, 5), (5, 12, 13), (6, 8, 10), (8, 15, 17), (9, 12, 15)];
    let (a, b, c) = triples[rng.usize(..triples.len())];
    vec![
        format!("A B = {a}"),
        format!("B C = {b}"),
        "A C ^ { 2 } = A B ^ { 2 } + B C ^ { 2 }".into(),
        format!(
            "A C ^ {{ 2 }} = {a} ^ {{ 2 }} + {b} ^ {{ 2 }} = {}",
            a * a + b * b
        ),
        format!("A C = \\sqrt {{ {} }} = {c}", c * c),
        format!(
            "\\cos \\alpha = \\frac {{ A B }} {{ A C }} = {}",
            frac(a, c)
        ),
    ]
}

/// A differential equation and its solution.
fn differential_equation(rng: &mut Rng) -> Vec<String> {
    let k = rng.i64(1..=5);
    let y0 = rng.i64(1..=9);
    let times = |k: i64, s: &str| {
        if k == 1 {
            s.to_string()
        } else {
            format!("{k} {s}")
        }
    };
    if rng.bool() {
        vec![
            format!("y ' = - {}", times(k, "y")),
            format!("y ( t ) = {y0} e ^ {{ - {} }}", times(k, "t")),
            format!("y ( 0 ) = {y0}"),
        ]
    } else {
        vec![
            format!("y ' ' + {} = 0", times(k * k, "y")),
            format!(
                "y ( t ) = A \\cos ( {} ) + B \\sin ( {} )",
                times(k, "t"),
                times(k, "t")
            ),
        ]
    }
}

// Templates of `inksynth-math-2` (M8.11e), drawn only with that grammar:
// integrals with bounds and their differential, named functions written as
// whole names, Greek letters and capitals in fractions, which M8.11d reads
// poorly. Lines are definitions and identities with random names, so they
// need no computed value. Lines of a held-out prompt list are left out
// (see `held_out`).

/// A capital used as a quantity. `O` reads as a zero.
fn capital(rng: &mut Rng) -> &'static str {
    const CAPITALS: &[&str] = &[
        "A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "N", "P", "Q", "R", "S",
        "T", "U", "V", "W", "X", "Y", "Z",
    ];
    pick(rng, CAPITALS)
}

/// A Greek letter of vocabulary v1, as a quantity, the rarer ones of grammar
/// 1 twice as often.
fn greek(rng: &mut Rng) -> &'static str {
    const GREEK: &[&str] = &[
        "\\alpha",
        "\\beta",
        "\\gamma",
        "\\delta",
        "\\epsilon",
        "\\theta",
        "\\lambda",
        "\\mu",
        "\\rho",
        "\\sigma",
        "\\tau",
        "\\phi",
        "\\omega",
        "\\Delta",
        "\\Omega",
        // Twice: grammar 1 rarely writes them.
        "\\tau",
        "\\rho",
        "\\delta",
        "\\epsilon",
        "\\phi",
    ];
    pick(rng, GREEK)
}

/// A named function of vocabulary v1.
fn function(rng: &mut Rng) -> &'static str {
    pick(rng, &["\\sin", "\\cos", "\\tan", "\\ln", "\\log", "\\exp"])
}

/// An integrand in `v`.
fn integrand(rng: &mut Rng, v: &str) -> String {
    let k = rng.i64(2..=5);
    let n = rng.i64(2..=4);
    let g = greek(rng);
    match rng.usize(..12) {
        0 => format!("\\sin {v}"),
        1 => format!("\\cos ( {k} {v} )"),
        2 => format!("e ^ {{ - {v} }}"),
        3 => format!("\\frac {{ 1 }} {{ {v} }}"),
        4 => format!("{v} ^ {{ {n} }}"),
        5 => format!("f ( {v} )"),
        6 => format!("\\exp ( - {g} {v} )"),
        7 => format!("( {v} + {k} )"),
        8 => format!("\\sin ( \\omega {v} + \\phi )"),
        9 => format!("\\cos ^ {{ 2 }} {v}"),
        10 => format!("\\ln {v}"),
        _ => format!("{} ( {v} )", pick(rng, &["g", "h", "u", "p", "i"])),
    }
}

/// Integrals with bounds, their differential and a mean value.
fn integral_bounds(rng: &mut Rng) -> Vec<String> {
    let v = pick(rng, &["x", "x", "t", "t", "u", "s", "\\theta"]);
    let big = capital(rng);
    let (a, b) = match rng.usize(..10) {
        0 => ("0".to_string(), "1".to_string()),
        1 => ("0".to_string(), big.to_string()),
        2 => ("a".to_string(), "b".to_string()),
        3 => ("- \\pi".to_string(), "\\pi".to_string()),
        4 => ("0".to_string(), "\\frac { \\pi } { 2 }".to_string()),
        5 => ("1".to_string(), "e".to_string()),
        6 => ("0".to_string(), "+ \\infty".to_string()),
        7 => (format!("{v} _ {{ 1 }}"), format!("{v} _ {{ 2 }}")),
        8 => ("0".to_string(), "\\tau".to_string()),
        _ => ("0".to_string(), "2 \\pi".to_string()),
    };
    let f = integrand(rng, v);
    let name = capital(rng);
    let mut lines = vec![
        format!("{name} = \\int _ {{ {a} }} ^ {{ {b} }} {f} d {v}"),
        format!("\\int _ {{ {a} }} ^ {{ {b} }} {} d {v}", integrand(rng, v)),
        format!(
            "\\frac {{ 1 }} {{ {big} }} \\int _ {{ 0 }} ^ {{ {big} }} {} d {v}",
            integrand(rng, v)
        ),
        format!("\\int _ {{ {a} }} ^ {{ {b} }} \\frac {{ d {v} }} {{ {v} ^ {{ 2 }} }}"),
        format!("{} = [ F ( {v} ) ] _ {{ {a} }} ^ {{ {b} }}", capital(rng)),
    ];
    rng.shuffle(&mut lines);
    lines.truncate(rng.usize(2..=4));
    lines
}

/// Named functions: definitions, derivatives, inverse and second derivative.
fn named_functions(rng: &mut Rng) -> Vec<String> {
    let x = pick(rng, &["x", "x", "t", "u"]);
    let (a, b) = (rng.i64(2..=9), rng.i64(1..=9));
    let g = greek(rng);
    let f = pick(rng, &["f", "g", "h", "y"]);
    let amp = capital(rng);
    let base = pick(rng, &["2", "3", "5", "10", "a", "b"]);
    let mut lines = vec![
        format!("{f} ( {x} ) = \\ln ( {a} {x} + {b} )"),
        format!("{f} ' ( {x} ) = \\frac {{ {a} }} {{ {a} {x} + {b} }}"),
        format!("{f} ( {x} ) = \\exp ( - {g} {x} )"),
        format!("{f} ( {x} ) = {amp} \\sin ( \\omega {x} + \\phi )"),
        format!("{f} ' ( {x} ) = {amp} \\omega \\cos ( \\omega {x} + \\phi )"),
        format!("{f} ' ' ( {x} ) = - \\omega ^ {{ 2 }} {f} ( {x} )"),
        format!("\\log _ {{ {base} }} ( {x} {f} ) = \\log _ {{ {base} }} {x} + \\log _ {{ {base} }} {f}"),
        format!("\\tan {x} = \\frac {{ \\sin {x} }} {{ \\cos {x} }}"),
        format!("{f} ( {x} ) = \\tan ( {a} {x} )"),
        format!("{f} ( {x} ) = {amp} \\exp ( {a} {x} )"),
        format!("\\sin ^ {{ - 1 }} ( {x} ) + \\cos ^ {{ - 1 }} ( {x} ) = \\frac {{ \\pi }} {{ 2 }}"),
        format!("{} ( {g} ) = {}", function(rng), pick(rng, &["0", "1", "- 1", "\\frac { 1 } { 2 }"])),
        format!("\\exp ( {x} ) \\neq 0"),
        format!("{f} ( {x} ) = {} ^ {{ {a} }} {x}", function(rng)),
    ];
    rng.shuffle(&mut lines);
    lines.truncate(rng.usize(2..=4));
    lines
}

/// Greek letters as quantities, with capitals in fractions.
fn greek_quantities(rng: &mut Rng) -> Vec<String> {
    let mut lines = Vec::new();
    for _ in 0..rng.usize(2..=4) {
        let (g, h) = (greek(rng), greek(rng));
        let (p, q, r) = (capital(rng), capital(rng), capital(rng));
        let k = rng.i64(2..=9);
        lines.push(match rng.usize(..9) {
            0 => format!("{g} = \\frac {{ {p} }} {{ {q} }}"),
            1 => format!("{g} = \\frac {{ {p} {q} }} {{ {r} }}"),
            2 => format!("{g} = \\frac {{ {k} \\pi }} {{ {p} }}"),
            3 => format!("\\Delta {p} = {q} \\Delta {r}"),
            4 => format!("{g} = {h} {p}"),
            5 => format!("{g} _ {{ {k} }} = \\frac {{ {h} }} {{ \\sqrt {{ {k} }} }}"),
            6 => format!("{p} = \\frac {{ {g} {q} }} {{ {r} }}"),
            7 => format!("{g} ' = \\frac {{ \\pi }} {{ {k} }} - {h}"),
            _ => format!(
                "{p} = {q} {r} {} {g}",
                pick(rng, &["\\cos", "\\sin", "\\tan"])
            ),
        });
    }
    lines
}

/// Capitals in the numerator and the denominator of fractions.
fn capital_fractions(rng: &mut Rng) -> Vec<String> {
    let mut lines = Vec::new();
    for _ in 0..rng.usize(2..=4) {
        let (p, q, r, s) = (capital(rng), capital(rng), capital(rng), capital(rng));
        let x = unknown(rng);
        let k = rng.i64(2..=9);
        lines.push(match rng.usize(..8) {
            0 => format!("{x} = \\frac {{ {p} }} {{ {q} }}"),
            1 => format!("{x} = \\frac {{ 1 }} {{ {p} }}"),
            2 => format!("\\frac {{ {p} _ {{ 1 }} }} {{ {q} _ {{ 1 }} }} = \\frac {{ {p} _ {{ 2 }} }} {{ {q} _ {{ 2 }} }}"),
            3 => format!("\\frac {{ {p} {q} }} {{ {r} {s} }} = \\frac {{ {k} }} {{ {} }}", k + 1),
            4 => format!("{p} = \\frac {{ {q} ^ {{ 2 }} }} {{ {r} }}"),
            5 => format!("{p} = \\frac {{ {k} }} {{ {q} {r} }}"),
            6 => format!("{x} = \\frac {{ 1 }} {{ {k} \\pi \\sqrt {{ {p} {q} }} }}"),
            _ => format!("{p} = \\frac {{ {q} }} {{ {r} _ {{ {s} }} }}"),
        });
    }
    lines
}

/// Inequalities and conditions with Greek letters and `\neq`.
fn conditions(rng: &mut Rng) -> Vec<String> {
    let x = unknown(rng);
    let a = pick(rng, &["a", "b", "c", "0", "1", "2"]);
    let k = rng.i64(2..=9);
    let mut lines = vec![
        format!("| {x} - {a} | < \\delta"),
        format!("0 < \\epsilon < \\frac {{ 1 }} {{ {k} }}"),
        format!("{x} \\neq {a}"),
        "\\delta > 0".to_string(),
        format!("\\exp ( - {x} ) > 0"),
        format!("| f ( {x} ) - f ( {a} ) | < \\epsilon"),
        format!("{} \\neq {}", greek(rng), greek(rng)),
        format!("\\tau \\geq {k} \\rho"),
    ];
    rng.shuffle(&mut lines);
    lines.truncate(rng.usize(2..=4));
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use inkcommons_math::{LabelGraph, Symbol};
    use std::collections::{BTreeMap, BTreeSet};

    const LIMITS: Limits = Limits {
        max_depth: 4,
        max_symbols: 48,
    };

    #[test]
    fn every_template_parses_and_pages_cover_the_vocabulary() {
        let mut rng = Rng::with_seed(7);
        for (name, make) in TEMPLATES {
            for _ in 0..200 {
                for line in make(&mut rng) {
                    let row = latex::parse(&line).unwrap_or_else(|e| panic!("{name}: {line}: {e}"));
                    LabelGraph::from_tree(&row).validate().unwrap();
                }
            }
        }
        let mut seen = BTreeSet::new();
        let mut templates = BTreeSet::new();
        for _ in 0..6000 {
            let page = sample(&mut rng, LIMITS, None, Grammar::One);
            templates.insert(page.template);
            for row in &page.lines {
                assert!(row.symbol_count() <= LIMITS.max_symbols);
                assert!(depth(row) <= LIMITS.max_depth);
                let text = latex::canonical(row);
                assert_eq!(
                    latex::parse(&text).unwrap().without_spans(),
                    row.without_spans()
                );
                for s in LabelGraph::from_tree(row).symbols {
                    seen.insert(s.symbol.latex());
                }
            }
        }
        assert_eq!(templates.len(), GRAMMAR_1_TEMPLATES);
        // Grammar 1 writes every symbol of vocabulary v1, also \beta, \rho
        // and \sigma, whose first lines were formulas of real prompt lists.
        let missing: Vec<_> = inkcommons_math::Version::V1
            .symbols()
            .map(Symbol::latex)
            .filter(|l| !seen.contains(l))
            .collect();
        assert!(missing.is_empty(), "never sampled: {missing:?}");
    }

    /// The held-out list 4 (M8.11e) must stay unseen: no line the templates
    /// draw is one of its formulas, so neither synthetic training ink nor a
    /// LaTeX prior built from these lines contains them.
    #[test]
    fn templates_never_write_a_formula_of_the_held_out_list_four() {
        use inkcommons_eval::math_prompts;
        let four = math_prompts::list_in(math_prompts::LIST_ID, 4).unwrap();
        let held: BTreeSet<&str> = four.prompts.iter().map(|p| p.canonical.as_str()).collect();
        let mut found = BTreeSet::new();
        for seed in 0..4 {
            let mut rng = Rng::with_seed(4000 + seed);
            for (name, make) in Grammar::One.templates() {
                for _ in 0..2000 {
                    for line in make(&mut rng) {
                        let text = latex::canonical(&latex::parse(&line).unwrap());
                        if held.contains(text.as_str()) {
                            found.insert(format!("{name}: {text}"));
                        }
                    }
                }
            }
        }
        assert!(found.is_empty(), "held-out formulas drawn: {found:?}");
    }

    #[test]
    fn helpers_compute_and_format() {
        assert_eq!(frac(6, 4), r"\frac { 3 } { 2 }");
        assert_eq!(frac(-6, 4), r"- \frac { 3 } { 2 }");
        assert_eq!(frac(8, -4), "-2");
        assert_eq!(
            polynomial(&[1, -3, 0, 2], "x"),
            "x ^ { 3 } - 3 x ^ { 2 } + 2"
        );
        assert_eq!(polynomial(&[-1, 1], "t"), "- t + 1");
        assert_eq!(polynomial(&[0, 0], "t"), "0");
        assert_eq!(decimal(2.5, 1, true), "2 , 5");
    }

    #[test]
    fn worked_examples_reach_their_integer_answers() {
        let integer = |line: &str| {
            line.rsplit("= ")
                .next()
                .unwrap()
                .replace(" ", "")
                .parse::<i64>()
                .is_ok()
        };
        let mut rng = Rng::with_seed(1);
        for _ in 0..500 {
            // Solutions are drawn as integers, then the steps are derived.
            let lines = linear_equation(&mut rng);
            assert!(integer(lines.last().unwrap()), "{lines:?}");
            assert!(lines.windows(2).all(|w| w[0] != w[1]), "{lines:?}");
            let lines = quadratic_equation(&mut rng);
            let roots: Vec<_> = lines
                .iter()
                .filter(|l| {
                    l.contains("_ { 1 } =") || l.contains("_ { 2 } =") || l.contains("_ { 0 } =")
                })
                .collect();
            assert!(
                !roots.is_empty() && roots.iter().all(|l| integer(l)),
                "{lines:?}"
            );
            let lines = pythagoras(&mut rng);
            assert!(integer(&lines[4]), "{lines:?}");
        }
    }

    #[test]
    fn units_follow_a_non_breaking_space() {
        let line = "U = 6 ~ V";
        let row = latex::parse(line).unwrap();
        assert_eq!(spaced(line, &row), [3]);
        let mut rng = Rng::with_seed(5);
        let lines = physics(&mut rng);
        let units: Vec<_> = lines
            .iter()
            .map(|l| spaced(l, &latex::parse(l).unwrap()))
            .filter(|s| !s.is_empty())
            .collect();
        assert_eq!(units.len(), 3, "{lines:?}");
    }

    #[test]
    fn weights_choose_the_templates() {
        let names: Vec<&str> = template_names(Grammar::One).collect();
        let mut weights = vec![0.0; names.len()];
        let integral = names.iter().position(|n| *n == "integral").unwrap();
        weights[integral] = 2.0;
        let mut rng = Rng::with_seed(5);
        for _ in 0..20 {
            assert_eq!(
                sample(&mut rng, LIMITS, Some(&weights), Grammar::One).template,
                "integral"
            );
        }
        // Equal weights still reach every template.
        let even = vec![1.0; names.len()];
        let seen: std::collections::BTreeSet<&str> = (0..400)
            .map(|_| sample(&mut rng, LIMITS, Some(&even), Grammar::One).template)
            .collect();
        assert_eq!(seen.len(), names.len());
    }

    #[test]
    fn sampling_is_deterministic() {
        let run = |seed| {
            let mut rng = Rng::with_seed(seed);
            (0..30)
                .flat_map(|_| sample(&mut rng, LIMITS, None, Grammar::One).lines)
                .map(|row| latex::canonical(&row))
                .collect::<Vec<_>>()
        };
        assert_eq!(run(3), run(3));
        assert_ne!(run(3), run(4));
    }

    /// Grammar 3 (M8.12) draws every template, writes every symbol of
    /// vocabulary v2, keeps lines within the limits, never draws a held-out
    /// formula nor one of the diagnostic list 5, and names vocabulary v2;
    /// grammars 1 and 2 stay v1.
    #[test]
    fn grammar_three_covers_vocabulary_v2() {
        assert_eq!(Grammar::from_name(GRAMMAR_3), Some(Grammar::Three));
        assert_eq!(template_names(Grammar::Three).count(), TEMPLATES.len());
        assert_eq!(Grammar::One.vocabulary(), Version::V1);
        assert_eq!(Grammar::Two.vocabulary(), Version::V1);
        assert_eq!(Grammar::Three.vocabulary(), Version::V2);
        let held = held_out();
        let mut rng = Rng::with_seed(12);
        let (mut templates, mut seen) = (BTreeSet::new(), BTreeSet::new());
        for _ in 0..8000 {
            let page = sample(&mut rng, LIMITS, None, Grammar::Three);
            templates.insert(page.template);
            for row in &page.lines {
                assert!(row.symbol_count() <= LIMITS.max_symbols);
                assert!(depth(row) <= LIMITS.max_depth);
                let text = latex::canonical(row);
                assert!(!held.contains(&text), "held-out formula drawn: {text}");
                assert!(
                    !diagnostic_held_out().contains(&text),
                    "diagnostic formula drawn: {text}"
                );
                assert_eq!(
                    latex::parse(&text).unwrap().without_spans(),
                    row.without_spans()
                );
                for s in LabelGraph::from_tree(row).symbols {
                    seen.insert(s.symbol.latex());
                }
            }
        }
        let missing: Vec<_> = template_names(Grammar::Three)
            .filter(|t| !templates.contains(t))
            .collect();
        assert!(missing.is_empty(), "never drawn: {missing:?}");
        let missing: Vec<_> = Version::V2
            .symbols()
            .map(Symbol::latex)
            .filter(|l| !seen.contains(l))
            .collect();
        assert!(missing.is_empty(), "never sampled: {missing:?}");
    }

    #[test]
    fn no_grammar_writes_a_formula_of_list_six_or_seven() {
        use inkcommons_eval::math_prompts;
        // List 6 (the M8.17 test list) and list 7 (the M8.18d dev list).
        let six: BTreeSet<String> = [6, 7]
            .into_iter()
            .flat_map(|v| {
                math_prompts::list_in(math_prompts::LIST_ID, v)
                    .expect("known list")
                    .prompts
            })
            .flat_map(|p| {
                [
                    inkcommons_eval::heldout::key(&p.canonical),
                    inkcommons_eval::heldout::canonical(&p.latex).unwrap_or_default(),
                ]
            })
            .collect();
        assert!(six.len() >= 340);
        for grammar in [Grammar::One, Grammar::Two, Grammar::Three] {
            for x_as_z in [0., 0.5] {
                let mut rng = Rng::with_seed(17);
                for _ in 0..3000 {
                    let page = sample_with(&mut rng, LIMITS, None, grammar, x_as_z);
                    for row in &page.lines {
                        let key = inkcommons_eval::heldout::key(&latex::canonical(row));
                        assert!(!six.contains(&key), "{grammar:?}: {key}");
                    }
                }
            }
        }
    }

    /// M8.18: a zero parametric share draws the pages of `sample_with`; a
    /// share of one gives only parametric pages: two or three rows
    /// `v ( p ) = …` of one parameter, t or s, exactly one a fraction, none a
    /// held-out formula.
    #[test]
    fn parametric_zero_draws_the_pages_of_before_and_one_only_parametric_rows() {
        for grammar in [Grammar::One, Grammar::Two, Grammar::Three] {
            let (mut a, mut b) = (Rng::with_seed(5), Rng::with_seed(5));
            for _ in 0..300 {
                let p = sample_with(&mut a, LIMITS, None, grammar, 0.);
                let q = sample_parametric(&mut b, LIMITS, None, grammar, 0., 0.);
                assert_eq!(p.template, q.template);
                assert_eq!(p.lines, q.lines);
            }
        }
        let held = inkcommons_eval::heldout::math_formulas();
        let mut rng = Rng::with_seed(6);
        let mut parameters = BTreeSet::new();
        let mut sizes = BTreeSet::new();
        for _ in 0..2000 {
            let page = sample_parametric(&mut rng, LIMITS, None, Grammar::One, 0., 1.);
            assert_eq!(page.template, PARAMETRIC);
            let texts: Vec<String> = page.lines.iter().map(latex::canonical).collect();
            for text in &texts {
                assert!(
                    !held.contains(&inkcommons_eval::heldout::key(text)),
                    "{text}"
                );
            }
            let p = texts[0].split(' ').nth(2).unwrap().to_string();
            assert!(p == "t" || p == "s", "{texts:?}");
            for text in &texts {
                let words: Vec<&str> = text.split(' ').collect();
                assert_eq!(&words[1..5], &["(", p.as_str(), ")", "="], "{text}");
            }
            if texts.len() == page.lines.len() && texts.len() >= 2 {
                let fractions = texts.iter().filter(|t| t.contains("\\frac")).count();
                assert!(fractions <= 1, "{texts:?}");
            }
            parameters.insert(p);
            sizes.insert(texts.len());
        }
        assert_eq!(parameters.len(), 2);
        assert!(sizes.contains(&2) && sizes.contains(&3), "{sizes:?}");
    }

    #[test]
    fn x_to_z_renames_the_letter_and_keeps_command_names() {
        assert_eq!(x_to_z("2 x + 1 = 0"), "2 z + 1 = 0");
        assert_eq!(x_to_z("\\exp(x) + \\max(x, 1)"), "\\exp(z) + \\max(z, 1)");
        assert_eq!(x_to_z("x^{2} - xy"), "z^{2} - zy");
        assert_eq!(x_to_z("\\frac{x}{2}"), "\\frac{z}{2}");
    }

    #[test]
    fn x_as_z_zero_draws_the_pages_of_sample_and_one_leaves_no_x() {
        let (mut a, mut b) = (Rng::with_seed(5), Rng::with_seed(5));
        for _ in 0..300 {
            let p = sample(&mut a, LIMITS, None, Grammar::One);
            let q = sample_with(&mut b, LIMITS, None, Grammar::One, 0.);
            assert_eq!(p.template, q.template);
            assert_eq!(p.lines, q.lines);
        }
        let held = inkcommons_eval::heldout::math_formulas();
        let mut rng = Rng::with_seed(6);
        let mut z = 0;
        for _ in 0..2000 {
            let page = sample_with(&mut rng, LIMITS, None, Grammar::One, 1.);
            for row in &page.lines {
                let text = latex::canonical(row);
                assert!(!held.contains(&inkcommons_eval::heldout::key(&text)));
                if page.template != "physics" {
                    assert!(!text.split(' ').any(|t| t == "x"), "{text}");
                }
                z += text.split(' ').filter(|t| *t == "z").count();
            }
        }
        assert!(z > 2000, "{z}");
    }

    #[test]
    fn grammar_two_draws_every_template_covers_the_targets_and_no_held_out_formula() {
        assert_eq!(Grammar::from_name(GRAMMAR_2), Some(Grammar::Two));
        assert_eq!(Grammar::from_name("inksynth-math-9"), None);
        assert_eq!(template_names(Grammar::One).count(), GRAMMAR_1_TEMPLATES);
        assert_eq!(template_names(Grammar::Two).count(), GRAMMAR_2_TEMPLATES);
        let held = held_out();
        assert_eq!(held.len(), 40 + 40 + 40 + 60);
        assert_eq!(diagnostic_held_out().len(), 59);
        let mut rng = Rng::with_seed(11);
        let (mut templates, mut tokens) = (BTreeSet::new(), BTreeMap::new());
        let mut lines = 0;
        for _ in 0..4000 {
            let page = sample(&mut rng, LIMITS, None, Grammar::Two);
            templates.insert(page.template);
            for row in &page.lines {
                let text = latex::canonical(row);
                assert!(!held.contains(&text), "held-out formula drawn: {text}");
                lines += 1;
                for t in text.split_whitespace().collect::<BTreeSet<_>>() {
                    *tokens.entry(t.to_string()).or_insert(0usize) += 1;
                }
            }
        }
        let missing: Vec<_> = template_names(Grammar::Two)
            .filter(|t| !templates.contains(t))
            .collect();
        assert!(missing.is_empty(), "never drawn: {missing:?}");
        // The symbols grammar 1 rarely writes (fd750952's census: under 0.2 %
        // of lines each) are now in at least 1 % of lines.
        for t in [
            r"\int",
            r"\sin",
            r"\cos",
            r"\tan",
            r"\ln",
            r"\log",
            r"\exp",
            r"\tau",
            r"\rho",
            r"\delta",
            r"\epsilon",
            r"\neq",
            r"\omega",
            r"\phi",
        ] {
            let n = tokens.get(t).copied().unwrap_or(0);
            assert!(n * 100 >= lines, "{t}: {n} of {lines} lines");
        }
    }

    #[test]
    fn no_grammar_writes_a_formula_of_a_real_prompt_list() {
        // The overlap M8.16 found: grammar 1 wrote 6 test formulas of list 5.
        let held = inkcommons_eval::heldout::math_formulas();
        for grammar in [Grammar::One, Grammar::Two, Grammar::Three] {
            let mut rng = Rng::with_seed(8120);
            let mut tokens = BTreeSet::new();
            for _ in 0..4000 {
                for row in sample(&mut rng, LIMITS, None, grammar).lines {
                    let text = latex::canonical(&row);
                    assert!(!held.contains(&text), "{grammar:?}: {text}");
                    tokens.extend(text.split_whitespace().map(str::to_string));
                }
            }
            // Every grammar writes them, in lines of no real prompt list.
            for t in [r"\beta", r"\rho", r"\sigma"] {
                assert!(tokens.contains(t), "{grammar:?} never writes {t}");
            }
        }
    }
}
