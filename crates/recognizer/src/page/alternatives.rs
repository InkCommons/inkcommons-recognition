//! Optional, bounded second pass for short Formula lists. Never re-run a
//! network or change the prefix returned by the first pass.
use crate::{
    math::{MathCandidate, MathRecognition},
    math_parse::{candidate_graph, COMBINED_FLOOR},
    math_structure::{syntax_violations, violations},
};
use std::collections::BTreeSet;

fn digit(label: &str) -> bool {
    label.len() == 1 && label.as_bytes()[0].is_ascii_digit()
}

// Require horizontal neighbours in the graph, never just neighbours in
// the symbol array. In particular do not look across a fraction or script.
fn between_digits(c: &MathCandidate, i: usize) -> bool {
    use inkcommons_math::Relation::Right;
    let mut left = false;
    let mut right = false;
    for edge in &c.relations {
        if edge.child as usize == i {
            left = edge.relation == Right && digit(&c.symbols[edge.parent as usize].label);
        }
        if edge.parent as usize == i {
            if edge.relation != Right {
                return false;
            }
            right = digit(&c.symbols[edge.child as usize].label);
        }
    }
    left && right
}

// Reuse the label evidence of this segmentation, not that of the winner.
// Each sibling differs in one classification from an existing layout.
fn siblings(parent: &MathCandidate) -> Vec<MathCandidate> {
    edits(parent, false)
}

fn edits(parent: &MathCandidate, numeric: bool) -> Vec<MathCandidate> {
    let graph = candidate_graph(parent);
    let structure = violations(&graph);
    let syntax = syntax_violations(&graph);
    let mut out = Vec::new();
    for (i, s) in parent.symbols.iter().enumerate() {
        if numeric
            && !(s.label.len() == 1
                && s.label.as_bytes()[0].is_ascii_alphabetic()
                && between_digits(parent, i))
        {
            continue;
        }
        let best_digit = s.alternatives.iter().position(|a| digit(&a.label));
        for (rank, alt) in s.alternatives.iter().enumerate() {
            if alt.score <= 0.
                || alt.score > s.score
                || if numeric {
                    Some(rank) != best_digit
                } else {
                    alt.score < f64::from(COMBINED_FLOOR)
                }
            {
                continue;
            }
            let mut c = parent.clone();
            let symbol = &mut c.symbols[i];
            symbol.label.clone_from(&alt.label);
            symbol.score = alt.score;
            symbol
                .alternatives
                .retain(|a| a.label != alt.label && a.score <= alt.score);
            let graph = candidate_graph(&c);
            if graph.validate().is_err()
                // Factorial is postfix. A new row cannot begin with it.
                || graph.symbols.iter().enumerate().any(|(i,s)| s.symbol.latex()=="!" && !graph.edges.iter().any(|e|e.child==i && e.relation==inkcommons_math::Relation::Right))
                || violations(&graph) > structure
                || syntax_violations(&graph) > syntax
            {
                continue;
            }
            let (Ok(latex), Ok(mathml)) = (graph.canonical_latex(), graph.mathml()) else {
                continue;
            };
            c.latex = latex;
            c.mathml = mathml;
            // Relative classifier support for ranking the tail only. This
            // score is not a calibrated probability or a fresh prior score.
            c.score *= alt.score / s.score;
            out.push(c)
        }
    }
    out
}

