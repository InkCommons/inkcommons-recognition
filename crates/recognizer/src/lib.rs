//! Handwriting recognition for InkCommons.
//!
//! Use [`Recognizer`] for pen trajectories and [`offline`] for RGB8 lines.
//! Image alignments use the standalone [`v2`] result contract, maths regions
//! the [`math`] result contract, isolated maths symbols the [`symbol`]
//! features and the strokes of a maths region the [`stroke_graph`]
//! features, scored by the [`symbol_mlp`] models. The crate builds for native targets and
//! `wasm32-unknown-unknown`.
//! See `ROADMAP.md` for the plan.
//!
//! The ink passed to a [`Recognizer`] is read only. Results refer to strokes and
//! points by index so callers can store them next to the original InkML.

pub mod bowl;
mod ctc;
pub use ctc::debug;
pub mod decode;
pub mod fusion;
mod ink;
pub mod lines;
pub mod marks;
pub mod math;
pub mod math_align;
pub mod math_parse;
pub mod math_prior;
pub mod math_structure;
pub mod metrics;
pub mod offline;
pub mod page;
pub mod preprocess;
mod recognizer;
mod result;
pub mod stroke_graph;
pub mod symbol;
pub mod symbol_mlp;
pub mod text_align;
pub mod v2;
mod weights;

pub use ctc::{
    Augment, CtcRecognizer, IncrementalRecognizer, RebuildOptions, RebuildProgress, RebuildReport,
    Tta, WriterAdapter, WriterRebuild, WriterScore, WriterStep, TTA_POOL,
};
pub use ink::{Ink, Point, Stroke};
pub use recognizer::{Error, Options, Recognizer};
pub use result::{Candidate, InkRange, Model, Recognition, Span, SpanKind, RESULT_VERSION};
