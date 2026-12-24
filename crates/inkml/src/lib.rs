//! Read and write the subset of [InkML](https://www.w3.org/TR/InkML/) used by
//! InkCommons Recognition.
//!
//! Reads explicit X/Y samples, optional T/F, groups and the editor’s local
//! channel contexts. Unknown numeric channels are skipped in the projection.
//! Keep the XML as the source of truth. Enable the `profile` feature to read
//! and update v1 annotations without re-encoding any trace.

mod source;
pub use source::{read_with_source, SourceAttribute, SourceDocument, SourceElement};

use inkcommons_recognizer::{Ink, Point, Stroke};
use roxmltree::Node;
use std::collections::HashMap;

#[cfg(feature = "profile")]
pub mod math;
#[cfg(feature = "profile")]
pub mod profile;

const NS: &str = "http://www.w3.org/2003/InkML";

/// Ink and annotations read from an InkML document.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Document {
    pub ink: Ink,
    /// Existing xml:id values, indexed by original stroke ordinal.
    pub trace_ids: Vec<Option<String>>,
    /// `(type, text)` pairs of top-level annotations, in document order.
    pub annotations: Vec<(String, String)>,
    /// `timeString` of the first `<timestamp>` in the top-level `<context>`,
    /// as written: the absolute time the T channel counts from in the capture
    /// profile (docs/spec/inkml-profile.md). Not parsed or normalised here.
    pub timestamp: Option<String>,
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
    InvalidProfile(String),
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
            Self::InvalidProfile(m) => write!(f, "invalid InkML profile: {m}"),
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
    let xml = parse_xml(source)?;
    read_root(xml.root_element())
}

fn parse_xml(source: &str) -> Result<roxmltree::Document<'_>, Error> {
    roxmltree::Document::parse(source).map_err(|e| Error::Xml(e.to_string()))
}

fn attr<'a>(node: Node<'a, '_>, name: &str) -> Option<&'a str> {
    node.attributes()
        .find(|a| a.namespace().is_none() && a.name() == name)
        .map(|a| a.value())
}

fn xml_id<'a>(node: Node<'a, '_>) -> Option<&'a str> {
    node.attribute((roxmltree::NS_XML_URI, "id"))
}

fn content(node: Node<'_, '_>) -> Result<String, Error> {
    if node.children().any(|n| n.is_element()) {
        return Err(Error::Xml("expected text content".into()));
    }
    Ok(node
        .children()
        .filter(Node::is_text)
        .filter_map(|n| n.text())
        .collect())
}

fn channels(format: Node<'_, '_>) -> Result<Vec<Channel>, Error> {
    let mut channels = Vec::new();
    for child in format.children().filter(Node::is_element) {
        if child.tag_name().namespace() != format.tag_name().namespace() {
            continue;
        }
        match child.tag_name().name() {
            "channel" => channels.push(match attr(child, "name") {
                Some("X") => Channel::X,
                Some("Y") => Channel::Y,
                Some("T") => Channel::T,
                Some("F") => Channel::F,
                _ => Channel::Other,
            }),
            "intermittentChannels" => {
                return Err(Error::Unsupported("intermittent channels".into()))
            }
            _ => {}
        }
    }
    if !channels.contains(&Channel::X) || !channels.contains(&Channel::Y) {
        return Err(Error::MissingChannel);
    }
    Ok(channels)
}

type Formats = HashMap<String, Vec<Channel>>;

fn resolve<'a>(formats: &'a Formats, reference: &str) -> Result<&'a [Channel], Error> {
    reference
        .strip_prefix('#')
        .and_then(|id| formats.get(id))
        .map(Vec::as_slice)
        .ok_or_else(|| Error::Unsupported(format!("unresolved reference {reference}")))
}

fn context_format(
    node: Node<'_, '_>,
    formats: &Formats,
    contexts: &Formats,
    current: &[Channel],
) -> Result<Vec<Channel>, Error> {
    if let Some(inline) = node.children().find(|n| {
        n.has_tag_name("traceFormat") && n.tag_name().namespace() == node.tag_name().namespace()
    }) {
        channels(inline)
    } else if let Some(reference) = attr(node, "traceFormatRef") {
        Ok(resolve(formats, reference)?.to_vec())
    } else if let Some(reference) = attr(node, "contextRef") {
        Ok(resolve(contexts, reference)?.to_vec())
    } else {
        Ok(current.to_vec())
    }
}

