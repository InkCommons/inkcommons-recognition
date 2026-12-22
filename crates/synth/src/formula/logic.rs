//! Quantified sentences of `inksynth-math-3` (M8.12), the mathematical
//! sentences of French classes in vocabulary v2: ∀, ∃, ∃!, ∄, ∈, ∉, ⇒, ⇔
//! and ¬, with clauses separated by commas. Since amendment 1 of ADR 0039
//! the number sets ℕ to ℂ, ℓ and `*` are in v2: sets are mostly ℝ, ℕ or
//! ℝ₊*, otherwise a capital; a limit is mostly ℓ. `\text` is outside v2.

use super::pick;
use fastrand::Rng;

/// Quantified sentences as written in French classes (vocabulary v2): ∀, ∃,
/// ∃!, ∄, ∈, ∉, ⇒, ⇔ and ¬, with clauses separated by commas. The set of
/// a function is ℝ on about two pages in five, else a capital (E, I, D);
/// integers range over ℕ or ℕ*, or are bounded (`n \geq N`); a positive
/// real is `> 0` or in ℝ₊*; a limit is ℓ (two pages in three) or L. The
/// sentences are true, or definitions about named objects (f bounded on I,
/// u tends to ℓ): a page keeps one function, one set, one limit and one
/// sequence.
pub(super) fn quantified(rng: &mut Rng) -> Vec<String> {
    // ε is written \varepsilon by most French writers; both forms are the
    // one symbol \epsilon.
    let eps = if rng.f64() < 0.7 {
        "\\varepsilon"
    } else {
        "\\epsilon"
    };
    let x = pick(rng, &["x", "x", "x", "y", "t", "z"]);
    let y = if x == "y" { "z" } else { "y" };
    let n = pick(rng, &["n", "n", "n", "p", "k"]);
    let f = pick(rng, &["f", "f", "g", "h"]);
    let u = pick(rng, &["u", "u", "v", "w"]);
    let set = pick(
        rng,
        &[
            "\\mathbb{R}",
            "\\mathbb{R}",
            "\\mathbb{R}",
            "E",
            "I",
            "I",
            "D",
        ],
    );
    let other = match set {
        "E" => "F",
        "\\mathbb{R}" => "\\mathbb{R}",
        _ => "E",
    };
    // N in ℕ or N ≥ 0; n ≥ 1 or n in ℕ*; a positive real by > 0 or in ℝ₊*.
    let natural = pick(rng, &["\\geq 0", "\\in \\mathbb{N}"]);
    let positive = pick(rng, &["\\geq 1", "\\in \\mathbb{N} ^ { * }"]);
    let real = pick(rng, &["> 0", "> 0", "\\in \\mathbb{R} _ { + } ^ { * }"]);
    let limit = pick(rng, &["\\ell", "\\ell", "L"]);
    const PAIRS: [(&str, &str); 3] = [("A", "B"), ("A", "B"), ("P", "Q")];
    let (sa, sb) = PAIRS[rng.usize(..PAIRS.len())];
    let (a, b) = (pick(rng, &["a", "a", "x _ { 0 }"]), pick(rng, &["b", "c"]));
    let k = rng.i64(0..=3);
    let c = rng.i64(1..=9);
    let m = pick(rng, &["M", "M", "K", "m"]);
    // [p ; q] with p < q, and the largest square on it, computed.
    let p = rng.i64(-4..=3);
    let q = p + rng.i64(1..=4);
    let top = (p * p).max(q * q);
    let le = pick(rng, &["\\leq", "<"]);
    let mut lines = vec![
        format!("\\forall {x} \\in {set} , | {f} ( {x} ) | \\leq {m}"),
        format!("\\exists {m} {real} , \\forall {x} \\in {set} , | {f} ( {x} ) | \\leq {m}"),
        format!("\\forall {x} \\in {set} , {f} ( {x} ) \\geq 0"),
        format!(
            "\\forall {eps} {real} , \\exists N {natural} , \\forall {n} \\geq N , | {u} _ {{ {n} }} - {limit} | < {eps}"
        ),
        format!(
            "\\forall {eps} > 0 , \\exists \\delta > 0 , \\forall {x} \\in {set} , | {x} - {a} | < \\delta \\Rightarrow | {f} ( {x} ) - {f} ( {a} ) | < {eps}"
        ),
        format!("\\forall ( {x} , {y} ) \\in {set} ^ {{ 2 }} , {f} ( {x} ) = {f} ( {y} ) \\Rightarrow {x} = {y}"),
        format!("\\forall {y} \\in {other} , \\exists {x} \\in {set} , {f} ( {x} ) = {y}"),
        format!("\\forall ( {a} , {b} ) \\in {set} ^ {{ 2 }} , {a} {le} {b} \\Rightarrow {f} ( {a} ) {le} {f} ( {b} )"),
        format!("\\forall {n} \\geq {k} , {u} _ {{ {n} + 1 }} \\geq {u} _ {{ {n} }}"),
        format!("\\forall A {real} , \\exists N {natural} , \\forall {n} \\geq N , {u} _ {{ {n} }} > A"),
        format!("\\forall {x} \\in {set} , {x} \\in {sa} \\Rightarrow {x} \\in {sb}"),
        format!("{x} \\in {sa} \\cap {sb} \\Rightarrow {x} \\in {sa}"),
        format!("{x} \\notin {sa} \\cup {sb} \\Rightarrow {x} \\notin {sb}"),
        format!("\\nexists {x} \\in {set} , {x} ^ {{ 2 }} < 0"),
        format!("\\exists ! {x} \\in {set} , {f} ( {x} ) = {c}"),
        format!("\\neg ( \\forall {x} \\in {set} , {f} ( {x} ) > 0 ) \\Leftrightarrow \\exists {x} \\in {set} , {f} ( {x} ) \\leq 0"),
        format!("\\forall ( {x} , {y} ) \\in {set} ^ {{ 2 }} , | {f} ( {x} ) - {f} ( {y} ) | \\leq {c} | {x} - {y} |"),
        format!("\\exists {a} \\in {set} , \\forall {x} \\in {set} , {f} ( {x} ) \\leq {f} ( {a} )"),
        format!("\\forall {x} \\in [ {p} ; {q} ] , {x} ^ {{ 2 }} \\leq {top}"),
        format!("\\forall {x} {real} , \\exists {n} {positive} , \\frac {{ 1 }} {{ {n} }} < {x}"),
        format!("\\forall {x} \\in \\mathbb{{R}} , \\exists {n} \\in \\mathbb{{N}} , {n} > {x}"),
        format!("\\forall {x} \\geq 1 , \\ln {x} \\geq 0"),
        format!("\\forall {n} {positive} , {n} ! \\geq {n}"),
        format!("\\forall {x} \\in {set} , \\exp ( {x} ) > 0"),
        format!("{u} _ {{ {n} }} \\to {limit} \\Leftrightarrow \\forall {eps} {real} , \\exists N {natural} , \\forall {n} \\geq N , | {u} _ {{ {n} }} - {limit} | \\leq {eps}"),
    ];
    rng.shuffle(&mut lines);
    lines.truncate(rng.usize(2..=3));
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use inkcommons_math::{latex, LabelGraph};

    #[test]
    fn every_sentence_is_quantified_or_connected_and_reads_in_v2() {
        let logic = [
            r"\forall",
            r"\exists",
            r"\nexists",
            r"\in",
            r"\notin",
            r"\Rightarrow",
            r"\Leftrightarrow",
            r"\neg",
        ];
        let mut rng = Rng::with_seed(12);
        let (mut lines, mut commas, mut varepsilon) = (0, 0, 0);
        for _ in 0..2000 {
            let page = quantified(&mut rng);
            assert!((2..=3).contains(&page.len()));
            for line in page {
                let row = latex::parse(&line).unwrap_or_else(|e| panic!("{line}: {e}"));
                LabelGraph::from_tree(&row).validate().unwrap();
                let canonical = latex::canonical(&row);
                assert!(
                    canonical.split_whitespace().any(|t| logic.contains(&t)),
                    "{canonical}"
                );
                lines += 1;
                commas += usize::from(canonical.contains(" , "));
                varepsilon += usize::from(line.contains(r"\varepsilon"));
            }
        }
        // Most sentences have comma-separated clauses; ε is mostly written
        // \varepsilon, read as the one symbol \epsilon.
        assert!(commas * 10 > lines * 6, "{commas}/{lines}");
        assert!(varepsilon > 0);
    }
}
