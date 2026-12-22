//! Maths result v1 and the `inkcommons-math` InkML annotation, as specified
//! in `docs/spec/math-result.md`.
//!
//! A maths result describes one recognition of one maths region. Symbols and
//! relations form a label graph over the vocabulary of `inkcommons-math`.
//! The LaTeX and MathML of each candidate are projections of that graph and
//! must equal the reference writers' output. With serde, both reading and
//! writing validate everything that does not need the input ink.

use crate::result::validate_ink;
use crate::{Ink, InkRange, Model};
use inkcommons_math::{Edge, GraphSymbol, LabelGraph, Symbol, Version};

pub use inkcommons_math::Relation;

/// Version of the maths result contract.
pub const MATH_RESULT_VERSION: u32 = 1;
/// Vocabulary v1, the vocabulary of every model and corpus before M8.12.
/// Readers also accept the vocabularies in [`MATH_VOCABULARIES`].
pub const MATH_VOCABULARY: &str = "inkcommons-math/1";
/// Every vocabulary a result may declare, oldest first: v2 (ADR 0039) is a
/// superset of v1, and a model declares the version of its output layer.
pub const MATH_VOCABULARIES: [&str; 2] = ["inkcommons-math/1", "inkcommons-math/2"];

/// The vocabulary version a result declares, if known.
pub fn math_vocabulary(name: &str) -> Option<Version> {
    Version::from_name(name)
}
/// Version of the `inkcommons-math` annotation.
pub const MATH_ANNOTATION_VERSION: u32 = 1;

/// Another label for the ink of a symbol.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
pub struct MathAlternative {
    pub label: String,
    pub score: f64,
}

/// One recognised symbol and the ink it explains.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
pub struct MathSymbol {
    /// Canonical token of the vocabulary.
    pub label: String,
    pub score: f64,
    pub ink: Vec<InkRange>,
    /// Best first, none above `score`.
    pub alternatives: Vec<MathAlternative>,
}

/// A relation from a parent symbol to a child symbol, by index.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MathRelation {
    pub parent: u32,
    pub child: u32,
    pub relation: Relation,
}

/// One reading of the region.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
pub struct MathCandidate {
    pub score: f64,
    /// In canonical reading order. The first symbol is the root.
    pub symbols: Vec<MathSymbol>,
    /// Exactly `symbols.len() - 1` relations forming the layout tree.
    pub relations: Vec<MathRelation>,
    pub latex: String,
    pub mathml: String,
    /// Ink that no symbol explains.
    pub unassigned: Vec<InkRange>,
}

/// A complete snapshot for one maths region.
#[derive(Clone, Debug, PartialEq)]
pub struct MathRecognition {
    /// Must equal [`MATH_RESULT_VERSION`].
    pub version: u32,
    /// One of [`MATH_VOCABULARIES`]: every label is in that version.
    pub vocabulary: String,
    pub partial: bool,
    pub model: Model,
    /// Best first. Empty means no reading.
    pub candidates: Vec<MathCandidate>,
}

/// A reference symbol: a label and the whole strokes it owns.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
pub struct MathTruthSymbol {
    pub label: String,
    pub ink: Vec<InkRange>,
}

/// A reference label graph with region-local stroke indices.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
pub struct MathTruth {
    pub symbols: Vec<MathTruthSymbol>,
    pub relations: Vec<MathRelation>,
    pub latex: String,
}

/// One maths region of an InkML document.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
pub struct MathRegion {
    /// Physical trace ordinals of the document, in recogniser input order.
    pub strokes: Vec<u32>,
    /// Present in JSON as an object or `null`.
    #[cfg_attr(feature = "serde", serde(deserialize_with = "wire::required"))]
    pub truth: Option<MathTruth>,
    /// A final snapshot with region-local stroke indices, or `null`.
    #[cfg_attr(feature = "serde", serde(deserialize_with = "wire::required"))]
    pub result: Option<MathRecognition>,
}

/// JSON content of the `inkcommons-math` annotation.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MathAnnotation {
    pub regions: Vec<MathRegion>,
}

type Check = Result<(), &'static str>;

fn score(value: f64) -> Check {
    if (0.0..=1.0).contains(&value) {
        Ok(())
    } else {
        Err("scores must be in [0, 1]")
    }
}