pub(super) fn extend(out: &mut MathRecognition, n: usize) {
    let limit = n.min(16);
    if out.candidates.len() >= limit {
        return;
    }
    let mut seen: BTreeSet<_> = out.candidates.iter().map(|c| c.latex.clone()).collect();
    let mut tail: Vec<_> = out
        .candidates
        .iter()
        .filter(|c| c.symbols.len() <= 4 && c.unassigned.is_empty())
        .flat_map(siblings)
        .collect();
    tail.sort_by(|a, b| b.score.total_cmp(&a.score));
    // Reserve the entire pre-existing list. Only fill unused slots with
    // the best observed digit alternative for an interior letter. Its
    // classifier score can be small, so never promote it above a reading.
    if let Some(first) = out
        .best()
        .filter(|c| c.unassigned.is_empty() && c.symbols.len() <= 32)
    {
        let mut numeric = edits(first, true);
        numeric.sort_by(|a, b| b.score.total_cmp(&a.score));
        tail.extend(numeric);
    }
    for mut c in tail {
        if !seen.insert(c.latex.clone()) {
            continue;
        }
        if let Some(last) = out.candidates.last() {
            c.score = c.score.min(last.score);
        }
        out.candidates.push(c);
        if out.candidates.len() >= limit {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{math::*, InkRange, Model};
    fn single() -> MathRecognition {
        let mut c = MathCandidate {
            score: 0.6,
            symbols: vec![MathSymbol {
                label: "u".into(),
                score: 0.6,
                ink: vec![InkRange {
                    stroke: 0,
                    start: 0,
                    end: 2,
                }],
                alternatives: vec![("v", 0.26), ("n", 0.13), ("p", 0.001)]
                    .into_iter()
                    .map(|(label, score)| MathAlternative {
                        label: label.into(),
                        score,
                    })
                    .collect(),
            }],
            relations: vec![],
            latex: String::new(),
            mathml: String::new(),
            unassigned: vec![],
        };
        let graph = candidate_graph(&c);
        c.latex = graph.canonical_latex().unwrap();
        c.mathml = graph.mathml().unwrap();
        MathRecognition {
            version: MATH_RESULT_VERSION,
            vocabulary: MATH_VOCABULARY.into(),
            partial: false,
            model: Model {
                id: "example".into(),
                version: "1".into(),
            },
            candidates: vec![c],
        }
    }
    #[test]
    fn exhaust_without_filler_or_duplicates() {
        let mut out = single();
        let top = out.clone();
        extend(&mut out, 1);
        assert_eq!(out, top);
        extend(&mut out, 2);
        let prefix = out.clone();
        extend(&mut out, 16);
        assert_eq!(
            out.candidates
                .iter()
                .map(|c| c.latex.as_str())
                .collect::<Vec<_>>(),
            ["u", "v", "n"]
        );
        assert_eq!(out.candidates[..2], prefix.candidates);
        assert_eq!(out.candidates[0], top.candidates[0]);
        assert!(out
            .candidates
            .iter()
            .all(|c| c.symbols[0].ink == top.candidates[0].symbols[0].ink));
        out.validate().unwrap();
    }
    #[test]
    fn reject_an_unattached_radical_and_a_new_syntax_error() {
        let mut out = single();
        out.candidates[0].symbols[0].alternatives[0].label = "\\sqrt".into();
        out.candidates[0].symbols[0].alternatives[1].label = "+".into();
        let before = out.clone();
        extend(&mut out, 16);
        assert_eq!(out, before);
    }
    #[test]
    fn offer_a_supported_digit_in_a_run_without_displacing_the_letter() {
        let mut out = single();
        let c = &mut out.candidates[0];
        c.symbols[0].label = "4".into();
        c.symbols[0].alternatives.clear();
        for (i, label) in [(1, "g"), (2, "2")] {
            let mut symbol = c.symbols[0].clone();
            symbol.label = label.into();
            symbol.ink[0].stroke = i;
            c.symbols.push(symbol);
            c.relations.push(MathRelation {
                parent: i - 1,
                child: i,
                relation: Relation::Right,
            });
        }
        let graph = candidate_graph(c);
        c.latex = graph.canonical_latex().unwrap();
        c.mathml = graph.mathml().unwrap();
        let mut unsupported = out.clone();
        extend(&mut unsupported, 16);
        assert_eq!(unsupported, out);
        out.candidates[0].symbols[1]
            .alternatives
            .push(MathAlternative {
                label: "9".into(),
                score: 0.0004,
            });
        let original = out.clone();
        extend(&mut out, 1);
        assert_eq!(out, original);
        extend(&mut out, 16);
        assert_eq!(out.candidates[0], original.candidates[0]);
        assert_eq!(out.candidates.len(), 2);
        assert_eq!(out.candidates[1].latex, "4 9 2");
        assert_eq!(
            out.candidates[1].symbols[1].ink,
            original.candidates[0].symbols[1].ink
        );
        out.validate().unwrap();
        extend(&mut out, 16);
        assert_eq!(out.candidates.len(), 2);
        for i in [0, 1] {
            let mut script = original.clone();
            script.candidates[0].relations[i].relation = Relation::Sup;
            extend(&mut script, 16);
            assert_eq!(script.candidates.len(), 1);
        }
    }

    #[test]
    fn postfix_factorial_needs_a_base_in_its_own_row() {
        let mut out = single();
        let c = &mut out.candidates[0];
        let mut mark = c.symbols[0].clone();
        mark.label = "!".into();
        mark.ink[0].stroke = 1;
        mark.alternatives.clear();
        c.symbols.push(mark);
        c.relations.push(MathRelation {
            parent: 0,
            child: 1,
            relation: Relation::Sup,
        });
        assert!(siblings(c).is_empty());
        c.relations[0].relation = Relation::Right;
        assert!(siblings(c).iter().any(|r| r.latex == "v !"));
    }
}
