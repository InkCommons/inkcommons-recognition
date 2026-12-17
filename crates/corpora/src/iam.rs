//! IAM-OnDB lineStrokes, joined by form and line ID. See docs/datasets/loaders.md.
use crate::{input::pairs, Corpus, Inputs, Point, Result, Sample};
use roxmltree::{Document, Node, ParsingOptions};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

pub fn splits(inputs: &mut Inputs) -> Result<BTreeMap<String, String>> {
    let mut forms = BTreeMap::new();
    for (file, split) in [
        ("trainset.txt", "train"),
        ("testset_v.txt", "valid"),
        ("testset_t.txt", "valid"),
        ("testset_f.txt", "test"),
    ] {
        if !inputs.has(file) {
            continue;
        }
        for id in inputs
            .read(file)?
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.starts_with('#'))
        {
            if forms.insert(id.into(), split.into()).is_some() {
                return Err("duplicate form in IAM split files".into());
            }
        }
    }
    Ok(forms)
}

type Table = BTreeMap<String, String>;

fn parse(text: &str) -> Result<Document<'_>> {
    // Accept a reference to the published DTD without resolving external files.
    let options = ParsingOptions {
        allow_dtd: true,
        entity_resolver: None,
        ..Default::default()
    };
    Ok(Document::parse_with_options(text, options)?)
}

fn insert(table: &mut Table, key: &str, value: &str) -> Result<()> {
    if table
        .insert(key.into(), value.into())
        .is_some_and(|s| s != value)
    {
        return Err("conflicting IAM metadata for the same id".into());
    }
    Ok(())
}

fn ascii(text: &str) -> Result<Vec<&str>> {
    let mut lines = text.lines();
    lines
        .find(|s| s.trim() == "CSR:")
        .ok_or("missing CSR: transcription")?;
    let mut labels: Vec<_> = lines.skip_while(|s| s.trim().is_empty()).collect();
    while labels.last().is_some_and(|s| s.trim().is_empty()) {
        labels.pop();
    }
    if labels.is_empty()
        || labels
            .iter()
            .any(|s| s.trim().is_empty() || s.trim() == "CSR:")
    {
        return Err("ambiguous CSR line numbering".into());
    }
    Ok(labels)
}

fn attr<'a>(node: Node<'a, '_>, name: &str) -> Result<&'a str> {
    Ok(node
        .attribute(name)
        .ok_or_else(|| format!("missing IAM {name}"))?)
}

fn metadata(doc: &Document, writers: &mut Table, labels: &mut Table) -> Result<()> {
    for form in doc.descendants().filter(|n| n.has_tag_name("Form")) {
        if let Some(writer) = form.attribute("writerID") {
            insert(writers, attr(form, "id")?, writer)?;
        }
    }
    for line in doc.descendants().filter(|n| n.has_tag_name("TextLine")) {
        insert(labels, attr(line, "id")?, attr(line, "text")?)?;
    }
    Ok(())
}

fn strokes(doc: &Document) -> Result<Vec<Vec<Point>>> {
    let mut sets = doc.descendants().filter(|n| n.has_tag_name("StrokeSet"));
    let set = sets.next().ok_or("missing StrokeSet")?;
    if sets.next().is_some() {
        return Err("multiple StrokeSets for one line".into());
    }
    let mut ink = Vec::new();
    let mut origin = None;
    for stroke in set.children().filter(Node::is_element) {
        if !stroke.has_tag_name("Stroke") {
            return Err("expected Stroke".into());
        }
        let mut points = Vec::new();
        for p in stroke.children().filter(Node::is_element) {
            if !p.has_tag_name("Point") {
                return Err("expected Point".into());
            }
            let seconds: f64 = attr(p, "time")?.parse()?;
            // Subtract before scaling to retain small gaps on a large session clock.
            let ms = (seconds - *origin.get_or_insert(seconds)) * 1000.;
            points.push(Point {
                x: attr(p, "x")?.parse()?,
                y: attr(p, "y")?.parse()?,
                ms,
                pressure: p.attribute("pressure").map(str::parse).transpose()?,
            });
        }
        if points.is_empty() {
            return Err("empty IAM Stroke".into());
        }
        ink.push(points);
    }
    Ok(ink)
}

pub fn convert(inputs: &mut Inputs, corpus: &mut Corpus) -> Result<()> {
    let mut writers = if inputs.has("forms.txt") {
        pairs(&inputs.read("forms.txt")?)?
    } else {
        Table::new()
    };
    let mut labels = Table::new();
    for path in inputs
        .paths("txt")
        .iter()
        .filter(|p| p.starts_with("ascii"))
    {
        let form = path
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or("invalid form name")?;
        let text = inputs.read(path)?;
        for (i, label) in ascii(&text)?.into_iter().enumerate() {
            insert(&mut labels, &format!("{form}-{:02}", i + 1), label)?;
        }
    }
    let xml = inputs.paths("xml");
    for path in xml.iter().filter(|p| p.starts_with("original")) {
        let text = inputs.read(path)?;
        metadata(&parse(&text)?, &mut writers, &mut labels)?;
    }
    let mut seen = BTreeSet::new();
    for path in xml.iter().filter(|p| p.starts_with("lineStrokes")) {
        let id = path
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or("invalid line name")?;
        if !seen.insert(id) {
            return Err("duplicate IAM line".into());
        }
        let (form, _) = id.rsplit_once('-').ok_or("expected FORM-NN.xml")?;
        let text = inputs.read(path)?;
        let doc = parse(&text)?;
        metadata(&doc, &mut writers, &mut labels)?;
        let ink = strokes(&doc)?;
        corpus.emit(Sample {
            writer: writers.get(form).ok_or("missing IAM writer for form")?,
            form: Some(form),
            unit: "line",
            language: None,
            truth: labels.get(id).ok_or("missing IAM transcription for line")?,
            strokes: ink.iter().map(Vec::as_slice).collect(),
            metadata: json!({"time":"seconds","pressure":"as recorded when present"}),
        })?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reject_ambiguous_or_incomplete_lines() {
        assert!(ascii("No header").is_err());
        assert!(ascii("CSR:\nA\n\nB").is_err());
        for xml in [
            "<StrokeSet><Stroke/></StrokeSet>",
            "<StrokeSet><Stroke><Point x='1' y='2'/></Stroke></StrokeSet>",
            "<root><StrokeSet/><StrokeSet/></root>",
        ] {
            assert!(strokes(&Document::parse(xml).unwrap()).is_err());
        }
        let mut writers = Table::new();
        insert(&mut writers, "form", "a").unwrap();
        assert!(insert(&mut writers, "form", "b").is_err());
    }
}
