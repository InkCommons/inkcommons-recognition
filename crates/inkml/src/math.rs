//! The `inkcommons-math` annotation: maths regions with their reference label
//! graphs and results. See docs/spec/math-result.md.

use super::{attr, content, parse_xml, read_root, write_document, Document, Error, NS};
use inkcommons_recognizer::math::MathAnnotation;
use inkcommons_recognizer::Ink;

/// Annotation type of maths regions.
pub const TYPE: &str = "inkcommons-math";

fn invalid(message: impl ToString) -> Error {
    Error::InvalidProfile(message.to_string())
}

// Serde accepts positional arrays for structs. Check the JSON containers
// first, as the profile reader does.
fn check_shape(value: &serde_json::Value) -> Result<(), Error> {
    let fields = value
        .as_object()
        .ok_or_else(|| invalid("expected JSON object"))?;
    for (key, value) in fields {
        match key.as_str() {
            "strokes" => {
                let items = value.as_array().ok_or_else(|| invalid("expected array"))?;
                if items.iter().any(|v| v.is_array() || v.is_object()) {
                    return Err(invalid("expected stroke ordinals"));
                }
            }
            "regions" | "candidates" | "symbols" | "relations" | "ink" | "unassigned"
            | "alternatives" => {
                for item in value.as_array().ok_or_else(|| invalid("expected array"))? {
                    check_shape(item)?;
                }
            }
            "truth" | "result" if value.is_null() => {}
            "truth" | "result" | "model" => check_shape(value)?,
            _ if value.is_array() || value.is_object() => return Err(invalid("expected scalar")),
            _ => {}
        }
    }
    Ok(())
}

/// Read a document and its maths annotation, if any. The annotation is
/// validated against the document's traces, counted in document order.
pub fn read(source: &str) -> Result<(Document, Option<MathAnnotation>), Error> {
    let xml = parse_xml(source)?;
    let root = xml.root_element();
    let doc = read_root(root)?;
    let mut nodes = root
        .children()
        .filter(|n| n.has_tag_name((NS, "annotation")) && attr(*n, "type") == Some(TYPE));
    let Some(node) = nodes.next() else {
        return Ok((doc, None));
    };
    if nodes.next().is_some() {
        return Err(invalid("duplicate inkcommons-math annotation"));
    }
    if attr(node, "encoding") != Some("application/json") {
        return Err(invalid("expected application/json maths encoding"));
    }
    let json = content(node)?;
    check_shape(&serde_json::from_str(&json).map_err(invalid)?)?;
    let annotation: MathAnnotation = serde_json::from_str(&json).map_err(invalid)?;
    annotation.validate_for(&doc.ink).map_err(invalid)?;
    Ok((doc, Some(annotation)))
}

/// Write ink with a maths annotation, after plain annotations such as
/// `source`, in the format of [`crate::write`].
pub fn write(
    ink: &Ink,
    annotation: &MathAnnotation,
    annotations: &[(&str, &str)],
) -> Result<String, Error> {
    annotation.validate_for(ink).map_err(invalid)?;
    let json = serde_json::to_string(annotation).map_err(invalid)?;
    let mut all: Vec<(&str, Option<&str>, &str)> =
        annotations.iter().map(|&(k, v)| (k, None, v)).collect();
    if all.iter().any(|(k, _, _)| *k == TYPE) {
        return Err(invalid("duplicate inkcommons-math annotation"));
    }
    all.push((TYPE, Some("application/json"), &json));
    Ok(write_document(ink, &all))
}
