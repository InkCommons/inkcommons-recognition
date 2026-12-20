//! Templates of `inksynth-math-3` (M8.12): the symbols of vocabulary v2
//! (ADR 0039) as French secondary school and first-year university write
//! them. Like grammar 1, each page is a short piece of coherent mathematics
//! whose values are computed, so every line is true: vectors with their
//! coordinates, intervals and sets, equivalences, partial derivatives,
//! double integrals, arc functions, Greek quantities of physics, complex
//! conjugates and means, algorithms with assignment arrows, factorial
//! values, probabilities of events, and (a niche family, weighted low)
//! transfer functions of control engineering; since amendment 1 of ADR 0039,
//! number sets, complex arguments (`\arg`) and limits named ℓ.
//!
//! French conventions: coordinates and interval bounds are separated by `;`
//! (`( 2 ; - 1 )`, `] 0 ; 1 [`), decimals use a comma, units follow a
//! non-breaking space (`~`). Vectors are written with an arrow; `\vec`
//! (one letter) and `\overrightarrow` (two points) are the two spellings of
//! one label. Quantified sentences are a separate family.

use super::{decimal, frac, nonzero, pick, unknown};
use fastrand::Rng;

/// `( a ; b )` with signed integers.
fn pair(a: i64, b: i64) -> String {
    format!("( {} ; {} )", signed(a), signed(b))
}

/// An integer with its sign as a separate token: `- 3`.
fn signed(n: i64) -> String {
    if n < 0 {
        format!("- {}", -n)
    } else {
        n.to_string()
    }
}

/// `a x` or `- x` or `+ 3 y` as a term after others (`first` false) or alone.
fn term(c: i64, v: &str, first: bool) -> String {
    let sign = match (c < 0, first) {
        (true, _) => "- ",
        (false, true) => "",
        (false, false) => "+ ",
    };
    match c.abs() {
        0 => String::new(),
        1 if !v.is_empty() => format!("{sign}{v}"),
        a if v.is_empty() => format!("{sign}{a}"),
        a => format!("{sign}{a} {v}"),
    }
}

