/// Version of the recognition result contract. See `docs/spec/`.
pub const RESULT_VERSION: u32 = 0;

/// A contiguous part of one stroke, from `start` to `end` point indices inclusive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InkRange {
    pub stroke: usize,
    pub start: usize,
    pub end: usize,
}

/// Links characters of a candidate text to the ink that produced them.
#[derive(Clone, Debug, PartialEq)]
pub struct Span {
    /// Character range in the candidate text, in Unicode scalar values, end exclusive.
    pub chars: std::ops::Range<usize>,
    pub ink: Vec<InkRange>,
}

/// One possible reading of the ink.
#[derive(Clone, Debug, PartialEq)]
pub struct Candidate {
    pub text: String,
    /// Confidence from 0 to 1. Comparable between candidates of one result only.
    pub score: f32,
    /// Optional alignment between characters and ink.
    pub spans: Vec<Span>,
}

/// Recognition of one ink sample. Candidates are sorted by decreasing score.
#[derive(Clone, Debug, PartialEq)]
pub struct Recognition {
    pub candidates: Vec<Candidate>,
    /// BCP 47 language tag used for decoding, for example `fr` or `en`.
    pub language: String,
    /// Identifier of the model or backend that produced the result.
    pub model: String,
}

impl Recognition {
    pub fn best(&self) -> Option<&Candidate> {
        self.candidates.first()
    }
}
