//! InkCommons annotation profile v1. See docs/spec/inkml-profile.md.

use super::{attr, escape, parse_xml, read_root, Document, Error, Node, NS};
use inkcommons_recognizer::{Recognition, Span};
use serde::{Deserialize, Serialize};

pub const VERSION: u32 = 1;
const TYPE: &str = "inkcommons-profile";

/// Writing direction of the whole sample, the text of the optional
/// document-level `direction` annotation (ADR 0040). Truth and spans stay in
/// logical order whatever the direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Direction {
    /// `ltr`: horizontal lines, left to right, lines top to bottom.
    Ltr,
    /// `rtl`: horizontal lines, right to left, lines top to bottom.
    Rtl,
    /// `vertical-rl`: upright cells top to bottom, columns right to left.
    VerticalRl,
    /// `vertical-lr`: cells top to bottom, columns left to right.
    VerticalLr,
}

impl Direction {
    pub const ALL: [Self; 4] = [Self::Ltr, Self::Rtl, Self::VerticalRl, Self::VerticalLr];

    /// The exact annotation token.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ltr => "ltr",
            Self::Rtl => "rtl",
            Self::VerticalRl => "vertical-rl",
            Self::VerticalLr => "vertical-lr",
        }
    }

    /// One of the four exact tokens. No trimming, no case folding.
    pub fn from_token(token: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|d| d.as_str() == token)
    }
}

impl std::fmt::Display for Direction {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Annotations for the entire ink sample. Stroke ordinals always address
/// the original document. The writer derives the ID table from that document.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Profile {
    pub truth: Option<String>,
    pub source: Option<String>,
    pub hand: Option<String>,
    pub seed: Option<u64>,
    pub language: Option<String>,
    /// `None` means unspecified, never `ltr`.
    pub direction: Option<Direction>,
    pub truth_spans: Vec<Span>,
    pub recognition: Option<Recognition>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Payload {
    version: u32,
    trace_ids: Vec<Option<String>>,
    truth_spans: Vec<Span>,
    // Required even when null.
    #[serde(deserialize_with = "Option::deserialize")]
    recognition: Option<Recognition>,
}

fn invalid(message: impl ToString) -> Error {
    Error::InvalidProfile(message.to_string())
}

// Serde also accepts positional arrays for structs (even for Range) and
// externally tagged objects for enum variants. Check the JSON containers
// separately. Decode the original text directly below to catch duplicate keys.
fn check_shape(value: &serde_json::Value) -> Result<(), Error> {
    let fields = value
        .as_object()
        .ok_or_else(|| invalid("expected JSON object"))?;
    for (key, value) in fields {
        match key.as_str() {
            "traceIds" => {} // Vec<Option<String>> has no alternate representation.
            "truthSpans" | "candidates" | "spans" | "ink" => {
                for item in value.as_array().ok_or_else(|| invalid("expected array"))? {
                    check_shape(item)?;
                }
            }
            "recognition" if value.is_null() => {}
            "recognition" | "model" | "chars" => check_shape(value)?,
            _ if value.is_array() || value.is_object() => return Err(invalid("expected scalar")),
            _ => {}
        }
    }
    Ok(())
}

fn field<'a>(doc: &'a Document, kind: &str) -> Result<Option<&'a str>, Error> {
    let mut values = doc.annotations.iter().filter(|(k, _)| k == kind);
    let first = values.next();
    if values.next().is_some() {
        return Err(invalid(format!("duplicate {kind} annotation")));
    }
    Ok(first.map(|(_, value)| value.as_str()))
}

fn validate(profile: &Profile, doc: &Document) -> Result<(), Error> {
    for value in [&profile.truth, &profile.source, &profile.hand]
        .into_iter()
        .flatten()
    {
        if value
            .chars()
            .any(|c| !matches!(c, '\t' | '\n' | '\r' | ' '..='\u{fffd}' | '\u{10000}'..))
        {
            return Err(invalid("character outside XML 1.0"));
        }
    }
    if let Some(tag) = &profile.language {
        oxilangtag::LanguageTag::parse(tag.as_str()).map_err(invalid)?;
    }
    Span::validate_all(
        &profile.truth_spans,
        profile.truth.as_deref().unwrap_or_default(),
        Some(&doc.ink),
    )
    .map_err(invalid)?;
    if let Some(result) = &profile.recognition {
        result.validate_for(&doc.ink).map_err(invalid)?;
    }
    Ok(())
}

fn annotation<'a, 'input>(root: Node<'a, 'input>, kind: &str) -> Option<Node<'a, 'input>> {
    root.children()
        .find(|n| n.has_tag_name((NS, "annotation")) && attr(*n, "type") == Some(kind))
}

