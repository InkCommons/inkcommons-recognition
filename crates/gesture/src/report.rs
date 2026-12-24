use inkcommons_recognizer::InkRange;

/// Version of the standalone format in docs/spec/gesture-report.md.
pub const REPORT_VERSION: u32 = 4;

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize),
    serde(rename_all = "camelCase")
)]
pub struct Report {
    pub version: u32,
    pub text: String,
    pub hand: &'static str,
    /// Decimal u64, also exact in JavaScript.
    pub seed: String,
    /// Resolved settings of the model, every field present.
    pub settings: crate::Settings,
    /// Source units per Cursive unit.
    pub scale: Option<f64>,
    /// Additional rightward shear applied to the model.
    pub slant_delta: Option<f64>,
    /// One entry per original Unicode scalar, including spaces.
    pub characters: Vec<Character>,
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize),
    serde(rename_all = "camelCase")
)]
pub struct Character {
    pub index: u32,
    pub character: char,
    pub status: Status,
    pub source: Vec<InkRange>,
    pub model: Vec<InkRange>,
    /// Written height divided by fitted model height.
    pub height_ratio: Option<f64>,
    /// Local shear difference before fitting the line.
    pub slant_delta: Option<f64>,
    /// Mean matched stroke DTW distance in nominal x-heights.
    pub shape_distance: Option<f64>,
    /// In source capture order, one entry per matched stroke.
    pub matches: Vec<StrokeMatch>,
    pub findings: Vec<Finding>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize),
    serde(rename_all = "camelCase")
)]
pub enum Status {
    Compared,
    NoModelInk,
    Unaligned,
    Fragmented,
    PartialTrace,
    InsufficientInk,
    /// No emission frame gives this scalar a majority of the class mass.
    WeakEmission,
    /// A detached stroke lacks independent support from page analysis.
    UnconfirmedMark,
    /// The reference and observed joins disagree on ownership or location.
    UncertainBoundary,
    /// Findings change when a plausible alternative split is used.
    BoundarySensitive,
    /// The line alignment as a whole has too little model confidence.
    RejectedAlignment,
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize),
    serde(rename_all = "camelCase")
)]
pub struct StrokeMatch {
    pub source_stroke: u32,
    pub model_stroke: u32,
    pub reversed: bool,
    pub distance: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct Finding {
    pub kind: Kind,
    pub severity: Severity,
    /// Source ordinal for direction, a restart or an unexpected connection.
    pub stroke: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize),
    serde(rename_all = "camelCase")
)]
pub enum Kind {
    StrokeCount,
    StrokeOrder,
    StrokeDirection,
    ExtraLift,
    MissingLift,
    Proportions,
    Slant,
    Shape,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize),
    serde(rename_all = "lowercase")
)]
pub enum Severity {
    Minor,
    Major,
}
