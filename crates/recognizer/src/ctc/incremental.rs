use super::{BeamOptions, CtcRecognizer, EncodedLine, Tta, TTA_POOL};
use crate::{Error, Ink, Options, Recognition, Stroke};

/// One editable line. Keep the source traces in the editor and pass copies
/// of completed strokes here. Each preview replaces the previous snapshot.
/// The host chooses line boundaries and when to request a preview.
///
/// ```
/// use inkcommons_recognizer::{CtcRecognizer, Error, IncrementalRecognizer, Ink, Options};
/// # fn example(model: &CtcRecognizer, line: &Ink) -> Result<(), Error> {
/// let options = Options::default();
/// let mut session = IncrementalRecognizer::new(model, &options);
/// for stroke in &line.strokes {
///     session.add_stroke(stroke.clone());
///     if session.ink().point_count() > 0 {
///         let preview = session.partial()?;
///         assert!(preview.partial);
///     }
/// }
/// let result = session.finish()?;
/// assert!(!result.partial);
/// # Ok(())
/// # }
/// ```
pub struct IncrementalRecognizer<'a> {
    model: &'a CtcRecognizer,
    options: Options,
    ink: Ink,
    encoded: Option<EncodedLine<'a>>,
}

impl<'a> IncrementalRecognizer<'a> {
    pub fn new(model: &'a CtcRecognizer, options: &Options) -> Self {
        Self {
            model,
            options: options.clone(),
            ink: Ink::default(),
            encoded: None,
        }
    }

    /// The exact stroke and point order referenced by the current snapshot.
    pub fn ink(&self) -> &Ink {
        &self.ink
    }

    /// Append without running inference. Empty strokes keep their ordinal.
    /// Input validation happens on the next preview or final request.
    pub fn add_stroke(&mut self, stroke: Stroke) {
        self.encoded = None;
        self.ink.strokes.push(stroke);
    }

    /// Remove by current zero-based ordinal. Later strokes shift down by one.
    /// An unknown ordinal leaves the session unchanged.
    pub fn remove_stroke(&mut self, index: usize) -> Option<Stroke> {
        if index >= self.ink.strokes.len() {
            return None;
        }
        self.encoded = None;
        Some(self.ink.strokes.remove(index))
    }

    /// Undo the last remaining stroke addition, if any.
    pub fn undo(&mut self) -> Option<Stroke> {
        self.remove_stroke(self.ink.strokes.len().checked_sub(1)?)
    }

    /// Greedy preview of the entire line, with at most one candidate.
    /// Every edit can change the scale and backward states of earlier strokes.
    /// Reuse frame scores only while the ink is unchanged.
    pub fn partial(&mut self) -> Result<Recognition, Error> {
        let line = match &self.encoded {
            Some(line) => line,
            None => self
                .encoded
                .insert(self.model.encode(&self.ink, &self.options)?),
        };
        let mut result = line.greedy(&self.ink)?;
        result.partial = true;
        Ok(result)
    }

    /// End this request with exactly the batch result, including alternatives,
    /// scores and spans. A preview is optional. Like [Self::partial], returns
    /// [Error::EmptyInk] when the line has no points.
    pub fn finish(self) -> Result<Recognition, Error> {
        self.finish_with_beam(BeamOptions::default())
    }

    /// Like [CtcRecognizer::recognize_with_beam], reusing the latest preview's
    /// frame scores when available. The session's candidate limit wins.
    pub fn finish_with_beam(self, beam: BeamOptions<'_>) -> Result<Recognition, Error> {
        match self.encoded {
            Some(line) => line.decode(&self.ink, beam),
            None => self
                .model
                .recognize_with_beam(&self.ink, &self.options, beam),
        }
    }

    /// [Self::finish_with_beam] with test-time augmentation: exactly
    /// [CtcRecognizer::recognize_tta] on the session's ink, reusing the
    /// latest preview's frame scores for the plain reading. Previews never
    /// use TTA; only this final reading does (ADR 0051).
    pub fn finish_with_tta(self, beam: BeamOptions<'_>, tta: Tta) -> Result<Recognition, Error> {
        self.model.augmented(
            &self.ink,
            &self.options,
            beam,
            tta.variants(),
            TTA_POOL,
            self.encoded,
        )
    }
}
