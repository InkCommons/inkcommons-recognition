//! LaTeX token prior for n-best rescoring of maths readings (M8.11c, M8.11f).
//!
//! An n-gram model over the tokens of canonical LaTeX (`x ^ { 2 } + 1`),
//! with sentence boundaries. It favours token sequences that formulas use,
//! for example a digit rather than a letter as a lone exponent or
//! denominator, or `=` after `f ( x )`. It is built from formula text only,
//! never from real handwriting.
//!
//! Two file versions, both UTF-8 text with one n-gram per line,
//! `count<TAB>token token ...` (`<s>` and `</s>` mark the boundaries):
//!
//! - version 1 (M8.11c), header `inkcommons-latex-prior 1`: an interpolated
//!   trigram with fixed weights over raw counts;
//! - version 2 (M8.11f), header
//!   `inkcommons-latex-prior 2 order=N discounts=D1,...,DN`: interpolated
//!   Kneser-Ney of order N. The counts of the highest order and of n-grams
//!   that start at `<s>` are raw counts; the others are continuation counts
//!   (distinct left neighbours). Rare n-grams of order 3 and above may be
//!   pruned when the file is built.

use std::collections::HashMap;

/// Header of the version 1 file format.
pub const HEADER: &str = "inkcommons-latex-prior 1";
/// Start of the header of the version 2 file format.
pub const HEADER_V2: &str = "inkcommons-latex-prior 2";
const BOS: &str = "<s>";
const EOS: &str = "</s>";
/// Interpolation weights of the trigram, bigram and unigram estimates (v1).
const LAMBDA: [f64; 3] = [0.6, 0.3, 0.1];
/// Highest order a version 2 file may have.
pub const MAX_ORDER: usize = 8;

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
    /// Version 2 only: Kneser-Ney order, discounts and context types.
    kn: Option<Kn>,
}

/// Interpolated Kneser-Ney state of a version 2 prior.
#[derive(Clone, Debug, Default, PartialEq)]
struct Kn {
    order: usize,
    /// Discount of each order, unigrams first.
    discounts: Vec<f64>,
    /// Distinct tokens seen after each context (`""` for unigrams).
    types: HashMap<String, u64>,
}

fn padded(latex: &str, order: usize) -> Vec<&str> {
    let mut out = vec![BOS; order - 1];
    out.extend(latex.split_whitespace());
    out.push(EOS);
    out
}

fn tokens(latex: &str) -> Vec<&str> {
    padded(latex, 3)
}

impl LatexPrior {
    /// Count the n-grams of canonical LaTeX lines (version 1 trigram).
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