fn symbol(label: &str, version: Version) -> Result<Symbol, &'static str> {
    Symbol::from_latex(label)
        .filter(|&s| version.contains(s))
        .ok_or("label not in the vocabulary")
}

/// Check that relations form a canonical label graph over the labels, and
/// return it.
fn graph(
    labels: &[&str],
    relations: &[MathRelation],
    version: Version,
) -> Result<LabelGraph, &'static str> {
    if labels.is_empty() {
        return Err("expected at least one symbol");
    }
    if relations.len() != labels.len() - 1 {
        return Err("expected one relation fewer than symbols");
    }
    let graph = LabelGraph {
        symbols: labels
            .iter()
            .map(|label| {
                Ok(GraphSymbol {
                    symbol: symbol(label, version)?,
                    strokes: Vec::new(),
                    source: None,
                })
            })
            .collect::<Result<_, &'static str>>()?,
        edges: relations
            .iter()
            .map(|r| Edge {
                parent: r.parent as usize,
                child: r.child as usize,
                relation: r.relation,
            })
            .collect(),
    };
    match graph.is_canonical() {
        Ok(true) => Ok(graph),
        Ok(false) => Err("symbols or relations are not in canonical order"),
        Err(_) => Err("symbols and relations do not form a valid layout"),
    }
}

/// No point belongs to two owners. Ranges must already be non-empty.
fn disjoint(ranges: &[(usize, InkRange)]) -> Check {
    let mut sorted: Vec<_> = ranges.to_vec();
    sorted.sort_by_key(|(_, r)| (r.stroke, r.start));
    for (i, (owner, range)) in sorted.iter().enumerate() {
        for (other, next) in &sorted[i + 1..] {
            if next.stroke != range.stroke || next.start >= range.end {
                break;
            }
            if other != owner {
                return Err("a point belongs to two symbols, or to a symbol and unassigned");
            }
        }
    }
    Ok(())
}

impl MathCandidate {
    fn check(&self, version: Version) -> Check {
        score(self.score)?;
        let mut owned = Vec::new();
        for (index, symbol) in self.symbols.iter().enumerate() {
            score(symbol.score)?;
            let label = self::symbol(&symbol.label, version)?;
            validate_ink(&symbol.ink, None)?;
            owned.extend(symbol.ink.iter().map(|&r| (index, r)));
            let mut previous = symbol.score;
            for (i, alternative) in symbol.alternatives.iter().enumerate() {
                score(alternative.score)?;
                if alternative.score > previous {
                    return Err("alternatives must not increase or exceed their symbol's score");
                }
                previous = alternative.score;
                if self::symbol(&alternative.label, version)? == label
                    || symbol.alternatives[..i]
                        .iter()
                        .any(|a| a.label == alternative.label)
                {
                    return Err("repeated alternative label");
                }
            }
        }
        if self.unassigned.iter().any(|r| r.start >= r.end) {
            return Err("empty unassigned range");
        }
        owned.extend(self.unassigned.iter().map(|&r| (usize::MAX, r)));
        disjoint(&owned)?;
        let labels: Vec<&str> = self.symbols.iter().map(|s| s.label.as_str()).collect();
        let graph = graph(&labels, &self.relations, version)?;
        if graph.canonical_latex().ok().as_deref() != Some(self.latex.as_str()) {
            return Err("latex differs from the canonical LaTeX of the graph");
        }
        if graph.mathml().ok().as_deref() != Some(self.mathml.as_str()) {
            return Err("mathml differs from the MathML of the graph");
        }
        Ok(())
    }

    /// Every range lies within the input, and if `complete`, every point is
    /// covered.
    fn check_ink(&self, lengths: &[usize], complete: bool) -> Check {
        let mut ranges: Vec<InkRange> = self
            .symbols
            .iter()
            .flat_map(|s| &s.ink)
            .chain(&self.unassigned)
            .copied()
            .collect();
        for range in &ranges {
            let length = *lengths.get(range.stroke as usize).ok_or("unknown stroke")?;
            if range.end as usize > length {
                return Err("point range exceeds stroke length");
            }
        }
        if complete {
            // Union of the ranges of each stroke.
            ranges.sort_by_key(|r| (r.stroke, r.start));
            let mut covered = vec![0usize; lengths.len()];
            let mut reach = vec![0u32; lengths.len()];
            for range in ranges {
                let stroke = range.stroke as usize;
                let start = range.start.max(reach[stroke]);
                if range.end > start {
                    covered[stroke] += (range.end - start) as usize;
                    reach[stroke] = range.end;
                }
            }
            if covered != lengths {
                return Err("a final result must account for every input point");
            }
        }
        Ok(())
    }
}

