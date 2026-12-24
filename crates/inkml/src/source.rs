// SPDX-FileCopyrightText: 2026 InkCommons contributors
// SPDX-License-Identifier: MIT

//! Source-preserving index of XML elements and attributes for the supported
//! InkML projection. The original XML, not the index, is authoritative.
use super::{parse_xml, read_root, Document, Error};
use roxmltree::{Node, NodeId};
use std::{collections::HashMap, ops::Range};

/// One attribute's expanded name and exact byte range in the original UTF-8.
/// The range includes its original qualified name, quotes and escaped value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceAttribute {
    pub namespace: Option<String>,
    pub local_name: String,
    pub source_range: Range<usize>,
}

/// One XML element and its attributes, indexed in source document order.
/// Its parent is an index in `SourceDocument::elements`, or `None` for root.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceElement {
    pub namespace: Option<String>,
    pub local_name: String,
    pub source_range: Range<usize>,
    pub parent: Option<usize>,
    pub attributes: Vec<SourceAttribute>,
}

/// A projection together with access to the unchanged, borrowed XML source.
///
/// `trace_element_indices` maps each projected stroke ordinal to its physical
/// `<trace>` element in `elements`. XML inside annotations and trace views is
/// indexed as source but does not create projected physical strokes. Avoid
/// logging the source or its fragments: they can contain sensitive handwriting.
pub struct SourceDocument<'a> {
    pub document: Document,
    pub elements: Vec<SourceElement>,
    pub trace_element_indices: Vec<usize>,
    source: &'a str,
}

impl<'a> SourceDocument<'a> {
    /// Original XML, byte for byte, including declarations and comments.
    pub fn source(&self) -> &'a str {
        self.source
    }

    /// Retrieve an original UTF-8 fragment by a reported byte range.
    /// Invalid or non-character-boundary ranges return `None`.
    pub fn fragment(&self, range: &Range<usize>) -> Option<&'a str> {
        self.source.get(range.clone())
    }
}

/// Parse the same supported subset as `read`, retaining a source index.
///
/// Element and attribute ranges preserve declared contexts, channel units,
/// clock references, offsets and unknown metadata without re-encoding XML.
/// They do **not** resolve clock semantics, validate unit meaning, apply
/// transformations or recover precision lost by the existing `f32` projection.
/// Callers must bound input size and retain the original XML where needed.
pub fn read_with_source(source: &str) -> Result<SourceDocument<'_>, Error> {
    let xml = parse_xml(source)?;
    let root = xml.root_element();
    let document = read_root(root)?;
    let mut elements = Vec::new();
    let mut indices: HashMap<NodeId, usize> = HashMap::new();
    for node in root.descendants().filter(Node::is_element) {
        let parent = node.parent().and_then(|p| indices.get(&p.id()).copied());
        let attributes = node
            .attributes()
            .map(|attribute| SourceAttribute {
                namespace: attribute.namespace().map(str::to_owned),
                local_name: attribute.name().to_owned(),
                source_range: attribute.range(),
            })
            .collect();
        indices.insert(node.id(), elements.len());
        elements.push(SourceElement {
            namespace: node.tag_name().namespace().map(str::to_owned),
            local_name: node.tag_name().name().to_owned(),
            source_range: node.range(),
            parent,
            attributes,
        });
    }

    // Mirror read_root's physical trace traversal. Do not treat traces inside
    // annotation XML or trace views as recorded strokes.
    let ns = root.tag_name().namespace();
    let in_namespace = |node: &Node<'_, '_>| node.is_element() && node.tag_name().namespace() == ns;
    let mut trace_element_indices = Vec::with_capacity(document.ink.strokes.len());
    for node in root.children().filter(in_namespace) {
        if !matches!(node.tag_name().name(), "trace" | "traceGroup") {
            continue;
        }
        let mut pending = vec![node];
        while let Some(item) = pending.pop() {
            if item.has_tag_name("traceGroup") {
                pending.extend(
                    item.children()
                        .rev()
                        .filter(in_namespace)
                        .filter(|n| matches!(n.tag_name().name(), "trace" | "traceGroup")),
                );
            } else {
                let index = indices
                    .get(&item.id())
                    .copied()
                    .ok_or_else(|| Error::Xml("physical trace missing from source index".into()))?;
                trace_element_indices.push(index);
            }
        }
    }
    if trace_element_indices.len() != document.ink.strokes.len() {
        return Err(Error::Xml(
            "physical trace count differs from source index".into(),
        ));
    }
    Ok(SourceDocument {
        document,
        elements,
        trace_element_indices,
        source,
    })
}
