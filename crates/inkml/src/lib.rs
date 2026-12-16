//! Read and write the subset of [InkML](https://www.w3.org/TR/InkML/) used by
//! InkCommons Recognition.
//!
//! Supported: a default or explicit `traceFormat` with `X`, `Y` and the optional
//! `T` (time) and `F` (force) channels, explicit point values in `trace`, and
//! `annotation` elements with a `type` attribute. Difference-encoded values
//! (`'`, `"`, `!`), `traceGroup`, `traceView` and contexts are rejected or
//! ignored for now. Unknown channels are skipped. Reading never changes the
//! source document: keep the original bytes if you need to write it back.

use inkcommons_recognizer::{Ink, Point, Stroke};
use quick_xml::events::Event;
use quick_xml::Reader;

/// Ink and annotations read from an InkML document.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Document {
    pub ink: Ink,
    /// `(type, text)` pairs of top-level annotations, in document order.
    pub annotations: Vec<(String, String)>,
}

impl Document {
    /// Text of the first annotation of the given type, such as `truth`.
    pub fn annotation(&self, kind: &str) -> Option<&str> {
        self.annotations
            .iter()
            .find(|(k, _)| k == kind)
            .map(|(_, v)| v.as_str())
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Xml(String),
    /// The trace uses a feature this reader does not support.
    Unsupported(String),
    /// A value could not be parsed or a point has too few values.
    InvalidTrace(String),
    /// The format has no X or no Y channel.
    MissingChannel,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Xml(m) => write!(f, "invalid XML: {m}"),
            Self::Unsupported(m) => write!(f, "unsupported InkML: {m}"),
            Self::InvalidTrace(m) => write!(f, "invalid trace: {m}"),
            Self::MissingChannel => f.write_str("trace format lacks X or Y"),
        }
    }
}

impl std::error::Error for Error {}

#[derive(Clone, Copy, PartialEq)]
enum Channel {
    X,
    Y,
    T,
    F,
    Other,
}

pub fn read(source: &str) -> Result<Document, Error> {
    let mut reader = Reader::from_str(source);
    reader.config_mut().trim_text(false);
    let xml = |e: quick_xml::Error| Error::Xml(e.to_string());
    let mut doc = Document::default();
    let mut channels: Vec<Channel> = vec![Channel::X, Channel::Y];
    let mut explicit_format = false;
    let mut in_format = false;
    let mut text_target: Option<Target> = None;
    let mut buffer = String::new();
    let mut depth = 0usize;
    loop {
        match reader.read_event().map_err(xml)? {
            Event::Start(e) => {
                depth += 1;
                let name = e.local_name();
                match name.as_ref() {
                    "traceFormat" if depth == 2 => {
                        in_format = true;
                        explicit_format = true;
                        channels.clear();
                    }
                    "trace" => text_target = Some(Target::Trace),
                    "annotation" if depth == 2 => {
                        let kind = attribute(&e, "type")?.unwrap_or_default();
                        text_target = Some(Target::Annotation(kind));
                    }
                    "traceGroup" | "traceView" => {}
                    _ => {}
                }
                buffer.clear();
            }
            Event::Empty(e) => {
                if in_format && e.local_name().as_ref() == "channel" {
                    channels.push(match attribute(&e, "name")?.as_deref() {
                        Some("X") => Channel::X,
                        Some("Y") => Channel::Y,
                        Some("T") => Channel::T,
                        Some("F") => Channel::F,
                        _ => Channel::Other,
                    });
                }
            }
            Event::Text(t) => {
                if text_target.is_some() {
                    buffer.push_str(&t.xml10_content());
                }
            }
            Event::GeneralRef(r) => {
                if text_target.is_some() {
                    if let Some(c) = r.resolve_char_ref().map_err(xml)? {
                        buffer.push(c);
                        continue;
                    }
                    buffer.push_str(match &*r {
                        "amp" => "&",
                        "lt" => "<",
                        "gt" => ">",
                        "quot" => "\"",
                        "apos" => "'",
                        other => return Err(Error::Unsupported(format!("entity {other}"))),
                    });
                }
            }
            Event::End(e) => {
                match e.local_name().as_ref() {
                    "traceFormat" => in_format = false,
                    "trace" => {
                        if !explicit_format {
                            channels = vec![Channel::X, Channel::Y];
                        }
                        doc.ink.strokes.push(parse_trace(&buffer, &channels)?);
                        text_target = None;
                    }
                    "annotation" => {
                        if let Some(Target::Annotation(kind)) = text_target.take() {
                            doc.annotations.push((kind, buffer.trim().to_string()));
                        }
                    }
                    _ => {}
                }
                depth = depth.saturating_sub(1);
            }
            Event::Eof => break,
            _ => {}
        }
    }
    if !channels.contains(&Channel::X) || !channels.contains(&Channel::Y) {
        return Err(Error::MissingChannel);
    }
    Ok(doc)
}