    /// Interpolated Kneser-Ney prior of `order` (version 2). N-grams of
    /// order 3 and above seen fewer than `min_count` times are pruned.
    pub fn build_kn<'a>(
        lines: impl IntoIterator<Item = &'a str>,
        order: usize,
        min_count: u64,
    ) -> Self {
        assert!(
            (2..=MAX_ORDER).contains(&order),
            "order must be 2 to {MAX_ORDER}"
        );
        // Raw counts of every order.
        let mut raw: HashMap<String, u64> = HashMap::new();
        for line in lines {
            let t = padded(line, order);
            for i in order - 1..t.len() {
                for n in 1..=order {
                    *raw.entry(t[i + 1 - n..=i].join(" ")).or_insert(0) += 1;
                }
            }
        }
        // Continuation counts: distinct left neighbours of each n-gram.
        let mut continuation: HashMap<String, u64> = HashMap::new();
        for gram in raw.keys() {
            if let Some((_, suffix)) = gram.split_once(' ') {
                *continuation.entry(suffix.to_string()).or_insert(0) += 1;
            }
        }
        let mut counts = HashMap::new();
        for (gram, &c) in &raw {
            let n = gram.split(' ').count();
            let kn_count = if n == order || gram.starts_with(BOS) {
                c
            } else {
                continuation.get(gram).copied().unwrap_or(c)
            };
            if n >= 3 && c < min_count {
                continue;
            }
            counts.insert(gram.clone(), kn_count);
        }
        // Discounts from counts of counts, D = n1 / (n1 + 2 n2).
        let mut n1 = vec![0u64; order];
        let mut n2 = vec![0u64; order];
        for (gram, &c) in &counts {
            let k = gram.split(' ').count() - 1;
            match c {
                1 => n1[k] += 1,
                2 => n2[k] += 1,
                _ => {}
            }
        }
        let discounts = (0..order)
            .map(|k| {
                let d = n1[k] as f64 / (n1[k] + 2 * n2[k]).max(1) as f64;
                // Rounded so that the file round-trips exactly.
                (d.clamp(0.1, 0.9) * 1e4).round() / 1e4
            })
            .collect();
        Self::from_kn_counts(counts, order, discounts)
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
            kn: None,
        }
    }

    fn from_kn_counts(counts: HashMap<String, u64>, order: usize, discounts: Vec<f64>) -> Self {
        let mut contexts = HashMap::new();
        let mut types = HashMap::new();
        let mut vocabulary = 1;
        for (gram, &c) in &counts {
            let context = gram.rsplit_once(' ').map_or("", |(h, _)| h);
            *contexts.entry(context.to_string()).or_insert(0) += c;
            *types.entry(context.to_string()).or_insert(0) += 1;
            if context.is_empty() {
                vocabulary += 1;
            }
        }
        let total = contexts.get("").copied().unwrap_or(0);
        Self {
            counts,
            contexts,
            total,
            vocabulary,
            kn: Some(Kn {
                order,
                discounts,
                types,
            }),
        }
    }

    /// Order of the model: 3 for version 1.
    pub fn order(&self) -> usize {
        self.kn.as_ref().map_or(3, |k| k.order)
    }

    /// Number of stored n-grams.
    pub fn len(&self) -> usize {
        self.counts.len()
    }

    /// Whether the prior has no n-grams.
    pub fn is_empty(&self) -> bool {
        self.counts.is_empty()
    }

    /// Mean natural log probability per token (including the end mark) of
    /// one canonical LaTeX line.
    pub fn mean_log_prob(&self, latex: &str) -> f64 {
        if let Some(kn) = &self.kn {
            return self.mean_log_prob_kn(kn, latex);
        }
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

    fn mean_log_prob_kn(&self, kn: &Kn, latex: &str) -> f64 {
        let order = kn.order;
        let t = padded(latex, order);
        let mut sum = 0.0;
        for i in order - 1..t.len() {
            // Unigram level, interpolated with a uniform over the vocabulary.
            let mut p = {
                let d = kn.discounts[0];
                let total = self.total as f64;
                let uniform = 1.0 / self.vocabulary as f64;
                if total > 0.0 {
                    let c = self.counts.get(t[i]).copied().unwrap_or(0) as f64;
                    let types = kn.types.get("").copied().unwrap_or(0) as f64;
                    (c - d).max(0.0) / total + d * types / total * uniform
                } else {
                    uniform
                }
            };
            for n in 2..=order {
                let context = t[i + 1 - n..i].join(" ");
                let Some(&total) = self.contexts.get(&context) else {
                    break;
                };
                let total = total as f64;
                let gram = format!("{context} {}", t[i]);
                let c = self.counts.get(&gram).copied().unwrap_or(0) as f64;
                let types = kn.types.get(&context).copied().unwrap_or(0) as f64;
                let d = kn.discounts[n - 1];
                p = (c - d).max(0.0) / total + d * types / total * p;
            }
            sum += p.ln();
        }
        sum / (t.len() - (order - 1)) as f64
    }

    /// The file format, n-grams sorted for reproducible bytes.
    pub fn to_text(&self) -> String {
        let mut grams: Vec<(&String, &u64)> = self.counts.iter().collect();
        grams.sort();
        let mut out = match &self.kn {
            None => format!("{HEADER}\n"),
            Some(kn) => {
                let d: Vec<String> = kn.discounts.iter().map(|d| d.to_string()).collect();
                format!("{HEADER_V2} order={} discounts={}\n", kn.order, d.join(","))
            }
        };
        for (g, c) in grams {
            out.push_str(&format!("{c}\t{g}\n"));
        }
        out
    }

    /// Read either file version.
    pub fn from_text(text: &str) -> Result<Self, String> {
        let mut lines = text.lines();
        let header = lines.next().unwrap_or("");
        let kn = if header == HEADER {
            None
        } else if let Some(rest) = header.strip_prefix(HEADER_V2) {
            Some(parse_v2_header(rest)?)
        } else {
            return Err(format!("expected the header {HEADER} or {HEADER_V2}"));
        };
        let max = kn.as_ref().map_or(3, |(order, _)| *order);
        let mut counts = HashMap::new();
        for (n, line) in lines.enumerate() {
            let (c, gram) = line
                .split_once('\t')
                .ok_or_else(|| format!("line {}: expected count<TAB>tokens", n + 2))?;
            let c: u64 = c
                .parse()
                .map_err(|_| format!("line {}: bad count", n + 2))?;
            let k = gram.split(' ').count();
            if !(1..=max).contains(&k) || gram.split(' ').any(str::is_empty) {
                return Err(format!("line {}: expected one to {max} tokens", n + 2));
            }
            counts.insert(gram.to_string(), c);
        }
        Ok(match kn {
            None => Self::from_counts(counts),
            Some((order, discounts)) => Self::from_kn_counts(counts, order, discounts),
        })
    }
}