/// `p \vec { u } + q \vec { v }`, terms with a zero coefficient left out.
fn combination(p: i64, u: &str, q: i64, v: &str) -> String {
    let first = term(p, u, true);
    let second = term(q, v, first.is_empty());
    [first, second]
        .into_iter()
        .filter(|t| !t.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Two distinct capitals for points.
fn points(rng: &mut Rng, n: usize) -> Vec<&'static str> {
    const POINTS: &[&str] = &[
        "A", "B", "C", "D", "E", "F", "M", "N", "P", "Q", "R", "S", "I", "H", "K", "L",
    ];
    let mut out: Vec<&str> = Vec::new();
    while out.len() < n {
        let p = pick(rng, POINTS);
        if !out.contains(&p) {
            out.push(p);
        }
    }
    out
}

/// A vector by its name: one letter with `\vec`.
fn vector(name: &str) -> String {
    format!("\\vec {{ {name} }}")
}

/// The vector between two points.
fn arrow(a: &str, b: &str) -> String {
    format!("\\overrightarrow {{ {a} {b} }}")
}

/// `\lVert x \rVert`.
fn norm(x: &str) -> String {
    format!("\\lVert {x} \\rVert")
}

/// A square root of `n` in lowest terms: `5`, `2 \sqrt { 3 }`, `\sqrt { 7 }`.
fn root(n: i64) -> String {
    let mut k = (n as f64).sqrt() as i64 + 1;
    while k > 1 {
        if n % (k * k) == 0 {
            let rest = n / (k * k);
            return if rest == 1 {
                k.to_string()
            } else {
                format!("{k} \\sqrt {{ {rest} }}")
            };
        }
        k -= 1;
    }
    format!("\\sqrt {{ {n} }}")
}

/// Points with coordinates, the vector between them, Chasles, a distance.
pub(super) fn vectors_plane(rng: &mut Rng) -> Vec<String> {
    let p = points(rng, 4);
    let (a, b, c, e) = (p[0], p[1], p[2], p[3]);
    let xy = |rng: &mut Rng| (rng.i64(-6..=6), rng.i64(-6..=6));
    let ((xa, ya), (xb, yb), (xc, yc)) = (xy(rng), xy(rng), xy(rng));
    let (dx, dy) = (xb - xa, yb - ya);
    let mut lines = vec![
        format!("{a} {}", pair(xa, ya)),
        format!("{b} {}", pair(xb, yb)),
        format!("{} {}", arrow(a, b), pair(dx, dy)),
    ];
    if dx != 0 || dy != 0 {
        let n = dx * dx + dy * dy;
        lines.push(if rng.bool() {
            format!(
                "{a} {b} = \\sqrt {{ {} ^ {{ 2 }} + {} ^ {{ 2 }} }} = {}",
                paren(dx),
                paren(dy),
                root(n)
            )
        } else {
            format!("{} = {}", norm(&arrow(a, b)), root(n))
        });
    }
    match rng.usize(..3) {
        0 => {
            lines.push(format!("{c} {}", pair(xc, yc)));
            lines.push(format!(
                "{} + {} = {}",
                arrow(a, b),
                arrow(b, c),
                arrow(a, c)
            ));
            lines.push(format!("{} {}", arrow(a, c), pair(xc - xa, yc - ya)));
        }
        1 => {
            // Midpoint with even sums.
            let (xm, ym) = (xa + 2 * rng.i64(-3..=3), ya + 2 * rng.i64(-3..=3));
            let (xd, yd) = (2 * xm - xa, 2 * ym - ya);
            let m = if [a, b, e].contains(&"I") { "J" } else { "I" };
            lines.push(format!("{m} {}", pair(xm, ym)));
            lines.push(format!("{} = {}", arrow(a, m), arrow(m, e)));
            lines.push(format!("{e} {}", pair(xd, yd)));
        }
        _ => {
            lines.push(format!("{} = - {}", arrow(b, a), arrow(a, b)));
            lines.push(format!("\\overleftarrow {{ {a} {b} }} = - {}", arrow(a, b)));
            lines.push(format!("{} + {} = \\vec {{ 0 }}", arrow(a, b), arrow(b, a)));
        }
    }
    lines
}

/// `( - 3 )` for a negative number in a sum of squares, else the number.
fn paren(n: i64) -> String {
    if n < 0 {
        format!("( - {} )", -n)
    } else {
        n.to_string()
    }
}

/// Coordinates, linear combinations, the scalar product, orthogonality and
/// collinearity of two vectors.
pub(super) fn vectors_algebra(rng: &mut Rng) -> Vec<String> {
    let names = pick(rng, &["u v", "u v", "a b", "v w"]);
    let (n1, n2) = names.split_once(' ').expect("two names");
    let (u, v) = (vector(n1), vector(n2));
    let (a, b) = (nonzero(rng, -5..=5), rng.i64(-5..=5));
    // Half of the pages: orthogonal vectors.
    let (c, d) = if rng.bool() {
        let k = nonzero(rng, -2..=2);
        (-b * k, a * k)
    } else {
        (rng.i64(-5..=5), nonzero(rng, -5..=5))
    };
    let dot = a * c + b * d;
    let mut lines = vec![
        format!("{u} {}", pair(a, b)),
        format!("{v} {}", pair(c, d)),
        format!(
            "{u} \\cdot {v} = {} \\times {} + {} \\times {} = {}",
            signed(a),
            paren(c),
            signed(b),
            paren(d),
            signed(dot)
        ),
    ];
    if dot == 0 {
        lines.push(format!("{u} \\perp {v}"));
    }
    let n = a * a + b * b;
    lines.push(match rng.usize(..3) {
        0 => format!("{} ^ {{ 2 }} = {}", norm(&u), n),
        1 => format!("{} = {}", norm(&u), root(n)),
        _ => format!("{u} \\cdot {u} = {}", n),
    });
    let (p, q) = (nonzero(rng, -3..=3), nonzero(rng, -3..=3));
    let w = pick(rng, &["w", "t", "z"]);
    lines.push(format!("{} = {}", vector(w), combination(p, &u, q, &v)));
    lines.push(format!(
        "{} {}",
        vector(w),
        pair(p * a + q * c, p * b + q * d)
    ));
    if rng.usize(..3) == 0 {
        // Unit vectors of an orthonormal basis.
        lines.push(format!(
            "{u} = {}",
            combination(a, "\\vec { \\imath }", b, "\\vec { \\jmath }")
        ));
    }
    lines
}

/// Vector laws of mechanics and electricity, with computed magnitudes.
pub(super) fn vectors_physics(rng: &mut Rng) -> Vec<String> {
    let mut lines = Vec::new();
    match rng.usize(..4) {
        0 => {
            let m = rng.i64(2..=9);
            lines.push(format!("{} = m {}", vector("P"), vector("g")));
            lines.push(format!("{} = m g", norm(&vector("P"))));
            lines.push(format!(
                "P = {m} \\times 9{{,}}8 = {}~N",
                decimal(m as f64 * 9.8, 1, true)
            ));
        }
        1 => {
            let (m, a) = (rng.i64(2..=9), rng.i64(2..=6));
            lines.push(format!("\\sum {} = m {}", vector("F"), vector("a")));
            lines.push(format!("F = m a = {m} \\times {a} = {}~N", m * a));
            lines.push(format!("{} = {} {}", vector("F"), m * a, vector("\\imath")));
        }
        2 => {
            lines.push(format!("{} = q {}", vector("F"), vector("E")));
            lines.push(format!("{} = m {}", vector("p"), vector("v")));
            lines.push(format!(
                "{} = \\frac {{ d {} }} {{ d t }}",
                vector("v"),
                arrow("O", "M")
            ));
            lines.push(format!(
                "{} = \\frac {{ d {} }} {{ d t }}",
                vector("a"),
                vector("v")
            ));
        }
        _ => {
            lines.push(format!(
                "{} = {} \\wedge {}",
                vector("M"),
                arrow("O", "A"),
                vector("F")
            ));
            lines.push(format!(
                "{} = q {} \\wedge {}",
                vector("F"),
                vector("v"),
                vector("B")
            ));
            let (x, y) = (rng.i64(1..=5), rng.i64(1..=5));
            lines.push(format!(
                "{} = {}",
                arrow("O", "M"),
                combination(x, "\\vec { e } _ { x }", y, "\\vec { e } _ { y }")
            ));
        }
    }
    if rng.usize(..4) == 0 {
        // Some textbooks underline vectors.
        lines.push("\\underline { F } = m \\underline { a }".to_string());
    }
    lines
}

/// Intervals, unions and intersections, inclusion, solution sets.
pub(super) fn sets(rng: &mut Rng) -> Vec<String> {
    // Four distinct bounds a < b < c < d.
    let mut v: Vec<i64> = Vec::new();
    while v.len() < 4 {
        let n = rng.i64(-6..=6);
        if !v.contains(&n) {
            v.push(n);
        }
    }
    v.sort_unstable();
    let (a, b, c, d) = (v[0], v[1], v[2], v[3]);
    let x = unknown(rng);
    let (p, q) = (pick(rng, &["A", "I", "E"]), pick(rng, &["B", "J", "F"]));
    let mut lines = vec![
        format!("{p} = [ {} ; {} ]", signed(a), signed(c)),
        format!("{q} = ] {} ; {} [", signed(b), signed(d)),
        format!("{p} \\cap {q} = ] {} ; {} ]", signed(b), signed(c)),
        format!("{p} \\cup {q} = [ {} ; {} [", signed(a), signed(d)),
    ];
    // Two of the five follow-ups, so that membership and complements are
    // not rare.
    let first = rng.usize(..5);
    let second = (first + rng.usize(1..5)) % 5;
    for branch in [first, second] {
        match branch {
            0 => {
                lines.push(format!("{} \\in {p}", signed(a)));
                lines.push(format!("{} \\notin {q}", signed(b)));
            }
            1 => {
                lines.push(format!("{q} \\ni {}", signed(c)));
                lines.push(format!("{q} \\not\\ni {}", signed(d)));
            }
            2 => {
                lines.push(format!("[ {} ; {} ] \\subset {p}", signed(a), signed(b)));
                lines.push(format!("{p} \\cap {q} \\subseteq {p}"));
            }
            3 => {
                // Complement in a reference interval.
                lines.push(format!("E = [ {} ; {} ]", signed(a), signed(d)));
                lines.push(format!(
                    "\\complement _ {{ E }} {p} = ] {} ; {} ]",
                    signed(c),
                    signed(d)
                ));
            }
            _ => {
                // Set-builder notation and a solution set.
                let (r, s) = (rng.i64(-5..=-1), rng.i64(1..=5));
                lines.push(format!(
                    "{x} ^ {{ 2 }} {} = 0",
                    [term(-(r + s), x, false), term(r * s, "", false)]
                        .into_iter()
                        .filter(|t| !t.is_empty())
                        .collect::<Vec<_>>()
                        .join(" ")
                ));
                lines.push(format!("S = \\{{ {} ; {} \\}}", signed(r), s));
                lines.push(format!(
                    "[ {} ; + \\infty [ = \\{{ {x} : {x} \\geq {} \\}}",
                    signed(a),
                    signed(a)
                ));
            }
        }
    }
    lines
}

/// Equations and inequalities solved by equivalence, with implications.
pub(super) fn equivalences(rng: &mut Rng) -> Vec<String> {
    let x = unknown(rng);
    let (a, s) = (rng.i64(2..=9), rng.i64(-9..=9));
    let b = rng.i64(-9..=9);
    let c = a * s + b;
    let mut lines = vec![
        format!(
            "{} = {} \\Leftrightarrow {a} {x} = {}",
            combination(a, x, b, ""),
            signed(c),
            signed(c - b)
        ),
        format!("\\Leftrightarrow {x} = {}", signed(s)),
    ];
    let k = rng.i64(1..=9);
    lines.push(match rng.usize(..3) {
        0 => format!("{x} > {k} \\Rightarrow {x} ^ {{ 2 }} > {}", k * k),
        1 => format!("{x} ^ {{ 2 }} = {} \\Leftarrow {x} = {k}", k * k),
        _ => format!("\\neg ( {x} > {k} ) \\Leftrightarrow {x} \\leq {k}"),
    });
    if rng.bool() {
        lines.push(format!("{x} \\in ] {} ; + \\infty [", signed(s)));
    }
    if rng.bool() {
        // Light quantified lines; the quantified-sentence family is richer.
        let m = rng.i64(1..=4);
        lines.push(match rng.usize(..3) {
            0 => format!("\\forall {x} \\in [ 0 ; 1 ] , {x} ^ {{ 2 }} \\leq {x}"),
            1 => format!(
                "\\exists {x} \\in [ {m} ; {} ] , {x} ^ {{ 2 }} = {}",
                m + 1,
                m * m
            ),
            _ => format!(
                "\\nexists {x} \\in ] 0 ; 1 [ , {x} ^ {{ 2 }} = {}",
                (m + 1) * (m + 1)
            ),
        });
    }
    lines
}

/// Partial derivatives of a polynomial in two variables, computed.
pub(super) fn partial_derivatives(rng: &mut Rng) -> Vec<String> {
    let (a, b, c) = (nonzero(rng, -5..=5), nonzero(rng, -5..=5), rng.i64(-9..=9));
    let f = pick(rng, &["f", "g", "h"]);
    let rest = [term(b, "y ^ { 3 }", false), term(c, "x", false)]
        .into_iter()
        .filter(|t| !t.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let mut lines = vec![
        format!("{f} ( x , y ) = {} {rest}", term(a, "x ^ { 2 } y", true)),
        format!(
            "\\frac {{ \\partial {f} }} {{ \\partial x }} = {} {}",
            term(2 * a, "x y", true),
            term(c, "", false)
        ),
        format!(
            "\\frac {{ \\partial {f} }} {{ \\partial y }} = {} {}",
            term(a, "x ^ { 2 }", true),
            term(3 * b, "y ^ { 2 }", false)
        ),
    ];
    if rng.bool() {
        lines.push(format!(
            "\\frac {{ \\partial ^ {{ 2 }} {f} }} {{ \\partial x ^ {{ 2 }} }} = {}",
            term(2 * a, "y", true)
        ));
    } else {
        lines.push(format!(
            "\\frac {{ \\partial ^ {{ 2 }} {f} }} {{ \\partial y \\partial x }} = {}",
            term(2 * a, "x", true)
        ));
    }
    lines.iter().map(|l| l.trim_end().to_string()).collect()
}

/// Double integrals over a rectangle, computed by Fubini.
pub(super) fn double_integrals(rng: &mut Rng) -> Vec<String> {
    let (a, b) = (rng.i64(1..=5), rng.i64(1..=5));
    let d = pick(rng, &["D", "R", "\\Delta"]);
    let mut lines = vec![format!("{d} = [ 0 ; {a} ] \\times [ 0 ; {b} ]")];
    match rng.usize(..3) {
        0 => {
            lines.push(format!(
                "\\iint _ {{ {d} }} d x d y = {a} \\times {b} = {}",
                a * b
            ));
        }
        1 => {
            lines.push(format!(
                "\\iint _ {{ {d} }} x y d x d y = \\int _ {{ 0 }} ^ {{ {a} }} x d x \\times \\int _ {{ 0 }} ^ {{ {b} }} y d y"
            ));
            lines.push(format!(
                "= {} \\times {} = {}",
                frac(a * a, 2),
                frac(b * b, 2),
                frac(a * a * b * b, 4)
            ));
        }
        _ => {
            lines.push(format!(
                "\\iint _ {{ {d} }} ( x + y ) d x d y = {}",
                frac(a * a * b + a * b * b, 2)
            ));
        }
    }
    lines
}

/// Values, derivatives and identities of the arc functions.
pub(super) fn arc_functions(rng: &mut Rng) -> Vec<String> {
    const VALUES: &[&str] = &[
        "\\arcsin ( 0 ) = 0",
        "\\arcsin ( 1 ) = \\frac { \\pi } { 2 }",
        "\\arcsin ( \\frac { 1 } { 2 } ) = \\frac { \\pi } { 6 }",
        "\\arccos ( 0 ) = \\frac { \\pi } { 2 }",
        "\\arccos ( 1 ) = 0",
        "\\arccos ( - 1 ) = \\pi",
        "\\arccos ( \\frac { 1 } { 2 } ) = \\frac { \\pi } { 3 }",
        "\\arctan ( 1 ) = \\frac { \\pi } { 4 }",
        "\\arctan ( 0 ) = 0",
        "\\arctan ( \\sqrt { 3 } ) = \\frac { \\pi } { 3 }",
        "\\arcsin ( \\frac { \\sqrt { 2 } } { 2 } ) = \\frac { \\pi } { 4 }",
    ];
    const RULES: &[&str] = &[
        "\\arctan ' ( x ) = \\frac { 1 } { 1 + x ^ { 2 } }",
        "( \\arcsin x ) ' = \\frac { 1 } { \\sqrt { 1 - x ^ { 2 } } }",
        "( \\arccos x ) ' = - \\frac { 1 } { \\sqrt { 1 - x ^ { 2 } } }",
        "\\cos ( \\arcsin x ) = \\sqrt { 1 - x ^ { 2 } }",
        "\\sin ( \\arccos x ) = \\sqrt { 1 - x ^ { 2 } }",
        "\\arcsin x + \\arccos x = \\frac { \\pi } { 2 }",
        "\\int _ { 0 } ^ { 1 } \\frac { d x } { 1 + x ^ { 2 } } = \\arctan ( 1 ) = \\frac { \\pi } { 4 }",
        "\\tan ( \\arctan x ) = x",
    ];
    let mut lines: Vec<String> = Vec::new();
    for _ in 0..rng.usize(2..=3) {
        let line = pick(rng, VALUES).to_string();
        if !lines.contains(&line) {
            lines.push(line);
        }
    }
    let rule = pick(rng, RULES).to_string();
    lines.push(rule);
    lines
}

/// Greek letters of vocabulary v2 in the formulas where they are usual.
pub(super) fn greek_v2(rng: &mut Rng) -> Vec<String> {
    let mut lines = Vec::new();
    for _ in 0..rng.usize(2..=3) {
        let (k, n) = (rng.i64(2..=9), rng.i64(2..=6));
        let line = match rng.usize(..12) {
            0 => "\\Phi = B S \\cos \\theta".to_string(),
            1 => format!("\\eta = \\frac {{ P _ {{ u }} }} {{ P _ {{ a }} }} = {}", frac(k, 10)),
            2 => "\\nu = \\frac { c } { \\lambda }".to_string(),
            3 => format!("\\Gamma ( {n} ) = {}", (1..n).product::<i64>()),
            4 => "\\zeta ( 2 ) = \\frac { \\pi ^ { 2 } } { 6 }".to_string(),
            5 => format!("\\xi _ {{ {k} }} = \\frac {{ \\psi _ {{ {k} }} }} {{ \\kappa }}"),
            6 => "\\chi ^ { 2 } = \\sum _ { i } \\frac { ( O _ { i } - E _ { i } ) ^ { 2 } } { E _ { i } }".to_string(),
            7 => format!("\\Delta \\Theta = {k} \\vartheta"),
            8 => "\\Psi ( x , t ) = \\psi ( x ) \\varphi ( t )".to_string(),
            9 => format!("\\Lambda = {k} \\iota + \\upsilon"),
            10 => "\\Xi = \\varrho \\varsigma + \\varpi".to_string(),
            _ => format!("\\Upsilon _ {{ {n} }} = {k} \\eta"),
        };
        if !lines.contains(&line) {
            lines.push(line);
        }
    }
    lines
}

/// Complex conjugates and means: the overline.
pub(super) fn overlines(rng: &mut Rng) -> Vec<String> {
    let (a, b) = (rng.i64(-6..=6), nonzero(rng, -6..=6));
    let z = pick(rng, &["z", "w"]);
    let im = |b: i64| term(b, "i", false);
    let mut lines = vec![
        format!("{z} = {} {}", signed(a), im(b)),
        format!("\\overline {{ {z} }} = {} {}", signed(a), im(-b)),
        format!("{z} \\overline {{ {z} }} = {}", a * a + b * b),
    ];
    if rng.bool() {
        lines.push(format!(
            "\\overline {{ {z} _ {{ 1 }} + {z} _ {{ 2 }} }} = \\overline {{ {z} _ {{ 1 }} }} + \\overline {{ {z} _ {{ 2 }} }}"
        ));
    } else {
        let n = rng.usize(3..=5);
        let xs: Vec<i64> = (0..n).map(|_| rng.i64(5..=20)).collect();
        let sum: i64 = xs.iter().sum();
        let list = xs
            .iter()
            .map(i64::to_string)
            .collect::<Vec<_>>()
            .join(" + ");
        lines.push(format!(
            "\\overline {{ x }} = \\frac {{ {list} }} {{ {n} }} = {}",
            frac(sum, n as i64)
        ));
    }
    lines
}

/// Algorithms: assignments with `\leftarrow`, traced; equivalent statements
/// and a ratio with `:`.
pub(super) fn algorithms(rng: &mut Rng) -> Vec<String> {
    let (s0, step) = (rng.i64(0..=3), rng.i64(1..=4));
    let mut lines = vec![
        format!("s \\leftarrow {s0}"),
        "i \\leftarrow 1".to_string(),
        format!("s \\leftarrow s + {step} i"),
        "i \\leftarrow i + 1".to_string(),
    ];
    let n = rng.i64(2..=4);
    let total = s0 + step * n * (n + 1) / 2;
    lines.push(format!("i = {} \\Rightarrow s = {total}", n + 1));
    match rng.usize(..3) {
        0 => {
            let (p, q) = (rng.i64(1..=5), rng.i64(1..=5));
            lines.push(format!("{p} : {q} = {}", frac(p, q)));
        }
        1 => lines.push("A \\leftrightarrow B".to_string()),
        _ => lines.push(format!(
            "u _ {{ n + 1 }} \\leftarrow {} u _ {{ n }}",
            rng.i64(2..=5)
        )),
    }
    lines
}

/// Factorials with their values, digits before `!` far more often than
/// letters (a written `9 !` must not read as `y !`): values up to `9 !`,
/// ratios, the recurrence, and the binomial coefficient.
pub(super) fn factorial_values(rng: &mut Rng) -> Vec<String> {
    let fact = |m: i64| (1..=m).product::<i64>();
    let mut lines = Vec::new();
    for _ in 0..rng.usize(3..=4) {
        let n = rng.i64(2..=9);
        let line = match rng.usize(..10) {
            0..=2 => format!("{n} ! = {}", fact(n)),
            3 => {
                let m = rng.i64(1..n);
                format!("\\frac {{ {n} ! }} {{ {m} ! }} = {}", fact(n) / fact(m))
            }
            4 => format!("{n} ! = {n} \\times {} !", n - 1),
            5 => {
                let k = rng.i64(1..n);
                format!(
                    "\\frac {{ {n} ! }} {{ {k} ! \\times {} ! }} = {}",
                    n - k,
                    fact(n) / (fact(k) * fact(n - k))
                )
            }
            6 => "0 ! = 1".to_string(),
            7 => "( n + 1 ) ! = ( n + 1 ) \\times n !".to_string(),
            8 => "\\frac { n ! } { k ! ( n - k ) ! }".to_string(),
            _ => format!(
                "u _ {{ n }} = \\frac {{ {} ^ {{ n }} }} {{ n ! }}",
                rng.i64(2..=5)
            ),
        };
        if !lines.contains(&line) {
            lines.push(line);
        }
    }
    lines
}

/// Events and probabilities: intersection, union, complement (overline),
/// conditional probability and independence, with fractions that agree.
pub(super) fn probability(rng: &mut Rng) -> Vec<String> {
    let (a, b) = pick2(rng, &[("A", "B"), ("A", "B"), ("E", "F"), ("A", "C")]);
    let d = pick(rng, &["10", "20", "100"]).parse::<i64>().unwrap();
    let pa = rng.i64(1..d);
    let pb_a = rng.i64(1..d);
    let pab = pa * pb_a; // over d * d
    let dd = d * d;
    // P ( B ) at least P ( A \cap B ), and P ( A \cup B ) at most 1.
    let low = (pab + d - 1) / d;
    let pb = rng.i64(low..=(d - 1).min(d - pa + pab / d));
    let pf = |n: i64, q: i64| frac(n, q);
    let mut lines = vec![
        format!("P ( {a} ) = {}", pf(pa, d)),
        format!(
            "P ( \\overline {{ {a} }} ) = 1 - P ( {a} ) = {}",
            pf(d - pa, d)
        ),
        format!("P _ {{ {a} }} ( {b} ) = {}", pf(pb_a, d)),
        format!(
            "P ( {a} \\cap {b} ) = P ( {a} ) \\times P _ {{ {a} }} ( {b} ) = {}",
            pf(pab, dd)
        ),
    ];
    match rng.usize(..3) {
        0 => {
            let union = pa * d + pb * d - pab;
            lines.push(format!("P ( {b} ) = {}", pf(pb, d)));
            lines.push(format!(
                "P ( {a} \\cup {b} ) = P ( {a} ) + P ( {b} ) - P ( {a} \\cap {b} ) = {}",
                pf(union, dd)
            ));
        }
        1 => {
            lines.push(format!("P ( {b} ) = {}", pf(pb, d)));
            lines.push(format!(
                "P _ {{ {b} }} ( {a} ) = \\frac {{ P ( {a} \\cap {b} ) }} {{ P ( {b} ) }} = {}",
                pf(pab, pb * d)
            ));
        }
        _ => {
            lines.push(format!("P ( {b} ) = {}", pf(pb_a, d)));
            lines.push(format!("P ( {a} \\cap {b} ) = P ( {a} ) P ( {b} )"));
        }
    }
    lines
}

/// Two names drawn together.
fn pick2(rng: &mut Rng, items: &[(&'static str, &'static str)]) -> (&'static str, &'static str) {
    items[rng.usize(..items.len())]
}

/// A time constant as written and its inverse: `0 , 2` and `5`.
const TAUS: &[(&str, i64)] = &[("0 , 1", 10), ("0 , 2", 5), ("0 , 5", 2), ("0 , 25", 4)];

/// Transfer functions as French engineering courses write them: the
/// Laplace variable `p`, a first-order system and its cut-off pulsation,
/// gain and phase (`\arctan`; `\arg`, a class since amendment 1 of ADR
/// 0039, is left to the complex-arg family), a second-order
/// system with `\xi` and `\omega _ { 0 }`, an integrator, a delay, a PI
/// corrector, a closed loop and the error `\varepsilon ( t )`. A niche
/// family, kept to a few percent of the mix.
pub(super) fn control(rng: &mut Rng) -> Vec<String> {
    let h = pick(rng, &["H", "H", "G", "T", "F"]);
    let k = rng.i64(1..=9);
    let (tau, wc) = TAUS[rng.usize(..TAUS.len())];
    match rng.usize(..4) {
        0 => vec![
            format!("{h} ( p ) = \\frac {{ {k} }} {{ 1 + {tau} p }}"),
            format!("\\omega _ {{ c }} = \\frac {{ 1 }} {{ \\tau }} = {wc}"),
            format!("{h} ( j \\omega ) = \\frac {{ {k} }} {{ 1 + j {tau} \\omega }}"),
            format!(
                "| {h} ( j \\omega ) | = \\frac {{ {k} }} {{ \\sqrt {{ 1 + \\tau ^ {{ 2 }} \\omega ^ {{ 2 }} }} }}"
            ),
            "\\varphi ( \\omega ) = - \\arctan ( \\tau \\omega )".to_string(),
            format!("G ( \\omega ) = 20 \\log | {h} ( j \\omega ) |"),
        ],
        1 => {
            let w = rng.i64(2..=10);
            let (xi, two_xi_w) = if rng.bool() { ("0 , 5", w) } else { ("1", 2 * w) };
            vec![
                format!(
                    "{h} ( p ) = \\frac {{ K \\omega _ {{ 0 }} ^ {{ 2 }} }} {{ p ^ {{ 2 }} + 2 \\xi \\omega _ {{ 0 }} p + \\omega _ {{ 0 }} ^ {{ 2 }} }}"
                ),
                format!("\\omega _ {{ 0 }} = {w}"),
                format!("\\xi = {xi}"),
                format!(
                    "{h} ( p ) = \\frac {{ {} }} {{ p ^ {{ 2 }} + {two_xi_w} p + {} }}",
                    k * w * w,
                    w * w
                ),
                format!("{h} ( 0 ) = K = {k}"),
            ]
        }
        2 => {
            let (ti, kp) = (rng.i64(2..=9), rng.i64(2..=9));
            vec![
                "C ( p ) = K _ { p } ( 1 + \\frac { 1 } { T _ { i } p } )".to_string(),
                format!("C ( p ) = {kp} + \\frac {{ {} }} {{ {ti} p }}", kp),
                format!("{h} ( p ) = \\frac {{ {k} }} {{ p ( 1 + {tau} p ) }}"),
                format!("F ( p ) = \\frac {{ {h} ( p ) }} {{ 1 + {h} ( p ) }}"),
                "\\varepsilon ( t ) = e ( t ) - y ( t )".to_string(),
            ]
        }
        _ => {
            let delay = rng.i64(1..=5);
            vec![
                format!("{h} ( p ) = \\frac {{ {k} e ^ {{ - {delay} p }} }} {{ 1 + {tau} p }}"),
                format!("u ( t ) = {}", rng.i64(1..=5)),
                format!(
                    "y ( t ) = {k} ( 1 - e ^ {{ - \\frac {{ t }} {{ {tau} }} }} )"
                ),
                format!(
                    "{h} ( p ) = \\frac {{ {k} }} {{ 1 + {tau} p }} \\Rightarrow \\lim _ {{ t \\to + \\infty }} y ( t ) = {k}"
                ),
            ]
        }
    }
}

// Amendment 1 of ADR 0039: number sets, `\arg` and `\ell`.

/// The number sets ℕ ⊂ ℤ ⊂ 𝔻 ⊂ ℚ ⊂ ℝ ⊂ ℂ as a French first year writes
/// them: memberships of numbers (true, computed), ℝ₊*, ℝ₋ and ℕ* as
/// intervals and sets, pairs of integers. Three or four lines.
pub(super) fn number_sets(rng: &mut Rng) -> Vec<String> {
    let k = rng.i64(2..=9);
    let d = decimal(rng.i64(1..=99) as f64 / 100.0, 2, true);
    // 1 / q has no finite decimal writing for these q.
    let q = pick(rng, &["3", "6", "7", "9"]);
    let p = pick(rng, &["2", "3", "5", "7"]);
    let (a, b) = (rng.i64(-6..=6), rng.i64(-6..=6));
    let mut lines = vec![
        r"\mathbb{N} \subset \mathbb{Z} \subset \mathbb{D} \subset \mathbb{Q} \subset \mathbb{R} \subset \mathbb{C}".to_string(),
        format!(r"{k} \in \mathbb{{N}}"),
        format!(r"- {k} \in \mathbb{{Z}} , - {k} \notin \mathbb{{N}}"),
        format!(r"{d} \in \mathbb{{D}}"),
        format!(r"\frac {{ 1 }} {{ {q} }} \in \mathbb{{Q}} , \frac {{ 1 }} {{ {q} }} \notin \mathbb{{D}}"),
        format!(r"\sqrt {{ {p} }} \notin \mathbb{{Q}}"),
        r"i \in \mathbb{C} , i \notin \mathbb{R}".to_string(),
        r"\mathbb{R} _ { + } ^ { * } = ] 0 ; + \infty [".to_string(),
        r"\mathbb{R} _ { - } = ] - \infty ; 0 ]".to_string(),
        r"\mathbb{Z} \cap \mathbb{R} _ { + } = \mathbb{N}".to_string(),
        r"\forall x \in \mathbb{R} _ { + } , \sqrt { x } \in \mathbb{R} _ { + }".to_string(),
        r"\forall n \in \mathbb{N} ^ { * } , \frac { 1 } { n } \in ] 0 ; 1 ]".to_string(),
        format!(r"{} \in \mathbb{{Z}} ^ {{ 2 }}", pair(a, b)),
        r"\mathbb{R} ^ { * } = \mathbb{R} _ { - } ^ { * } \cup \mathbb{R} _ { + } ^ { * }".to_string(),
    ];
    rng.shuffle(&mut lines);
    lines.truncate(rng.usize(3..=4));
    lines
}

/// A complex number with a remarkable argument: its algebraic form, its
/// modulus, `\arg`, its exponential form, and one property of `\arg`. The
/// argument is the principal one, in `] - \pi ; \pi ]`.
pub(super) fn complex_arg(rng: &mut Rng) -> Vec<String> {
    let z = pick(rng, &["z", "z", "z", "w"]);
    let k = rng.i64(1..=4);
    let i_times = |c: i64| match c {
        1 => "i".to_string(),
        -1 => "- i".to_string(),
        c if c < 0 => format!("- {} i", -c),
        c => format!("{c} i"),
    };
    let plus_i = |c: i64| term(c, "i", false);
    let pi_over = |p: i64, q: i64| match (p, q) {
        (1, 1) => r"\pi".to_string(),
        (1, _) => format!(r"\frac {{ \pi }} {{ {q} }}"),
        (-1, _) => format!(r"- \frac {{ \pi }} {{ {q} }}"),
        (p, _) => format!(r"\frac {{ {p} \pi }} {{ {q} }}"),
    };
    // (algebraic form, modulus, argument as p pi / q)
    let (form, modulus, (p, q)) = match rng.usize(..8) {
        0 => (format!("{k} {}", plus_i(k)), root(2 * k * k), (1, 4)),
        1 => (format!("{k} {}", plus_i(-k)), root(2 * k * k), (-1, 4)),
        2 => (format!("- {k} {}", plus_i(k)), root(2 * k * k), (3, 4)),
        3 => (i_times(k), k.to_string(), (1, 2)),
        4 => (i_times(-k), k.to_string(), (-1, 2)),
        5 => (format!("- {k}"), k.to_string(), (1, 1)),
        6 => (
            if k == 1 {
                r"1 + i \sqrt { 3 }".to_string()
            } else {
                format!(r"{k} + {k} i \sqrt {{ 3 }}")
            },
            (2 * k).to_string(),
            (1, 3),
        ),
        _ => (
            if k == 1 {
                r"\sqrt { 3 } + i".to_string()
            } else {
                format!(r"{k} \sqrt {{ 3 }} + {k} i")
            },
            (2 * k).to_string(),
            (1, 6),
        ),
    };
    let theta = pi_over(p, q);
    let exponent = if p < 0 {
        format!("- i {}", pi_over(-p, q))
    } else {
        format!("i {theta}")
    };
    let r = if modulus == "1" {
        String::new()
    } else {
        format!("{modulus} ")
    };
    let arg = if rng.bool() {
        format!(r"\arg ( {z} )")
    } else {
        format!(r"\arg {z}")
    };
    let mut lines = vec![
        format!("{z} = {form}"),
        format!("| {z} | = {modulus}"),
        format!("{arg} = {theta}"),
        format!("{z} = {r}e ^ {{ {exponent} }}"),
    ];
    lines.push(match rng.usize(..4) {
        0 => format!(r"\arg ( \overline {{ {z} }} ) = - \arg ( {z} )"),
        1 => format!(r"\forall {z} \in \mathbb{{C}} ^ {{ * }} , {z} = | {z} | e ^ {{ i \arg ( {z} ) }}"),
        2 => format!(r"\arg ( {z} {z} ' ) = \arg ( {z} ) + \arg ( {z} ' )"),
        _ => format!(r"{z} = r e ^ {{ i \theta }} , r \in \mathbb{{R}} _ {{ + }} ^ {{ * }} , \theta \in \mathbb{{R}}"),
    });
    lines
}

/// A limit named ℓ: a sequence `u_{n+1} = a u_n + b` whose limit solves
/// `\ell = a \ell + b`, or a rational function at infinity whose limit is
/// the ratio of the leading coefficients, and one statement about ℓ.
pub(super) fn limits_ell(rng: &mut Rng) -> Vec<String> {
    let mut lines = if rng.bool() {
        let u = pick(rng, &["u", "u", "v"]);
        let (num, den) = [(1, 2), (1, 3), (2, 3), (1, 4)][rng.usize(..4)];
        let b = nonzero(rng, -9..=9);
        let a = frac(num, den);
        let shift = term(b, "", false);
        vec![
            format!("{u} _ {{ n + 1 }} = {a} {u} _ {{ n }} {shift}"),
            format!(r"\lim _ {{ n \to + \infty }} {u} _ {{ n }} = \ell"),
            format!(r"\ell = {a} \ell {shift}"),
            format!(r"\ell = {}", frac(b * den, den - num)),
        ]
    } else {
        let x = pick(rng, &["x", "x", "t"]);
        let (p, r) = (nonzero(rng, -5..=5), nonzero(rng, -5..=5));
        let (c, s) = (rng.i64(-9..=9), nonzero(rng, -9..=9));
        let top = super::polynomial(&[p, c], x);
        let bottom = super::polynomial(&[r, s], x);
        vec![
            format!(r"\lim _ {{ {x} \to + \infty }} \frac {{ {top} }} {{ {bottom} }} = \ell"),
            format!(r"\ell = {}", frac(p, r)),
        ]
    };
    lines.push(
        match rng.usize(..3) {
            0 => r"\ell \in \mathbb{R}",
            1 => r"\lim _ { x \to a } f ( x ) = \ell",
            _ => r"\forall \varepsilon > 0 , \exists \delta > 0 , | x - a | < \delta \Rightarrow | f ( x ) - \ell | < \varepsilon",
        }
        .to_string(),
    );
    lines
}
