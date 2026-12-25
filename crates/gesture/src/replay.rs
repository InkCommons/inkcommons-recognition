//! Timed school examples. Only original, linked ink can supply a comparison.
use crate::{alignment, compare_layout, Alignment, FrenchHand, Report, Settings};
use inkcommons_cursive::{export_inkml, Gesture, MarkTiming, PenPoint};
use inkcommons_recognizer::{v2, Ink, InkRange, Recognition, Span, SpanKind};

/// Select an explicitly confirmed reading. Check source revisions on the host.
pub enum Reading<'a> {
    Text(&'a str),
    /// Confirmed text with known v1 character links, e.g. profile truth.
    Aligned(&'a str, &'a [Span]),
    V1(&'a Recognition, usize),
    V2(&'a v2::Recognition, usize),
}

#[derive(Clone, Copy, Debug, Default)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Deserialize),
    serde(rename_all = "camelCase")
)]
pub enum Fit {
    #[default]
    None,
    Ink,
    Regions,
}

/// Optional overrides apply after choosing the fit. Origin is the top left
/// of the sheared bounds. Without a fit or origin the baseline stays at zero.
#[derive(Clone, Copy, Debug, Default)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Deserialize),
    serde(default, deny_unknown_fields, rename_all = "camelCase")
)]
pub struct Placement {
    pub fit: Fit,
    pub scale: Option<f64>,
    pub slant_delta: Option<f64>,
    pub origin: Option<[f64; 2]>,
}

#[derive(Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize),
    serde(rename_all = "camelCase")
)]
pub struct Replay {
    pub label: &'static str,
    pub text: String,
    pub hand: &'static str,
    pub seed: String,
    /// Resolved settings, every field present. Omitted request fields
    /// take the preset's defaults.
    pub settings: Settings,
    /// Schematic pen direction from nib to grip, clockwise degrees from +x
    /// on the page. Cursive's illustrative posture, not a measurement.
    pub grip_angle: f64,
    pub candidate: Option<usize>,
    pub image: Option<v2::ImageSource>,
    pub spans: Vec<v2::Span>,
    pub characters: Vec<Letter>,
    pub report: Option<Report>,
    pub inkml: String,
    /// Same PenPoint stream as Cursive's ICgs player. Wasm exposes it separately.
    #[cfg_attr(feature = "serde", serde(skip))]
    pub points: Vec<PenPoint>,
}

#[derive(Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize),
    serde(rename_all = "camelCase")
)]
pub struct Letter {
    pub index: u32,
    pub character: char,
    /// Indices in Replay.spans. Word links stay on the reading.
    pub source_spans: Vec<usize>,
    pub strokes: Vec<Cue>,
}

#[derive(Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize),
    serde(rename_all = "camelCase")
)]
pub struct Cue {
    /// One-based within this scalar. A joined run can start inside a trace.
    pub number: usize,
    pub model: InkRange,
    pub start: [f64; 2],
    pub arrow_to: Option<[f64; 2]>,
    /// Cursive's mark schedule, absent for body and extra body strokes.
    pub mark_timing: Option<&'static str>,
}

/// Passing captured ink opts into M5.3 comparison for ink-linked readings.
/// No ink is reconstructed from regions. Placement never changes the report.
/// The report uses the same settings as the demonstration.
pub fn replay(
    reading: Reading<'_>,
    hand: FrenchHand,
    seed: u64,
    settings: &Settings,
    placement: Placement,
    captured: Option<&Ink>,
) -> Result<Replay, &'static str> {
    let (text, language, candidate, image, spans) = match reading {
        Reading::Text(text) => (text, "und", None, None, vec![]),
        Reading::Aligned(text, spans) => {
            Span::validate_all(spans, text, captured)?;
            let spans = spans
                .iter()
                .map(|s| v2::Span {
                    kind: s.kind,
                    chars: s.chars.clone(),
                    ink: s.ink.clone(),
                    regions: vec![],
                })
                .collect();
            (text, "und", None, None, spans)
        }
        Reading::V1(result, index) => {
            let promoted = v2::Recognition::try_from(result.clone())?;
            return replay(
                Reading::V2(&promoted, index),
                hand,
                seed,
                settings,
                placement,
                captured,
            );
        }
        Reading::V2(result, index) => {
            if captured.is_some() {
                result.validate_for(captured, result.image.as_ref())?;
            } else {
                result.validate()?;
            }
            if result.partial {
                return Err("expected a final reading");
            }
            let c = result.candidates.get(index).ok_or("unknown candidate")?;
            (
                c.text.as_str(),
                result.language.as_str(),
                Some(index),
                result.image.clone(),
                c.spans.clone(),
            )
        }
    };
    let mut gesture = alignment::plan(text, hand, seed, settings)?;
    let report = if let Some(ink) = captured.filter(|_| spans.iter().any(|s| !s.ink.is_empty())) {
        let links: Vec<_> = spans
            .iter()
            .filter(|s| !s.ink.is_empty())
            .map(|s| Span {
                kind: s.kind,
                chars: s.chars.clone(),
                ink: s.ink.clone(),
            })
            .collect();
        let source = Alignment::new(ink, text, &links)?;
        let model = alignment::reference(text, hand, seed, settings, &gesture);
        Some(compare_layout(ink, &source, &model, &[], None)?)
    } else {
        None
    };
    placement.apply(
        &mut gesture.points,
        &spans,
        image.as_ref(),
        captured.zip(report.as_ref()),
    )?;
    let mut inkml = export_inkml(text, &gesture.points, hand.name(), seed, language)
        .map_err(|_| "cannot export school example")?;
    if !settings.is_default() {
        record(&mut inkml, &settings.resolved_json(hand))?;
    }

    let characters = cues(text, &spans, &gesture);
    Ok(Replay {
        label: "School example",
        text: text.into(),
        hand: hand.name(),
        seed: seed.to_string(),
        settings: settings.resolve(hand),
        grip_angle: settings.writer().grip_angle(),
        candidate,
        image,
        spans,
        characters,
        report,
        inkml,
        points: gesture.points,
    })
}