fn parse_v2_header(rest: &str) -> Result<(usize, Vec<f64>), String> {
    let (mut order, mut discounts) = (None, None);
    for field in rest.split_whitespace() {
        match field.split_once('=') {
            Some(("order", v)) => order = v.parse::<usize>().ok(),
            Some(("discounts", v)) => {
                discounts = v
                    .split(',')
                    .map(|d| d.parse::<f64>().ok().filter(|d| (0.0..1.0).contains(d)))
                    .collect::<Option<Vec<f64>>>()
            }
            _ => return Err(format!("unknown header field {field}")),
        }
    }
    match (order, discounts) {
        (Some(o), Some(d)) if (2..=MAX_ORDER).contains(&o) && d.len() == o => Ok((o, d)),
        _ => Err("version 2 needs order=N (2 to 8) and N discounts in [0, 1)".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINES: [&str; 4] = [
        "x ^ { 2 } + 1",
        "f ( x ) = x ^ { 2 }",
        "\\frac { 1 } { 2 }",
        "y ^ { 2 } = 4",
    ];

    #[test]
    fn formulas_seen_in_training_lines_score_higher() {
        let prior = LatexPrior::build(LINES);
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

    #[test]
    fn kneser_ney_prefers_seen_sequences_and_round_trips() {
        let prior = LatexPrior::build_kn(LINES, 4, 1);
        assert_eq!(prior.order(), 4);
        assert!(prior.mean_log_prob("x ^ { 2 }") > prior.mean_log_prob("x ^ { c }"));
        assert!(prior.mean_log_prob("f ( x ) = 1") > prior.mean_log_prob("f ( x ) + 1"));
        assert!(prior.mean_log_prob("\\Omega").is_finite());
        let text = prior.to_text();
        assert!(text.starts_with("inkcommons-latex-prior 2 order=4 discounts="));
        assert_eq!(LatexPrior::from_text(&text).unwrap(), prior);
        assert!(LatexPrior::from_text(&format!("{HEADER}\n2\ta b c d\n")).is_err());
        assert!(LatexPrior::from_text("inkcommons-latex-prior 2 order=4\n").is_err());
        assert!(
            LatexPrior::from_text("inkcommons-latex-prior 2 order=2 discounts=0.5,1.5\n").is_err()
        );
    }

    #[test]
    fn kneser_ney_distributions_sum_to_one() {
        let prior = LatexPrior::build_kn(LINES, 3, 1);
        let kn = prior.kn.as_ref().unwrap();
        // Probability of every vocabulary token plus the unseen mass after
        // one context: the uniform share of unseen tokens is 1 / vocabulary.
        let vocab: Vec<&String> = prior.counts.keys().filter(|g| !g.contains(' ')).collect();
        let context = ["x", "^"];
        let mut sum = 0.0;
        for w in &vocab {
            let t = [context[0], context[1], w.as_str()];
            let mut p = {
                let total = prior.total as f64;
                let c = prior.counts[*w] as f64;
                let types = kn.types[""] as f64;
                (c - kn.discounts[0]).max(0.0) / total
                    + kn.discounts[0] * types / total / prior.vocabulary as f64
            };
            for n in 2..=3 {
                let h = t[3 - n..2].join(" ");
                let Some(&total) = prior.contexts.get(&h) else {
                    break;
                };
                let total = total as f64;
                let c = prior.counts.get(&format!("{h} {w}")).copied().unwrap_or(0) as f64;
                let d = kn.discounts[n - 1];
                p = (c - d).max(0.0) / total + d * kn.types[&h] as f64 / total * p;
            }
            sum += p;
        }
        // Mass left for the one unseen-token class.
        let unseen = 1.0 - sum;
        assert!(unseen > 0.0 && unseen < 0.2, "{sum}");
    }

    #[test]
    fn pruning_drops_rare_high_orders_only() {
        let full = LatexPrior::build_kn(LINES, 4, 1);
        let pruned = LatexPrior::build_kn(LINES, 4, 2);
        assert!(pruned.len() < full.len());
        assert!(pruned
            .counts
            .keys()
            .all(|g| g.split(' ').count() >= 3 || full.counts.contains_key(g)));
        assert_eq!(
            pruned
                .counts
                .keys()
                .filter(|g| g.split(' ').count() <= 2)
                .count(),
            full.counts
                .keys()
                .filter(|g| g.split(' ').count() <= 2)
                .count()
        );
        assert!(pruned.mean_log_prob("x ^ { 2 }").is_finite());
    }
}
