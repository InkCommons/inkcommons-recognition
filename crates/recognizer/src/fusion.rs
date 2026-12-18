//! Online + offline log-linear fusion over a union of N-best lists (M7.7).
//!
//! Neither text is corrected. Each model proposes readings, the union is
//! scored by both models with the forced CTC score ([Alphabet::ctc_score])
//! and ranked by
//!
//! ```text
//! log p_online(text | ink) + λ · log p_offline(text | rendered ink)
//!     + lm_weight · log p_lm(text) + word_bonus · words + char_bonus · chars
//! ```
//!
//! With λ = 0 the online candidates keep the order of the online beam.
use crate::decode::{Alphabet, LanguageModel, LanguageTerms};

/// One reading in the union, with every term kept separately so that
/// weights can be tuned without decoding again.
#[derive(Clone, Debug, PartialEq)]
pub struct Hypothesis {
    pub text: String,
    /// Zero-based rank in each N-best list, if the model proposed it.
    pub online_rank: Option<usize>,
    pub offline_rank: Option<usize>,
    /// Forced CTC log likelihoods. Negative infinity if impossible.
    pub online: f64,
    pub offline: f64,
    pub language: LanguageTerms,
}

/// Log-linear weights. `offline` is λ.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FusionWeights {
    pub offline: f32,
    pub lm_weight: f32,
    pub word_bonus: f32,
    pub char_bonus: f32,
}

impl FusionWeights {
    /// The fused score. A zero λ ignores the offline term entirely.
    pub fn score(&self, h: &Hypothesis) -> f64 {
        let offline = if self.offline == 0. {
            0.
        } else {
            f64::from(self.offline) * h.offline
        };
        h.online
            + offline
            + h.language
                .combine(self.lm_weight, self.word_bonus, self.char_bonus)
    }

    /// Sort best first. Ties keep the online order, then the offline order,
    /// then the text. If the offline model cannot produce any candidate
    /// (too narrow an image), rank by the online terms alone.
    pub fn rank(&self, hypotheses: &mut [Hypothesis]) {
        let weights = if hypotheses.iter().all(|h| h.offline == f64::NEG_INFINITY) {
            Self {
                offline: 0.,
                ..*self
            }
        } else {
            *self
        };
        let key = |h: &Hypothesis| {
            (
                h.online_rank.unwrap_or(usize::MAX),
                h.offline_rank.unwrap_or(usize::MAX),
            )
        };
        hypotheses.sort_by(|a, b| {
            weights
                .score(b)
                .total_cmp(&weights.score(a))
                .then_with(|| key(a).cmp(&key(b)))
                .then_with(|| a.text.cmp(&b.text))
        });
    }
}

/// Inputs of one model: its classes, its log probabilities for this line
/// and its N-best texts, best first.
pub struct View<'a> {
    pub alphabet: &'a Alphabet,
    pub log_probs: &'a [f32],
    pub n_best: &'a [String],
}

impl View<'_> {
    fn score(&self, text: &str) -> f64 {
        if text
            .chars()
            .any(|c| !self.alphabet.classes().contains(&Some(c)))
        {
            return f64::NEG_INFINITY;
        }
        // Inputs were validated by the empty-text call in [union].
        self.alphabet
            .ctc_score(self.log_probs, text)
            .unwrap_or(f64::NEG_INFINITY)
    }
}