/// Annotation type for explicitly chosen settings. Profile v1 leaves other
/// annotation types to their producers, so readers ignore it.
pub const SETTINGS_ANNOTATION: &str = "inkcommons-gesture-settings";

// The JSON holds only fixed names and finite numbers, so it is also safe
// XML character data. Insert it before the profile annotation.
fn record(inkml: &mut String, json: &str) -> Result<(), &'static str> {
    let at = inkml
        .find(r#"  <annotation type="inkcommons-profile""#)
        .ok_or("cannot record replay settings")?;
    inkml.insert_str(
        at,
        &format!(
            "  <annotation type=\"{SETTINGS_ANNOTATION}\" encoding=\"application/json\">{json}</annotation>\n"
        ),
    );
    Ok(())
}

fn cues(text: &str, spans: &[v2::Span], gesture: &Gesture) -> Vec<Letter> {
    let mut characters: Vec<_> = text
        .chars()
        .enumerate()
        .map(|(i, character)| Letter {
            index: i as u32,
            character,
            source_spans: vec![],
            strokes: vec![],
        })
        .collect();
    for (i, span) in spans.iter().enumerate() {
        if span.kind == SpanKind::Character {
            characters[span.chars.start as usize].source_spans.push(i);
        }
    }
    let points = &gesture.points;
    let mut marks = gesture.marks.iter().peekable();
    let mut offset = 0;
    for (stroke, path) in points.chunk_by(|_, p| p.pen_down != 0).enumerate() {
        let mark_timing = marks
            .next_if(|m| m.range.start == offset)
            .map(|m| match m.timing {
                MarkTiming::Letter => "letter",
                MarkTiming::Lift => "lift",
                MarkTiming::Word => "word",
            });
        for (model, run) in alignment::runs(stroke, path) {
            let first = run[0];
            let strokes = &mut characters[first.letter as usize].strokes;
            strokes.push(Cue {
                number: strokes.len() + 1,
                model,
                start: [first.x, first.y],
                arrow_to: run
                    .iter()
                    .find(|p| p.x != first.x || p.y != first.y)
                    .map(|p| [p.x, p.y]),
                mark_timing,
            });
        }
        offset += path.len();
    }
    characters
}

struct Bounds {
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
}

fn bounds(mut points: impl Iterator<Item = [f64; 2]>) -> Result<Bounds, &'static str> {
    let [x, y] = points.next().ok_or("no points for replay placement")?;
    let mut b = Bounds {
        left: x,
        top: y,
        right: x,
        bottom: y,
    };
    for [x, y] in points {
        b.left = b.left.min(x);
        b.top = b.top.min(y);
        b.right = b.right.max(x);
        b.bottom = b.bottom.max(y);
    }
    Ok(b)
}

impl Placement {
    fn apply(
        self,
        points: &mut [PenPoint],
        spans: &[v2::Span],
        image: Option<&v2::ImageSource>,
        paired: Option<(&Ink, &Report)>,
    ) -> Result<(), &'static str> {
        let fit = match self.fit {
            Fit::Ink => Some(paired.ok_or("ink fit needs linked captured ink")?),
            _ => None,
        };
        let shear = self
            .slant_delta
            .or_else(|| fit.and_then(|(_, r)| r.slant_delta))
            .unwrap_or(0.);
        let model = bounds(points.iter().map(|p| [p.x - shear * p.y, p.y]))?;
        let (scale, origin) = if let Some((ink, report)) = fit {
            let b = bounds(
                report
                    .characters
                    .iter()
                    .flat_map(|c| &c.source)
                    .flat_map(|r| {
                        ink.strokes[r.stroke as usize].points[r.start as usize..r.end as usize]
                            .iter()
                            .map(|p| [p.x.into(), p.y.into()])
                    }),
            )?;
            (
                self.scale
                    .or(report.scale)
                    .ok_or("cannot estimate ink scale")?,
                Some([b.left, b.top]),
            )
        } else if let Fit::Regions = self.fit {
            let page = image.ok_or("region fit needs an image")?;
            // Only the display rotates. Preserve the stored polygons exactly.
            let b = bounds(
                spans
                    .iter()
                    .flat_map(|s| &s.regions)
                    .flat_map(|r| &r.polygon)
                    .map(|&[x, y]| {
                        match page.orientation {
                            90 => [page.height - y, x],
                            180 => [page.width - x, page.height - y],
                            270 => [y, page.width - x],
                            _ => [x, y],
                        }
                        .map(f64::from)
                    }),
            )?;
            let scale = ((b.right - b.left) / (model.right - model.left))
                .min((b.bottom - b.top) / (model.bottom - model.top));
            (self.scale.unwrap_or(scale), Some([b.left, b.top]))
        } else {
            (self.scale.unwrap_or(1.), None)
        };
        if !scale.is_finite() || scale <= 0. || !shear.is_finite() {
            return Err("invalid replay scale or slant");
        }
        let [dx, dy] = self
            .origin
            .or(origin)
            .map(|[x, y]| [x - model.left * scale, y - model.top * scale])
            .unwrap_or_default();
        for p in points {
            p.x = (p.x - shear * p.y) * scale + dx;
            p.y = p.y * scale + dy;
            if !(p.x as f32).is_finite() || !(p.y as f32).is_finite() {
                return Err("invalid replay coordinates");
            }
        }
        Ok(())
    }
}