impl MathRecognition {
    pub fn best(&self) -> Option<&MathCandidate> {
        self.candidates.first()
    }

    /// Check the snapshot before encoding or after decoding, without the
    /// input ink: checks 1 to 4 of the specification and disjoint ranges.
    pub fn validate(&self) -> Check {
        if self.version != MATH_RESULT_VERSION {
            return Err("unsupported maths result version");
        }
        let version = math_vocabulary(&self.vocabulary).ok_or("unknown maths vocabulary")?;
        if self.model.id.trim().is_empty() || self.model.version.trim().is_empty() {
            return Err("missing model id or version");
        }
        let mut previous = 1.0;
        for candidate in &self.candidates {
            if candidate.score > previous {
                return Err("candidate scores must not increase");
            }
            previous = candidate.score;
            candidate.check(version)?;
        }
        Ok(())
    }

    /// Also check stroke and point indices against the input, and that a
    /// final snapshot accounts for every point.
    pub fn validate_for(&self, ink: &Ink) -> Check {
        self.validate()?;
        let lengths: Vec<usize> = ink.strokes.iter().map(|s| s.points.len()).collect();
        self.check_lengths(&lengths)
    }

    fn check_lengths(&self, lengths: &[usize]) -> Check {
        for candidate in &self.candidates {
            candidate.check_ink(lengths, !self.partial)?;
        }
        Ok(())
    }
}

impl MathTruth {
    /// Check the graph and its LaTeX for a region of `strokes` strokes, and
    /// that every stroke belongs whole to exactly one symbol. `lengths` gives
    /// point counts when the ink is known.
    fn check(&self, strokes: usize, lengths: Option<&[usize]>) -> Check {
        let mut owner = vec![false; strokes];
        for symbol in &self.symbols {
            if symbol.ink.is_empty() {
                return Err("expected one or more ink ranges");
            }
            for range in &symbol.ink {
                let seen = owner
                    .get_mut(range.stroke as usize)
                    .ok_or("unknown stroke")?;
                if std::mem::replace(seen, true) {
                    return Err("a reference stroke belongs to two symbols");
                }
                let whole = match lengths {
                    Some(lengths) => range.end as usize == lengths[range.stroke as usize],
                    None => range.end > 0,
                };
                if range.start != 0 || !whole {
                    return Err("reference symbols own whole strokes");
                }
            }
        }
        if owner.iter().any(|seen| !seen) {
            return Err("every region stroke belongs to a reference symbol");
        }
        let labels: Vec<&str> = self.symbols.iter().map(|s| s.label.as_str()).collect();
        // References are written in the current vocabulary, a superset of
        // every earlier one.
        let graph = graph(&labels, &self.relations, Version::CURRENT)?;
        if graph.canonical_latex().ok().as_deref() != Some(self.latex.as_str()) {
            return Err("latex differs from the canonical LaTeX of the graph");
        }
        Ok(())
    }
}

impl MathAnnotation {
    /// Check regions, truths and results without the document's ink.
    pub fn validate(&self) -> Check {
        self.check(None)
    }

    /// Also check stroke ordinals and point ranges against the document's
    /// physical traces, in document order.
    pub fn validate_for(&self, ink: &Ink) -> Check {
        self.check(Some(ink))
    }

