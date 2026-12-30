//! InkCommons annotation profile v1 and v2. See docs/spec/inkml-profile.md.

use super::{attr, escape, parse_xml, read_root, Document, Error, Node, NS};
use inkcommons_recognizer::{Recognition, Span};
use serde::{Deserialize, Serialize};
use std::ops::Range;

/// Version of a new profile, which v1 readers read.
pub const VERSION: u32 = 1;
/// Profile v2 (ADR 0040): `truth`, `language`, `direction` and `source`
/// inside a `traceGroup` describe that group only.
pub const GROUP_VERSION: u32 = 2;
/// Annotation types that describe their group in profile v2.
pub const GROUP_TYPES: [&str; 4] = ["truth", "language", "direction", "source"];
const TYPE: &str = "inkcommons-profile";

/// Writing direction, the text of a `direction` annotation (ADR 0040): of
/// the whole sample at document level, of one group in profile v2. Truth and
/// spans stay in logical order whatever the direction.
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
#[derive(Clone, Debug, PartialEq)]
pub struct Profile {
    /// [`VERSION`] or [`GROUP_VERSION`]. A new profile is v1 unless the
    /// caller asks for v2.
    pub version: u32,
    pub truth: Option<String>,
    pub source: Option<String>,
    pub hand: Option<String>,
    pub seed: Option<u64>,
    pub language: Option<String>,
    /// `None` means unspecified, never `ltr`.
    pub direction: Option<Direction>,
    pub truth_spans: Vec<Span>,
    pub recognition: Option<Recognition>,
    /// Profile v2 only: groups with their own annotations, in document order,
    /// so an inner group follows the group that encloses it. Empty in v1,
    /// where nested annotations stay outside the profile. Read only:
    /// [`update`] refuses to change them.
    pub groups: Vec<Group>,
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            version: VERSION,
            truth: None,
            source: None,
            hand: None,
            seed: None,
            language: None,
            direction: None,
            truth_spans: Vec::new(),
            recognition: None,
            groups: Vec::new(),
        }
    }
}

/// A `traceGroup` of a v2 profile with at least one of [`GROUP_TYPES`]. Each
/// value describes the group's traces only and replaces the document value
/// for them, or the value of an enclosing group. `None` inherits it.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    /// The group's `xml:id`. It never identifies a stroke.
    pub id: Option<String>,
    /// Ordinals of the physical traces inside the group, nested groups
    /// included. Never empty. Groups do not change ordinals.
    pub strokes: Range<u32>,
    pub truth: Option<String>,
    pub language: Option<String>,
    pub direction: Option<Direction>,
    pub source: Option<String>,
}

impl Profile {
    /// The value of the innermost group with one that holds `stroke`, else
    /// the document value.
    fn effective<'a, T>(
        &'a self,
        stroke: u32,
        document: Option<T>,
        value: impl Fn(&'a Group) -> Option<T>,
    ) -> Option<T> {
        // Groups holding a stroke enclose each other, and document order puts
        // the inner one last.
        self.groups
            .iter()
            .rev()
            .filter(|g| g.strokes.contains(&stroke))
            .find_map(value)
            .or(document)
    }

    /// Reference text of the innermost group with a `truth` that holds this
    /// stroke, else the document `truth`. Truth spans index the document
    /// `truth` only.
    pub fn truth_of(&self, stroke: u32) -> Option<&str> {
        self.effective(stroke, self.truth.as_deref(), |g| g.truth.as_deref())
    }

    /// Sample language of this stroke, from its group or the document.
    pub fn language_of(&self, stroke: u32) -> Option<&str> {
        self.effective(stroke, self.language.as_deref(), |g| g.language.as_deref())
    }

    /// Writing direction of this stroke, from its group or the document.
    pub fn direction_of(&self, stroke: u32) -> Option<Direction> {
        self.effective(stroke, self.direction, |g| g.direction)
    }

    /// Provenance of this stroke, from its group or the document.
    pub fn source_of(&self, stroke: u32) -> Option<&str> {
        self.effective(stroke, self.source.as_deref(), |g| g.source.as_deref())
    }

