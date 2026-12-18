//! Output types: which CTC classes a request may emit and whether word
//! resources apply. See docs/adr/0026-output-types.md.
use super::Alphabet;
use std::borrow::Cow;

/// Character set constraint for one request. `Auto` allows every class of
/// the alphabet. Other types mask the classes they exclude before search, so
/// greedy and beam decoding can only emit allowed scalars. Scalars a type
/// allows but the alphabet lacks are simply never produced.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "kebab-case")
)]
pub enum OutputType {
    /// Every class: letters, digits and symbols, with the LM if supplied.
    /// The LM scores digits and operators as one numeric class.
    #[default]
    Auto,
    /// Letters, whitespace and word punctuation, with the lexicon and LM.
    Text,
    /// Digits, space and `, . - − +`. No lexicon or LM.
    Number,
    /// ASCII letters, digits, space and `- / .`, for codes and references.
    /// No lexicon or LM.
    Alphanumeric,
    /// One-dimensional inline maths: digits, ASCII letters, operators,
    /// relations, brackets and unit signs. No lexicon or LM. Two-dimensional
    /// layout belongs to the maths recogniser (ADR 0022).
    InlineMath,
}

/// Word punctuation allowed by [`OutputType::Text`].
const WORD_PUNCTUATION: &str = "'’ʼ‘-–—.,;:!?\"«»“”()…&/";
const NUMBER: &str = ",.-−+";
const ALPHANUMERIC: &str = "-/.";
/// Operators, relations, brackets and unit signs of [`OutputType::InlineMath`].
/// The hyphen stays because the current alphabet writes minus with it.
const INLINE_MATH: &str = "+-−×÷*·=≠<>⩽⩾≤≥±()[]/^,.%°²³µ€'";
/// Scalars outside words that the LM scores as one numeric class.
const NUMERIC_SYMBOLS: &str = "+−×÷*·=≠<>⩽⩾≤≥±^°²³";

impl OutputType {
    pub const ALL: [Self; 5] = [
        Self::Auto,
        Self::Text,
        Self::Number,
        Self::Alphanumeric,
        Self::InlineMath,
    ];

    /// Stable lower-case name, as used by the WebAssembly API and reports.
    pub fn name(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Text => "text",
            Self::Number => "number",
            Self::Alphanumeric => "alphanumeric",
            Self::InlineMath => "inline-math",
        }
    }

    /// Parse [`Self::name`].
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.name() == name)
    }

    /// Whether this type may emit the scalar `c`.
    pub fn allows(self, c: char) -> bool {
        match self {
            Self::Auto => true,
            Self::Text => {
                (c.is_alphabetic() || c.is_whitespace() || WORD_PUNCTUATION.contains(c))
                    && !is_numeric_class(c)
            }
            Self::Number => c.is_ascii_digit() || c == ' ' || NUMBER.contains(c),
            Self::Alphanumeric => c.is_ascii_alphanumeric() || c == ' ' || ALPHANUMERIC.contains(c),
            Self::InlineMath => c.is_ascii_alphanumeric() || c == ' ' || INLINE_MATH.contains(c),
        }
    }

    /// Whether the lexicon and character LM apply. Types for numbers, codes
    /// and formulas read characters, not words of the decoding language.
    pub fn uses_words(self) -> bool {
        matches!(self, Self::Auto | Self::Text)
    }
}

/// Digits and maths operators. A character LM trained on prose gives them
/// almost no probability, so the beam scores them as one class instead.
pub(crate) fn is_numeric_class(c: char) -> bool {
    c.is_ascii_digit() || NUMERIC_SYMBOLS.contains(c)
}

impl Alphabet {
    /// One flag per encoder column, true when `output` may emit it. The
    /// blank is always allowed.
    pub fn allowed(&self, output: OutputType) -> Vec<bool> {
        self.classes
            .iter()
            .map(|class| class.is_none_or(|c| output.allows(c)))
            .collect()
    }

    /// Set excluded columns to log zero. Allowed scores are left unchanged,
    /// without renormalising each frame: the CTC probability of every allowed
    /// label sequence is kept, so the search ranks the allowed readings as the
    /// unconstrained model would. `Auto` borrows the input.
    pub(crate) fn mask<'a>(&self, log_probs: &'a [f32], output: OutputType) -> Cow<'a, [f32]> {
        if output == OutputType::Auto {
            return Cow::Borrowed(log_probs);
        }
        let allowed = self.allowed(output);
        let mut masked = log_probs.to_vec();
        for row in masked.chunks_exact_mut(allowed.len()) {
            for (v, &ok) in row.iter_mut().zip(&allowed) {
                if !ok {
                    *v = f32::NEG_INFINITY;
                }
            }
        }
        Cow::Owned(masked)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip() {
        for t in OutputType::ALL {
            assert_eq!(OutputType::from_name(t.name()), Some(t));
        }
        assert_eq!(OutputType::from_name("Number"), None);
        assert_eq!(OutputType::default(), OutputType::Auto);
    }

    #[test]
    fn character_sets() {
        use OutputType::*;
        for c in "aZéŒ'’-.,?«» ".chars() {
            assert!(Text.allows(c), "{c}");
        }
        for c in "0129+=×<>%€°".chars() {
            assert!(!Text.allows(c), "{c}");
        }
        for c in "0123456789 ,.-+−".chars() {
            assert!(Number.allows(c), "{c}");
        }
        for c in "aOe€%/:×".chars() {
            assert!(!Number.allows(c), "{c}");
        }
        for c in "AZaz09 -/.".chars() {
            assert!(Alphanumeric.allows(c), "{c}");
        }
        for c in "é+,€".chars() {
            assert!(!Alphanumeric.allows(c), "{c}");
        }
        for c in "x2+=×÷<>⩽⩾()/^,.-°²µ".chars() {
            assert!(InlineMath.allows(c), "{c}");
        }
        for c in "é«!?".chars() {
            assert!(!InlineMath.allows(c), "{c}");
        }
        assert!("éç€«!?".chars().all(|c| Auto.allows(c)));
        assert!(Auto.uses_words() && Text.uses_words());
        assert!(!Number.uses_words() && !Alphanumeric.uses_words() && !InlineMath.uses_words());
    }

    #[test]
    fn numeric_class_excludes_word_punctuation() {
        for c in "0123456789+=×<>^°²".chars() {
            assert!(is_numeric_class(c), "{c}");
        }
        for c in "a-.,/()%€'".chars() {
            assert!(!is_numeric_class(c), "{c}");
        }
    }
}
