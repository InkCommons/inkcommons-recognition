// SPDX-FileCopyrightText: 2026 InkCommons contributors
// SPDX-License-Identifier: MIT

//! Preliminary, source-unit measurements of captured or generated ink.
//!
//! This crate does not determine the provenance or physical units of an InkML
//! projection. The original XML must remain available to the caller. Time is
//! only interpreted when the caller explicitly verifies its unit and clock;
//! pressure remains unavailable until channel metadata is preserved.

/// Moved to the recognizer so that the gesture comparison can share it.
pub use inkcommons_recognizer::text_align as align;
pub mod coherence;
pub mod engine;
pub mod fidelity;
pub mod layout;
pub mod page;
pub mod population;
pub mod profile;
pub mod report;
pub mod style;

use inkcommons_recognizer::{Ink, Point, Stroke};
use serde::Serialize;

/// Stable first-slice report version, independent of the recognition profile.
pub const REPORT_VERSION: &str = "0.1.0";

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
/// Whether the reported value is available under this method's assumptions.
pub enum Status {
    /// A finite value was calculated from the provided coordinates.
    Measured,
    /// A finite derived estimate, not a directly captured channel.
    Estimated,
    /// No value is provided; see the accompanying reason.
    Unavailable,
}

/// Caller-verified units for each trace's own monotonically increasing clock.
///
/// The InkML projection does not preserve unit or clock metadata. Supplying a
/// variant is an explicit caller assertion, not a check performed by this crate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TimeUnit {
    Milliseconds,
    Seconds,
}

/// A source document identifier supplied by the caller, not its contents.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Source {
    /// Caller-supplied identifier; avoid putting private paths in reports.
    pub document_id: String,
    /// Coordinates have not been calibrated or converted to physical units.
    pub coordinate_system: &'static str,
    /// Whether this ink is human, synthetic or inferred is not determined here.
    pub origin: &'static str,
    /// Present only when the caller explicitly attests to the time unit.
    pub time_unit: Option<TimeUnit>,
}

/// One versioned measurement and the reason for an unavailable result.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Measurement {
    pub metric_id: &'static str,
    pub definition_version: &'static str,
    pub level: &'static str,
    pub value: Option<f64>,
    /// `source_unit` is an unknown coordinate unit; `1` is dimensionless.
    pub unit: Option<&'static str>,
    /// No numerical uncertainty estimate is available in this first slice.
    pub uncertainty: Option<f64>,
    pub status: Status,
    pub reason: Option<&'static str>,
    pub method: &'static str,
}

/// One original trace, identified by ordinal and optionally its InkML id.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct StrokeReport {
    pub ordinal: usize,
    pub trace_id: Option<String>,
    pub point_count: usize,
    pub measurements: Vec<Measurement>,
}

/// Graphometric measurements without modifying the input or original XML.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Report {
    pub schema_version: &'static str,
    pub software_version: &'static str,
    pub preprocessing: &'static str,
    pub source: Source,
    pub strokes: Vec<StrokeReport>,
}

/// Validation error. Non-finite values are never silently skipped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MeasureError {
    NonFiniteCoordinate { stroke: usize, point: usize },
    TooManyTraceIds,
    EmptyDocumentId,
}

fn measured(id: &'static str, value: f64, unit: &'static str, method: &'static str) -> Measurement {
    Measurement {
        metric_id: id,
        definition_version: "0.1.0",
        level: "stroke",
        value: Some(value),
        unit: Some(unit),
        uncertainty: None,
        status: Status::Measured,
        reason: None,
        method,
    }
}
fn estimated(
    id: &'static str,
    value: f64,
    unit: &'static str,
    method: &'static str,
) -> Measurement {
    let mut result = measured(id, value, unit, method);
    result.status = Status::Estimated;
    result
}

// Net and absolute turns of the observed polyline. A zero-length segment has
// no direction. Exact reversals have no well-defined sign in the source plane.
fn turning_angles(points: &[Point]) -> (Measurement, Measurement) {
    const SIGNED: &str = "stroke.signed_turning_angle";
    const UNSIGNED: &str = "stroke.unsigned_turning_angle";
    const METHOD: &str = "unsmoothed_polyline_turns";
    if points.is_empty() {
        return (
            unavailable(SIGNED, "empty_stroke", METHOD),
            unavailable(UNSIGNED, "empty_stroke", METHOD),
        );
    }
    let mut previous: Option<(f64, f64)> = None;
    let (mut net, mut absolute, mut count, mut ambiguous) = (0.0, 0.0, 0_usize, false);
    for pair in points.windows(2) {
        let dx = f64::from(pair[1].x) - f64::from(pair[0].x);
        let dy = f64::from(pair[1].y) - f64::from(pair[0].y);
        if dx == 0.0 && dy == 0.0 {
            continue;
        }
        if let Some((px, py)) = previous {
            let cross = px * dy - py * dx;
            let dot = px * dx + py * dy;
            let angle = cross.atan2(dot);
            absolute += angle.abs();
            if cross == 0.0 && dot < 0.0 {
                ambiguous = true;
            } else {
                net += angle;
            }
            count += 1;
        }
        previous = Some((dx, dy));
    }
    if count == 0 {
        return (
            unavailable(SIGNED, "insufficient_nonzero_segments", METHOD),
            unavailable(UNSIGNED, "insufficient_nonzero_segments", METHOD),
        );
    }
    let signed = if ambiguous {
        unavailable(SIGNED, "opposite_direction_ambiguous", METHOD)
    } else {
        estimated(SIGNED, net, "rad", METHOD)
    };
    (signed, estimated(UNSIGNED, absolute, "rad", METHOD))
}