enum Target {
    Trace,
    Annotation(String),
}

fn attribute(e: &quick_xml::events::BytesStart, key: &str) -> Result<Option<String>, Error> {
    for a in e.attributes() {
        let a = a.map_err(|e| Error::Xml(e.to_string()))?;
        if a.key.local_name().as_ref() == key {
            return Ok(Some(
                a.normalized_value(quick_xml::XmlVersion::Implicit1_0)
                    .map_err(|e| Error::Xml(e.to_string()))?
                    .into_owned(),
            ));
        }
    }
    Ok(None)
}

fn parse_trace(text: &str, channels: &[Channel]) -> Result<Stroke, Error> {
    let mut points = Vec::new();
    for sample in text.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        if sample.contains(['\'', '"', '!', '?', '*']) {
            return Err(Error::Unsupported(
                "difference-encoded or wildcard trace values".into(),
            ));
        }
        let values: Vec<&str> = sample.split_whitespace().collect();
        if values.len() < channels.len() {
            return Err(Error::InvalidTrace(format!("too few values in {sample:?}")));
        }
        let mut point = Point::new(0.0, 0.0);
        for (channel, value) in channels.iter().zip(values) {
            let v: f32 = value
                .parse()
                .map_err(|_| Error::InvalidTrace(format!("not a number: {value:?}")))?;
            match channel {
                Channel::X => point.x = v,
                Channel::Y => point.y = v,
                Channel::T => point.t = Some(v),
                Channel::F => point.pressure = Some(v),
                Channel::Other => {}
            }
        }
        points.push(point);
    }
    Ok(Stroke { points })
}

/// Write ink and top-level annotations as an InkML document with X, Y, T and F channels.
///
/// Missing time or force values are written as 0. Values use three decimals,
/// time one decimal.
pub fn write(ink: &Ink, annotations: &[(&str, &str)]) -> String {
    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<ink xmlns=\"http://www.w3.org/2003/InkML\">\n  <traceFormat>\n    <channel name=\"X\" type=\"decimal\"/>\n    <channel name=\"Y\" type=\"decimal\"/>\n    <channel name=\"T\" type=\"decimal\" units=\"ms\"/>\n    <channel name=\"F\" type=\"decimal\"/>\n  </traceFormat>\n",
    );
    for (kind, text) in annotations {
        out.push_str(&format!(
            "  <annotation type=\"{}\">{}</annotation>\n",
            escape(kind),
            escape(text)
        ));
    }
    for (i, stroke) in ink.strokes.iter().enumerate() {
        let data: Vec<String> = stroke
            .points
            .iter()
            .map(|p| {
                format!(
                    "{:.3} {:.3} {:.1} {:.3}",
                    p.x,
                    p.y,
                    p.t.unwrap_or(0.0),
                    p.pressure.unwrap_or(0.0)
                )
            })
            .collect();
        out.push_str(&format!(
            "  <trace id=\"t{i}\">{}</trace>\n",
            data.join(", ")
        ));
    }
    out.push_str("</ink>\n");
    out
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
