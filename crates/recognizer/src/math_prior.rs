//! LaTeX token prior for n-best rescoring of maths readings (M8.11c).
//!
//! An interpolated trigram model over the tokens of canonical LaTeX
//! (`x ^ { 2 } + 1`), with sentence boundaries. It is built from synthetic
//! formula lines only (the `inksynth-math-1` templates), never from real
//! handwriting. It favours token sequences that formulas use, for example
//! a digit rather than a letter as a lone exponent or denominator, or `=`
//! after `f ( x )`.
//!
//! File format: UTF-8 text, a header line `inkcommons-latex-prior 1`, then
//! one n-gram per line, `count<TAB>token token ...` (one to three tokens;
//! `<s>` and `</s>` mark the boundaries).

use std::collections::HashMap;

/// Header of the file format.
pub const HEADER: &str = "inkcommons-latex-prior 1";
const BOS: &str = "<s>";
const EOS: &str = "</s>";
/// Interpolation weights of the trigram, bigram and unigram estimates.
const LAMBDA: [f64; 3] = [0.6, 0.3, 0.1];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LatexPrior {
    /// Counts of n-grams, keyed by their tokens joined with a space.
    counts: HashMap<String, u64>,
    /// Counts of each n-gram used as a context (its first n - 1 tokens).
    contexts: HashMap<String, u64>,
    /// Total unigram count (tokens and `</s>`).
    total: u64,
    /// Distinct unigrams, plus one for unseen tokens.
    vocabulary: u64,
}

fn tokens(latex: &str) -> Vec<&str> {
    let mut out = vec![BOS, BOS];
    out.extend(latex.split_whitespace());
    out.push(EOS);
    out
}

impl LatexPrior {
    /// Count the n-grams of canonical LaTeX lines.
    pub fn build<'a>(lines: impl IntoIterator<Item = &'a str>) -> Self {
        let mut counts = HashMap::new();
        for line in lines {
            let t = tokens(line);
            for i in 2..t.len() {
                for n in 1..=3 {
                    *counts.entry(t[i + 1 - n..=i].join(" ")).or_insert(0) += 1;
                }
            }
        }
        Self::from_counts(counts)
    }

    fn from_counts(counts: HashMap<String, u64>) -> Self {
        let mut contexts = HashMap::new();
        let (mut total, mut vocabulary) = (0, 1);
        for (gram, &c) in &counts {
            match gram.rsplit_once(' ') {
                Some((context, _)) => *contexts.entry(context.to_string()).or_insert(0) += c,
                None => {
                    total += c;
                    vocabulary += 1;
                }
            }
        }
        // A unigram context is every token, so bigram contexts of `<s>`
        // count the boundaries too.
        Self {
            counts,
            contexts,
            total,
            vocabulary,
        }
    }

    /// Mean natural log probability per token (including the end mark) of
    /// one canonical LaTeX line.
    pub fn mean_log_prob(&self, latex: &str) -> f64 {
        let t = tokens(latex);
        let mut sum = 0.0;
        for i in 2..t.len() {
            let count = |g: &str| self.counts.get(g).copied().unwrap_or(0) as f64;
            let context = |g: &str| self.contexts.get(g).copied().unwrap_or(0) as f64;
            let uni = (count(t[i]) + 1.0) / (self.total as f64 + self.vocabulary as f64);
            let ratio = |gram: String, ctx: String| {
                let c = context(&ctx);
                if c > 0.0 {
                    count(&gram) / c
                } else {
                    uni
                }
            };
            let bi = ratio(t[i - 1..=i].join(" "), t[i - 1].to_string());
            let tri = ratio(t[i - 2..=i].join(" "), t[i - 2..i].join(" "));
            sum += (LAMBDA[0] * tri + LAMBDA[1] * bi + LAMBDA[2] * uni).ln();
        }
        sum / (t.len() - 2) as f64
    }

    /// The file format, n-grams sorted for reproducible bytes.
    pub fn to_text(&self) -> String {
        let mut grams: Vec<(&String, &u64)> = self.counts.iter().collect();
        grams.sort();
        let mut out = format!("{HEADER}\n");
        for (g, c) in grams {
            out.push_str(&format!("{c}\t{g}\n"));
        }
        out
    }

    /// Read the file format.
    pub fn from_text(text: &str) -> Result<Self, String> {
        let mut lines = text.lines();
        if lines.next() != Some(HEADER) {
            return Err(format!("expected the header {HEADER}"));
        }
        let mut counts = HashMap::new();
        for (n, line) in lines.enumerate() {
            let (c, gram) = line
                .split_once('\t')
                .ok_or_else(|| format!("line {}: expected count<TAB>tokens", n + 2))?;
            let c: u64 = c
                .parse()
                .map_err(|_| format!("line {}: bad count", n + 2))?;
            let k = gram.split(' ').count();
            if !(1..=3).contains(&k) || gram.split(' ').any(str::is_empty) {
                return Err(format!("line {}: expected one to three tokens", n + 2));
            }
            counts.insert(gram.to_string(), c);
        }
        Ok(Self::from_counts(counts))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formulas_seen_in_training_lines_score_higher() {
        let prior = LatexPrior::build([
            "x ^ { 2 } + 1",
            "f ( x ) = x ^ { 2 }",
            "\\frac { 1 } { 2 }",
            "y ^ { 2 } = 4",
        ]);
        assert!(prior.mean_log_prob("x ^ { 2 }") > prior.mean_log_prob("x ^ { c }"));
        assert!(prior.mean_log_prob("f ( x ) = 1") > prior.mean_log_prob("f ( x ) + 1"));
        assert!(
            prior.mean_log_prob("\\frac { x } { 2 }") > prior.mean_log_prob("\\frac { x } { z }")
        );
        // Unseen tokens still get a finite probability.
        assert!(prior.mean_log_prob("\\Omega").is_finite());
        // The file format round-trips.
        let text = prior.to_text();
        assert!(text.starts_with(HEADER));
        assert_eq!(LatexPrior::from_text(&text).unwrap(), prior);
        assert!(LatexPrior::from_text("other\n").is_err());
        assert!(LatexPrior::from_text(&format!("{HEADER}\n2\ta b c d\n")).is_err());
    }
}