    /// The direction of every one of `strokes` strokes when they all have the
    /// same one. `None` when one is unspecified or they differ.
    pub fn sample_direction(&self, strokes: usize) -> Option<Direction> {
        if strokes == 0 {
            return None;
        }
        let first = self.direction_of(0)?;
        (1..u32::try_from(strokes).ok()?)
            .all(|s| self.direction_of(s) == Some(first))
            .then_some(first)
    }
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

fn check_text(value: &str) -> Result<(), Error> {
    if value
        .chars()
        .any(|c| !matches!(c, '\t' | '\n' | '\r' | ' '..='\u{fffd}' | '\u{10000}'..))
    {
        return Err(invalid("character outside XML 1.0"));
    }
    Ok(())
}

fn check_language(tag: &str) -> Result<(), Error> {
    oxilangtag::LanguageTag::parse(tag).map_err(invalid)?;
    Ok(())
}

fn direction(token: &str) -> Result<Direction, Error> {
    Direction::from_token(token).ok_or_else(|| invalid("unknown direction token"))
}

fn validate(profile: &Profile, doc: &Document) -> Result<(), Error> {
    if !matches!(profile.version, VERSION | GROUP_VERSION) {
        return Err(invalid("unsupported profile version"));
    }
    for value in [&profile.truth, &profile.source, &profile.hand]
        .into_iter()
        .flatten()
    {
        check_text(value)?;
    }
    if let Some(tag) = &profile.language {
        check_language(tag)?;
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

/// The v2 annotations of one group, without its strokes. `None` when it has
/// none of [`GROUP_TYPES`]. Each type occurs at most once per group.
fn group_annotations(group: Node<'_, '_>) -> Result<Option<Group>, Error> {
    let mut values: [Option<String>; 4] = Default::default();
    for node in group
        .children()
        .filter(|n| n.has_tag_name((NS, "annotation")))
    {
        let kind = attr(node, "type").unwrap_or_default();
        let Some(i) = GROUP_TYPES.iter().position(|t| *t == kind) else {
            continue;
        };
        if values[i].replace(super::content(node)?).is_some() {
            return Err(invalid(format!("duplicate {kind} annotation in a group")));
        }
    }
    if values.iter().all(Option::is_none) {
        return Ok(None);
    }
    let [truth, language, direction_token, source] = values;
    for text in [&truth, &source].into_iter().flatten() {
        check_text(text)?;
    }
    if let Some(tag) = &language {
        check_language(tag)?;
    }
    Ok(Some(Group {
        id: super::xml_id(group).map(String::from),
        strokes: 0..0,
        truth,
        language,
        direction: direction_token.as_deref().map(direction).transpose()?,
        source,
    }))
}

/// Annotated groups of a v2 profile, counting physical traces in document
/// order exactly as [`read_root`] does.
fn groups(root: Node<'_, '_>) -> Result<Vec<Group>, Error> {
    enum Step<'a, 'input> {
        Enter(Node<'a, 'input>),
        /// Close the group at this index, which started at this ordinal.
        Exit(usize, u32),
    }
    let ink = |n: &Node<'_, '_>| {
        n.tag_name().namespace() == Some(NS)
            && matches!(n.tag_name().name(), "trace" | "traceGroup")
    };
    let mut found: Vec<Group> = Vec::new();
    let mut next = 0u32;
    let mut pending: Vec<_> = root.children().rev().filter(ink).map(Step::Enter).collect();
    while let Some(step) = pending.pop() {
        match step {
            Step::Exit(index, start) => {
                if start == next {
                    return Err(invalid("annotated group without traces"));
                }
                found[index].strokes = start..next;
            }
            Step::Enter(node) if node.has_tag_name((NS, "trace")) => next += 1,
            Step::Enter(group) => {
                if let Some(annotated) = group_annotations(group)? {
                    pending.push(Step::Exit(found.len(), next));
                    found.push(annotated);
                }
                pending.extend(group.children().rev().filter(ink).map(Step::Enter));
            }
        }
    }
    Ok(found)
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
    let direction = field(doc, "direction")?.map(direction).transpose()?;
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
        if !matches!(payload.version, VERSION | GROUP_VERSION) {
            return Err(invalid("unsupported profile version"));
        }
        if !payload.trace_ids.is_empty() && payload.trace_ids != doc.trace_ids {
            return Err(invalid("trace IDs do not match document order"));
        }
        profile.version = payload.version;
        profile.truth_spans = payload.truth_spans;
        profile.recognition = payload.recognition;
        if payload.version == GROUP_VERSION {
            profile.groups = groups(root)?;
        }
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
/// The version is kept, and a new profile is v1. Setting
/// [`Profile::version`] to [`GROUP_VERSION`] upgrades explicitly: the
/// nested annotations of [`GROUP_TYPES`] then join the profile and must be
/// valid. Group annotations are never written here: changing
/// [`Profile::groups`], or going back to v1 while groups exist, is refused.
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
    let before = profile.groups.clone();
    edit(&mut profile);
    validate(&profile, &doc)?;
    if profile.groups != before {
        return Err(invalid("group annotations are read only"));
    }
    if profile.version == VERSION && !before.is_empty() {
        return Err(invalid("a v1 profile cannot keep group annotations"));
    }
    if profile.version == GROUP_VERSION && before.is_empty() {
        // An upgrade adopts the nested annotations: check them.
        groups(root)?;
    }
    let payload = Payload {
        version: profile.version,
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
