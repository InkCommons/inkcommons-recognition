use crate::decode::OutputType;
use crate::marks::MarkOrder;
use crate::{Ink, Recognition};

/// Settings for one recognition request.
#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    /// Preferred languages as BCP 47 tags, most likely first.
    pub languages: Vec<String>,
    /// Maximum number of candidates to return.
    pub max_candidates: usize,
    /// Recognise with delayed marks moved next to their host. See
    /// [`crate::marks`]. Results still refer to the original strokes.
    pub mark_order: MarkOrder,
    /// Classes the decoder may emit. Takes precedence over
    /// [`crate::decode::BeamOptions::output_type`]. See [`OutputType`].
    pub output_type: OutputType,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            languages: vec!["fr".into(), "en".into()],
            max_candidates: 5,
            mark_order: MarkOrder::Strokes,
            output_type: OutputType::Auto,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// The ink has no strokes or no points.
    EmptyInk,
    /// None of the requested languages is supported by this recogniser.
    UnsupportedLanguage,
    /// The recogniser failed for another reason.
    Backend(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::EmptyInk => f.write_str("the ink contains no points"),
            Self::UnsupportedLanguage => f.write_str("no requested language is supported"),
            Self::Backend(message) => write!(f, "recogniser error: {message}"),
        }
    }
}

impl std::error::Error for Error {}

/// A handwriting recogniser. Implementations must not modify the ink.
pub trait Recognizer {
    /// Languages supported by this recogniser, as BCP 47 tags.
    fn languages(&self) -> &[String];

    fn recognize(&self, ink: &Ink, options: &Options) -> Result<Recognition, Error>;

    /// A quick reading marked partial, for display while the writer edits.
    /// The default is the final reading marked partial.
    fn preview(&self, ink: &Ink, options: &Options) -> Result<Recognition, Error> {
        let mut result = self.recognize(ink, options)?;
        result.partial = true;
        Ok(result)
    }
}
