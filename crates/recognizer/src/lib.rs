//! Online handwriting recognition for InkCommons.
//!
//! The crate works on pen trajectories, never on images. It builds for native
//! targets and for `wasm32-unknown-unknown`. See `ROADMAP.md` for the plan.
//!
//! The ink passed to a [`Recognizer`] is read only. Results refer to strokes and
//! points by index so callers can store them next to the original InkML.

mod ctc;
pub mod decode;
mod ink;
pub mod metrics;
pub mod page;
pub mod preprocess;
mod recognizer;
mod result;

pub use ctc::{
    CtcRecognizer, IncrementalRecognizer, RebuildOptions, RebuildProgress, RebuildReport,
    WriterAdapter, WriterRebuild, WriterScore, WriterStep,
};
pub use ink::{Ink, Point, Stroke};
pub use recognizer::{Error, Options, Recognizer};
pub use result::{Candidate, InkRange, Model, Recognition, Span, SpanKind, RESULT_VERSION};