    fn check(&self, ink: Option<&Ink>) -> Check {
        let mut used = std::collections::BTreeSet::new();
        for region in &self.regions {
            if region.strokes.is_empty() {
                return Err("a maths region needs at least one stroke");
            }
            for &stroke in &region.strokes {
                if !used.insert(stroke) {
                    return Err("regions repeat or share a stroke");
                }
            }
            let lengths = match ink {
                Some(ink) => Some(
                    region
                        .strokes
                        .iter()
                        .map(|&s| ink.strokes.get(s as usize).map(|s| s.points.len()))
                        .collect::<Option<Vec<usize>>>()
                        .ok_or("unknown stroke")?,
                ),
                None => None,
            };
            if let Some(truth) = &region.truth {
                truth.check(region.strokes.len(), lengths.as_deref())?;
            }
            if let Some(result) = &region.result {
                if result.partial {
                    return Err("an annotation stores final results only");
                }
                result.validate()?;
                let strokes = region.strokes.len() as u32;
                if result
                    .candidates
                    .iter()
                    .flat_map(|c| c.symbols.iter().flat_map(|s| &s.ink).chain(&c.unassigned))
                    .any(|r| r.stroke >= strokes)
                {
                    return Err("unknown stroke");
                }
                if let Some(lengths) = &lengths {
                    result.check_lengths(lengths)?;
                }
            }
        }
        Ok(())
    }
}

#[cfg(feature = "serde")]
mod wire {
    use super::*;
    use serde::de::Error as _;
    use serde::ser::Error as _;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    #[derive(Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    struct RelationWire {
        parent: u32,
        child: u32,
        relation: String,
    }

    impl Serialize for MathRelation {
        fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            RelationWire {
                parent: self.parent,
                child: self.child,
                relation: self.relation.name().to_string(),
            }
            .serialize(serializer)
        }
    }

    impl<'de> Deserialize<'de> for MathRelation {
        fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
            let wire = RelationWire::deserialize(deserializer)?;
            Ok(MathRelation {
                parent: wire.parent,
                child: wire.child,
                relation: Relation::from_name(&wire.relation)
                    .ok_or_else(|| D::Error::custom("unknown relation"))?,
            })
        }
    }

    /// The key must be present, even when its value is `null`.
    pub(super) fn required<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
    where
        D: Deserializer<'de>,
        T: Deserialize<'de>,
    {
        Option::<T>::deserialize(deserializer)
    }

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Snapshot {
        kind: String,
        version: u32,
        vocabulary: String,
        partial: bool,
        model: Model,
        candidates: Vec<MathCandidate>,
    }

    #[derive(Serialize)]
    struct SnapshotRef<'a> {
        kind: &'a str,
        version: u32,
        vocabulary: &'a str,
        partial: bool,
        model: &'a Model,
        candidates: &'a [MathCandidate],
    }

    impl Serialize for MathRecognition {
        fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            self.validate().map_err(S::Error::custom)?;
            SnapshotRef {
                kind: "math",
                version: self.version,
                vocabulary: &self.vocabulary,
                partial: self.partial,
                model: &self.model,
                candidates: &self.candidates,
            }
            .serialize(serializer)
        }
    }

    impl<'de> Deserialize<'de> for MathRecognition {
        fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
            let wire = Snapshot::deserialize(deserializer)?;
            if wire.kind != "math" {
                return Err(D::Error::custom("expected kind math"));
            }
            let result = MathRecognition {
                version: wire.version,
                vocabulary: wire.vocabulary,
                partial: wire.partial,
                model: wire.model,
                candidates: wire.candidates,
            };
            result.validate().map_err(D::Error::custom)?;
            Ok(result)
        }
    }

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct AnnotationWire {
        version: u32,
        regions: Vec<MathRegion>,
    }

    #[derive(Serialize)]
    struct AnnotationRef<'a> {
        version: u32,
        regions: &'a [MathRegion],
    }

    impl Serialize for MathAnnotation {
        fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            self.validate().map_err(S::Error::custom)?;
            AnnotationRef {
                version: MATH_ANNOTATION_VERSION,
                regions: &self.regions,
            }
            .serialize(serializer)
        }
    }

    impl<'de> Deserialize<'de> for MathAnnotation {
        fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
            let wire = AnnotationWire::deserialize(deserializer)?;
            if wire.version != MATH_ANNOTATION_VERSION {
                return Err(D::Error::custom("unsupported maths annotation version"));
            }
            let annotation = MathAnnotation {
                regions: wire.regions,
            };
            annotation.validate().map_err(D::Error::custom)?;
            Ok(annotation)
        }
    }
}