fn decode(root: Node<'_, '_>, doc: &Document) -> Result<Profile, Error> {
    if root.tag_name().namespace() != Some(NS) || doc.ink.strokes.is_empty() {
        return Err(invalid("expected a namespaced InkML sample with traces"));
    }
    let seed = field(doc, "seed")?
        .map(|s| {
            let n = s.parse::<u64>().map_err(invalid)?;
            if s != n.to_string() {
                return Err(invalid("expected canonical decimal seed"));
            }
            Ok(n)
        })
        .transpose()?;
    let direction = field(doc, "direction")?
        .map(|s| Direction::from_token(s).ok_or_else(|| invalid("unknown direction token")))
        .transpose()?;
    let mut profile = Profile {
        truth: field(doc, "truth")?.map(String::from),
        source: field(doc, "source")?.map(String::from),
        hand: field(doc, "hand")?.map(String::from),
        seed,
        language: field(doc, "language")?.map(String::from),
        direction,
        ..Profile::default()
    };
    if let Some(json) = field(doc, TYPE)? {
        if annotation(root, TYPE).and_then(|n| attr(n, "encoding")) != Some("application/json") {
            return Err(invalid("expected application/json profile encoding"));
        }
        check_shape(&serde_json::from_str(json).map_err(invalid)?)?;
        let payload: Payload = serde_json::from_str(json).map_err(invalid)?;
        if payload.version != VERSION {
            return Err(invalid("unsupported profile version"));
        }
        if !payload.trace_ids.is_empty() && payload.trace_ids != doc.trace_ids {
            return Err(invalid("trace IDs do not match document order"));
        }
        profile.truth_spans = payload.truth_spans;
        profile.recognition = payload.recognition;
    }
    validate(&profile, doc)?;
    Ok(profile)
}

/// Read and validate a versioned sample. Use [crate::read] for raw ink
/// independently of the presence or validity of a profile.
pub fn read(source: &str) -> Result<(Document, Profile), Error> {
    let xml = parse_xml(source)?;
    let root = xml.root_element();
    let doc = read_root(root)?;
    if doc.annotation(TYPE).is_none() {
        return Err(invalid("missing profile"));
    }
    let profile = decode(root, &doc)?;
    Ok((doc, profile))
}

/// Create or update a profile on the caller's exact input revision.
/// Existing plain metadata is retained unless explicitly changed.
/// Refuse to overwrite an invalid or unknown profile.
///
/// ```
/// use inkcommons_inkml::profile;
/// let ink = r#"<ink xmlns="http://www.w3.org/2003/InkML"><trace>0 0</trace></ink>"#;
/// let labelled = profile::update(ink, |p| p.truth = Some(".".into())).unwrap();
/// assert_eq!(profile::read(&labelled).unwrap().1.truth.as_deref(), Some("."));
/// ```
pub fn update(source: &str, edit: impl FnOnce(&mut Profile)) -> Result<String, Error> {
    let xml = parse_xml(source)?;
    let root = xml.root_element();
    let doc = read_root(root)?;
    let mut profile = decode(root, &doc)?;
    edit(&mut profile);
    validate(&profile, &doc)?;
    let payload = Payload {
        version: VERSION,
        trace_ids: if doc.trace_ids.iter().any(Option::is_some) {
            doc.trace_ids
        } else {
            vec![]
        },
        truth_spans: profile.truth_spans,
        recognition: profile.recognition,
    };
    let json = serde_json::to_string(&payload)
        .map_err(invalid)?
        .replace('\u{fffe}', "\\ufffe")
        .replace('\u{ffff}', "\\uffff");
    let fields = [
        ("truth", profile.truth),
        ("source", profile.source),
        ("hand", profile.hand),
        ("seed", profile.seed.map(|s| s.to_string())),
        ("language", profile.language),
        ("direction", profile.direction.map(|d| d.as_str().into())),
        (TYPE, Some(json)),
    ];

    // Only splice changed profile annotations. Preserve the surrounding XML,
    // including the root's namespace prefix, comments and unknown annotations.
    let prefix = root
        .lookup_prefix(NS)
        .map_or(String::new(), |p| format!("{p}:"));
    let mut added = String::new();
    let mut changes = Vec::new();
    for (kind, value) in fields {
        let existing = annotation(root, kind);
        if let Some(node) = existing {
            if value.as_deref() == Some(&super::content(node)?) {
                continue;
            }
        }
        let encoding = if kind == TYPE {
            r#" encoding="application/json""#
        } else {
            ""
        };
        let replacement = value
            .map(|v| {
                format!(
                    r#"<{prefix}annotation type="{kind}"{encoding}>{}</{prefix}annotation>"#,
                    escape(&v)
                )
            })
            .unwrap_or_default();
        if let Some(node) = existing {
            changes.push((node.range(), replacement));
        } else if !replacement.is_empty() {
            added.push_str(&replacement);
            added.push_str("\n  ");
        }
    }
    let mut output = source.to_owned();
    changes.sort_by_key(|(range, _)| range.start);
    for (range, replacement) in changes.into_iter().rev() {
        output.replace_range(range, &replacement);
    }
    // A validated sample has at least one trace or enclosing group.
    let position = root
        .children()
        .find(Node::is_element)
        .unwrap()
        .range()
        .start;
    output.insert_str(position, &added);
    Ok(output)
}