/// Union of both N-best lists in online order, then offline-only readings,
/// each scored by both models and by the language model at `lm_order`.
pub fn union(
    online: View<'_>,
    offline: View<'_>,
    lm: Option<&LanguageModel>,
    lm_order: usize,
) -> Result<Vec<Hypothesis>, &'static str> {
    online.alphabet.ctc_score(online.log_probs, "")?;
    offline.alphabet.ctc_score(offline.log_probs, "")?;
    let mut out: Vec<Hypothesis> = Vec::new();
    for (rank, text) in online.n_best.iter().enumerate() {
        if out.iter().all(|h| &h.text != text) {
            out.push(Hypothesis {
                text: text.clone(),
                online_rank: Some(rank),
                offline_rank: None,
                online: 0.,
                offline: 0.,
                language: LanguageTerms::default(),
            });
        }
    }
    for (rank, text) in offline.n_best.iter().enumerate() {
        if let Some(h) = out.iter_mut().find(|h| &h.text == text) {
            h.offline_rank.get_or_insert(rank);
        } else {
            out.push(Hypothesis {
                text: text.clone(),
                online_rank: None,
                offline_rank: Some(rank),
                online: 0.,
                offline: 0.,
                language: LanguageTerms::default(),
            });
        }
    }
    for h in &mut out {
        h.online = online.score(&h.text);
        h.offline = offline.score(&h.text);
        h.language = LanguageTerms::of(&h.text, lm, lm_order);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decode::BeamOptions;

    fn rows(alphabet: &Alphabet, probabilities: &[&[f32]]) -> Vec<f32> {
        assert!(probabilities
            .iter()
            .all(|r| r.len() == alphabet.classes().len()));
        probabilities
            .iter()
            .flat_map(|r| r.iter().map(|p| p.ln()))
            .collect()
    }

    #[test]
    fn zero_lambda_keeps_beam_order_and_offline_can_overturn_it() {
        let alphabet = Alphabet::from_bytes("a\nb\n<blank>\n".as_bytes()).unwrap();
        // Online slightly prefers "a", offline clearly reads "b".
        let online = rows(&alphabet, &[&[0.5, 0.4, 0.1], &[0.1, 0.1, 0.8]]);
        let offline = rows(&alphabet, &[&[0.05, 0.9, 0.05], &[0.05, 0.05, 0.9]]);
        let beam = BeamOptions {
            width: 4,
            max_candidates: 1,
            ..Default::default()
        };
        let on = alphabet.n_best(&online, beam).unwrap();
        let off = alphabet.n_best(&offline, beam).unwrap();
        assert_eq!((on[0].0.as_str(), off[0].0.as_str()), ("a", "b"));
        let texts = |l: &[(String, f64)]| l.iter().map(|(t, _)| t.clone()).collect::<Vec<_>>();
        let (on_texts, off_texts) = (texts(&on), texts(&off));
        let mut hyps = union(
            View {
                alphabet: &alphabet,
                log_probs: &online,
                n_best: &on_texts,
            },
            View {
                alphabet: &alphabet,
                log_probs: &offline,
                n_best: &off_texts,
            },
            None,
            4,
        )
        .unwrap();
        assert_eq!(hyps.len(), 2);
        assert_eq!(hyps[1].online_rank, None);
        assert_eq!(hyps[1].offline_rank, Some(0));
        // The beam score is the forced score plus the language terms.
        assert!((hyps[0].online - on[0].1).abs() < 1e-9);
        let mut weights = FusionWeights {
            offline: 0.,
            lm_weight: 0.,
            word_bonus: 0.,
            char_bonus: 0.,
        };
        weights.rank(&mut hyps);
        assert_eq!(hyps[0].text, "a");
        weights.offline = 1.;
        weights.rank(&mut hyps);
        assert_eq!(hyps[0].text, "b");
    }

    #[test]
    fn impossible_offline_readings_fall_back_to_online() {
        let alphabet = Alphabet::from_bytes("a\nb\n<blank>\n".as_bytes()).unwrap();
        let online = rows(
            &alphabet,
            &[&[0.6, 0.3, 0.1], &[0.3, 0.6, 0.1], &[0.1, 0.1, 0.8]],
        );
        // One offline frame cannot hold two labels.
        let offline = rows(&alphabet, &[&[0.1, 0.1, 0.8]]);
        let texts = vec!["ab".to_string(), "ba".to_string()];
        let mut hyps = union(
            View {
                alphabet: &alphabet,
                log_probs: &online,
                n_best: &texts,
            },
            View {
                alphabet: &alphabet,
                log_probs: &offline,
                n_best: &[],
            },
            None,
            4,
        )
        .unwrap();
        assert!(hyps.iter().all(|h| h.offline == f64::NEG_INFINITY));
        FusionWeights {
            offline: 0.5,
            lm_weight: 0.,
            word_bonus: 0.,
            char_bonus: 0.,
        }
        .rank(&mut hyps);
        assert_eq!(hyps[0].text, "ab");
        assert!(hyps[0].online.is_finite());
    }
}