fn unavailable(id: &'static str, reason: &'static str, method: &'static str) -> Measurement {
    Measurement {
        metric_id: id,
        definition_version: "0.1.0",
        level: "stroke",
        value: None,
        unit: None,
        uncertainty: None,
        status: Status::Unavailable,
        reason: Some(reason),
        method,
    }
}

/// Measure the exact polyline of each trace, in its unverified source units.
///
/// `trace_ids` may be empty; when supplied it cannot exceed the number of
/// strokes. Missing identifiers are represented by `None`. No interpolation,
/// smoothing, segmentation or normalization is performed.
pub fn measure(
    ink: &Ink,
    document_id: &str,
    trace_ids: &[Option<String>],
) -> Result<Report, MeasureError> {
    if document_id.trim().is_empty() {
        return Err(MeasureError::EmptyDocumentId);
    }
    if trace_ids.len() > ink.strokes.len() {
        return Err(MeasureError::TooManyTraceIds);
    }
    let mut strokes = Vec::with_capacity(ink.strokes.len());
    for (ordinal, stroke) in ink.strokes.iter().enumerate() {
        let mut min_x = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        let mut length = 0.0_f64;
        let mut previous: Option<(f64, f64)> = None;
        for (index, point) in stroke.points.iter().enumerate() {
            if !point.x.is_finite() || !point.y.is_finite() {
                return Err(MeasureError::NonFiniteCoordinate {
                    stroke: ordinal,
                    point: index,
                });
            }
            let (x, y) = (f64::from(point.x), f64::from(point.y));
            min_x = min_x.min(x);
            max_x = max_x.max(x);
            min_y = min_y.min(y);
            max_y = max_y.max(y);
            if let Some((px, py)) = previous {
                length += (x - px).hypot(y - py);
            }
            previous = Some((x, y));
        }
        let mut measurements = Vec::with_capacity(9);
        if let (Some(first), Some(last)) = (stroke.points.first(), stroke.points.last()) {
            let displacement = (f64::from(last.x) - f64::from(first.x))
                .hypot(f64::from(last.y) - f64::from(first.y));
            measurements.push(measured(
                "stroke.bounding_box_width",
                max_x - min_x,
                "source_unit",
                "axis_aligned_extent",
            ));
            measurements.push(measured(
                "stroke.bounding_box_height",
                max_y - min_y,
                "source_unit",
                "axis_aligned_extent",
            ));
            measurements.push(measured(
                "stroke.arc_length",
                length,
                "source_unit",
                "observed_polyline_sum",
            ));
            measurements.push(if length > 0.0 {
                measured(
                    "stroke.straightness",
                    displacement / length,
                    "1",
                    "endpoint_displacement_over_arc_length",
                )
            } else {
                unavailable(
                    "stroke.straightness",
                    "zero_arc_length",
                    "endpoint_displacement_over_arc_length",
                )
            });
        } else {
            for id in [
                "stroke.bounding_box_width",
                "stroke.bounding_box_height",
                "stroke.arc_length",
                "stroke.straightness",
            ] {
                measurements.push(unavailable(id, "empty_stroke", "not_applicable"));
            }
        }
        let (signed_turn, unsigned_turn) = turning_angles(&stroke.points);
        measurements.push(signed_turn);
        measurements.push(unsigned_turn);
        let time_reason = time_problem(stroke).unwrap_or("time_units_and_clock_not_verified");
        let pressure_reason = if stroke.points.is_empty() {
            "empty_stroke"
        } else if stroke.points.iter().all(|p| p.pressure.is_none()) {
            "missing_pressure_channel"
        } else if stroke.points.iter().any(|p| p.pressure.is_none()) {
            "incomplete_pressure_channel"
        } else if stroke
            .points
            .iter()
            .any(|p| p.pressure.is_some_and(|v| !v.is_finite()))
        {
            "non_finite_pressure"
        } else {
            "pressure_calibration_not_verified"
        };
        measurements.push(unavailable("stroke.duration", time_reason, "not_evaluated"));
        measurements.push(unavailable(
            "stroke.mean_velocity",
            time_reason,
            "not_evaluated",
        ));
        measurements.push(unavailable(
            "stroke.mean_pressure",
            pressure_reason,
            "not_evaluated",
        ));
        strokes.push(StrokeReport {
            ordinal,
            trace_id: trace_ids.get(ordinal).cloned().flatten(),
            point_count: stroke.points.len(),
            measurements,
        });
    }
    Ok(Report {
        schema_version: REPORT_VERSION,
        software_version: env!("CARGO_PKG_VERSION"),
        preprocessing: "none",
        source: Source {
            document_id: document_id.into(),
            coordinate_system: "unverified_source_units",
            origin: "unknown",
            time_unit: None,
        },
        strokes,
    })
}