fn read_root(root: Node<'_, '_>) -> Result<Document, Error> {
    let ns = root.tag_name().namespace();
    if !root.has_tag_name("ink") || !matches!(ns, None | Some(NS)) {
        return Err(Error::Xml("expected InkML root".into()));
    }
    let mut ids = std::collections::HashSet::new();
    for id in root.descendants().filter_map(xml_id) {
        if id.is_empty() || id.contains(char::is_whitespace) || !ids.insert(id) {
            return Err(Error::Xml(format!("invalid or duplicate xml:id {id:?}")));
        }
    }
    let mut doc = Document::default();
    let mut formats = Formats::new();
    let mut contexts = Formats::new();
    let default = [Channel::X, Channel::Y];
    let mut current = default.to_vec();
    let inkml = |n: &Node<'_, '_>| n.is_element() && n.tag_name().namespace() == ns;
    for node in root.children().filter(inkml) {
        match node.tag_name().name() {
            "definitions" => {
                for def in node.children().filter(inkml) {
                    let Some(id) = xml_id(def) else { continue };
                    match def.tag_name().name() {
                        "traceFormat" => {
                            formats.insert(id.into(), channels(def)?);
                        }
                        "context" => {
                            let format = context_format(def, &formats, &contexts, &default)?;
                            contexts.insert(id.into(), format);
                        }
                        _ => {}
                    }
                }
            }
            "traceFormat" => current = channels(node)?,
            "context" => {
                current = context_format(node, &formats, &contexts, &current)?;
                if doc.timestamp.is_none() {
                    doc.timestamp = node
                        .children()
                        .filter(inkml)
                        .find(|n| n.tag_name().name() == "timestamp")
                        .and_then(|n| attr(n, "timeString"))
                        .map(String::from);
                }
                if let Some(id) = xml_id(node) {
                    contexts.insert(id.into(), current.clone());
                }
            }
            "annotation" => doc.annotations.push((
                attr(node, "type").unwrap_or_default().into(),
                content(node)?,
            )),
            "traceGroup" | "trace" => {
                // Visit only physical traces. Views and embedded XML never add strokes.
                let mut pending = vec![(node, current.as_slice())];
                while let Some((item, inherited)) = pending.pop() {
                    let format = match attr(item, "contextRef") {
                        Some(reference) => resolve(&contexts, reference)?,
                        None => inherited,
                    };
                    if item.has_tag_name("traceGroup") {
                        pending.extend(
                            item.children()
                                .rev()
                                .filter(inkml)
                                .filter(|n| matches!(n.tag_name().name(), "traceGroup" | "trace"))
                                .map(|n| (n, format)),
                        );
                    } else {
                        doc.ink.strokes.push(parse_trace(&content(item)?, format)?);
                        doc.trace_ids.push(xml_id(item).map(String::from));
                    }
                }
            }
            _ => {}
        }
    }
    Ok(doc)
}

fn parse_trace(text: &str, channels: &[Channel]) -> Result<Stroke, Error> {
    let mut points = Vec::new();
    let text = text.trim_end();
    for sample in text
        .strip_suffix(',')
        .unwrap_or(text)
        .split(',')
        .map(str::trim)
    {
        if sample.contains(['\'', '"', '!', '?', '*']) {
            return Err(Error::Unsupported(
                "difference-encoded or wildcard trace values".into(),
            ));
        }
        let values: Vec<&str> = sample.split_whitespace().collect();
        if values.len() != channels.len() {
            return Err(Error::InvalidTrace(format!(
                "wrong channel count in {sample:?}"
            )));
        }
        let mut point = Point::new(0.0, 0.0);
        for (channel, value) in channels.iter().zip(values) {
            let v: f32 = value
                .parse()
                .map_err(|_| Error::InvalidTrace(format!("not a number: {value:?}")))?;
            if !v.is_finite() {
                return Err(Error::InvalidTrace("non-finite sample".into()));
            }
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
    let annotations: Vec<_> = annotations.iter().map(|&(k, v)| (k, None, v)).collect();
    write_document(ink, &annotations)
}

/// [`write`] with an optional `encoding` attribute per annotation.
fn write_document(ink: &Ink, annotations: &[(&str, Option<&str>, &str)]) -> String {
    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<ink xmlns=\"http://www.w3.org/2003/InkML\">\n  <context>\n    <traceFormat>\n      <channel name=\"X\" type=\"decimal\"/>\n      <channel name=\"Y\" type=\"decimal\"/>\n      <channel name=\"T\" type=\"decimal\" units=\"ms\"/>\n      <channel name=\"F\" type=\"decimal\"/>\n    </traceFormat>\n  </context>\n",
    );
    for (kind, encoding, text) in annotations {
        let encoding = encoding
            .map(|e| format!(" encoding=\"{}\"", escape(e).replace('"', "&quot;")))
            .unwrap_or_default();
        out.push_str(&format!(
            "  <annotation type=\"{}\"{encoding}>{}</annotation>\n",
            escape(kind).replace('"', "&quot;"),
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
            "  <trace xml:id=\"t{i}\">{}</trace>\n",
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
        .replace('\r', "&#13;")
}