// Distinguish invalid sample sequences from absent metadata. No clock relation
// between traces is assumed, even when both traces have usable local timing.
fn time_problem(stroke: &Stroke) -> Option<&'static str> {
    if stroke.points.is_empty() {
        return Some("empty_stroke");
    }
    if stroke.points.iter().all(|p| p.t.is_none()) {
        return Some("missing_time_channel");
    }
    if stroke.points.iter().any(|p| p.t.is_none()) {
        return Some("incomplete_time_channel");
    }
    if stroke
        .points
        .iter()
        .any(|p| p.t.is_some_and(|t| !t.is_finite()))
    {
        return Some("non_finite_time");
    }
    if stroke.points.len() < 2 {
        return Some("insufficient_time_points");
    }
    if stroke.points.windows(2).any(|p| p[0].t >= p[1].t) {
        return Some("non_increasing_time");
    }
    None
}

/// Measure ink with an explicitly caller-verified unit for each trace's clock.
///
/// The caller must verify that each projected T channel uses the stated unit
/// and a consistent clock within its trace. The InkML parser does not verify
/// units, context transformations or time precision. Traces are treated
/// independently; pen-up times and inter-trace pauses are never inferred.
/// Duplicate, decreasing, missing and non-finite times yield unavailable
/// duration and velocity. Coordinates remain in unverified source units.
/// Mean velocity is an estimate based on polyline length divided by elapsed
/// time; it is not an instantaneous velocity or a physically calibrated speed.
pub fn measure_with_time(
    ink: &Ink,
    document_id: &str,
    trace_ids: &[Option<String>],
    unit: TimeUnit,
) -> Result<Report, MeasureError> {
    let mut report = measure(ink, document_id, trace_ids)?;
    report.source.time_unit = Some(unit);
    for (stroke, result) in ink.strokes.iter().zip(&mut report.strokes) {
        if time_problem(stroke).is_some() {
            continue;
        }
        // All sample times are finite, present and strictly increasing here.
        let first = f64::from(stroke.points[0].t.expect("validated time"));
        let last = f64::from(
            stroke.points[stroke.points.len() - 1]
                .t
                .expect("validated time"),
        );
        let duration = (last - first)
            * match unit {
                TimeUnit::Milliseconds => 0.001,
                TimeUnit::Seconds => 1.0,
            };
        let length = result
            .measurements
            .iter()
            .find(|m| m.metric_id == "stroke.arc_length")
            .and_then(|m| m.value)
            .expect("nonempty stroke length");
        for measurement in &mut result.measurements {
            match measurement.metric_id {
                "stroke.duration" => {
                    *measurement = measured("stroke.duration", duration, "s", "elapsed_sample_time")
                }
                "stroke.mean_velocity" => {
                    *measurement = measured(
                        "stroke.mean_velocity",
                        length / duration,
                        "source_unit/s",
                        "polyline_length_over_elapsed_time",
                    );
                    measurement.status = Status::Estimated;
                }
                _ => {}
            }
        }
    }
    Ok(report)
}

/// Errors from the source-indexed InkML measurement entry point.
/// Parse failures are redacted: existing parser diagnostics may include ink.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InkmlMeasureError {
    InvalidOrUnsupportedInkml,
    Measurement(MeasureError),
}

/// The unmodified, borrowed source index and its separate measurement report.
/// Avoid logging source fragments: they can contain sensitive handwriting.
pub struct IndexedReport<'a> {
    pub source: inkcommons_inkml::SourceDocument<'a>,
    pub report: Report,
}

/// Measure supported InkML while retaining access to its original XML metadata.
///
/// The source index preserves exact element and attribute ranges, including
/// declared channel units, clock references and offsets. It does not resolve or
/// verify their semantics. `time_unit` is an explicit caller assertion; `None`
/// leaves duration and mean velocity unavailable. The XML is never rewritten.
pub fn measure_inkml<'a>(
    xml: &'a str,
    document_id: &str,
    time_unit: Option<TimeUnit>,
) -> Result<IndexedReport<'a>, InkmlMeasureError> {
    let source = inkcommons_inkml::read_with_source(xml)
        .map_err(|_| InkmlMeasureError::InvalidOrUnsupportedInkml)?;
    let report = match time_unit {
        Some(unit) => measure_with_time(
            &source.document.ink,
            document_id,
            &source.document.trace_ids,
            unit,
        ),
        None => measure(
            &source.document.ink,
            document_id,
            &source.document.trace_ids,
        ),
    }
    .map_err(InkmlMeasureError::Measurement)?;
    Ok(IndexedReport { source, report })
}
