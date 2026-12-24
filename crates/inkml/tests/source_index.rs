// SPDX-FileCopyrightText: 2026 InkCommons contributors
// SPDX-License-Identifier: MIT

use inkcommons_inkml::{read, read_with_source};

#[test]
fn keeps_original_units_clocks_and_physical_trace_order() {
    let source = r##"<?xml version="1.0"?>
<i:ink xmlns:i="http://www.w3.org/2003/InkML" xmlns:x="urn:extra">
  <!-- Metadata and character references must survive byte for byte. -->
  <i:definitions><i:traceFormat xml:id="fmt"><i:channel name="X" units="mm"/><i:channel name="Y" units="mm"/><i:channel name="T" units="ms" respectTo="#clock"/><i:channel name="F" min="0" max="1023"/></i:traceFormat><i:context xml:id="ctx" traceFormatRef="#fmt"/><i:timestamp xml:id="clock">2026-01-02T03:04:05Z</i:timestamp><x:calibration value="A&amp;B"/></i:definitions>
  <i:annotationXML><x:metadata><i:trace>99 99</i:trace></x:metadata></i:annotationXML>
  <i:traceGroup contextRef="#ctx"><i:trace xml:id="a" timeOffset="42"><![CDATA[0 0 0 0.1, 3 4 5 0.2]]></i:trace><i:traceGroup><i:trace xml:id="b">3 4 8 0.3</i:trace></i:traceGroup></i:traceGroup>
</i:ink>"##;
    let indexed = read_with_source(source).unwrap();
    assert_eq!(indexed.source(), source);
    assert_eq!(indexed.document, read(source).unwrap());
    assert_eq!(indexed.trace_element_indices.len(), 2);
    let first = &indexed.elements[indexed.trace_element_indices[0]];
    let second = &indexed.elements[indexed.trace_element_indices[1]];
    assert!(indexed
        .fragment(&first.source_range)
        .unwrap()
        .contains("timeOffset=\"42\""));
    assert!(indexed
        .fragment(&first.source_range)
        .unwrap()
        .contains("<![CDATA["));
    assert!(indexed
        .fragment(&second.source_range)
        .unwrap()
        .contains("xml:id=\"b\""));
    let id = first
        .attributes
        .iter()
        .find(|a| a.local_name == "id")
        .unwrap();
    assert_eq!(
        id.namespace.as_deref(),
        Some("http://www.w3.org/XML/1998/namespace")
    );
    assert_eq!(indexed.fragment(&id.source_range), Some("xml:id=\"a\""));
    assert_eq!(
        indexed.document.trace_ids,
        [Some("a".into()), Some("b".into())]
    );
    let channel = indexed
        .elements
        .iter()
        .find(|e| {
            e.local_name == "channel" && e.attributes.iter().any(|a| a.local_name == "respectTo")
        })
        .unwrap();
    let unit = channel
        .attributes
        .iter()
        .find(|a| a.local_name == "units")
        .unwrap();
    assert_eq!(indexed.fragment(&unit.source_range), Some("units=\"ms\""));
    let clock = channel
        .attributes
        .iter()
        .find(|a| a.local_name == "respectTo")
        .unwrap();
    assert_eq!(
        indexed.fragment(&clock.source_range),
        Some("respectTo=\"#clock\"")
    );
    let group = indexed.elements[first.parent.unwrap()].local_name.as_str();
    assert_eq!(group, "traceGroup");
    let custom = indexed
        .elements
        .iter()
        .find(|e| e.local_name == "calibration")
        .unwrap();
    assert_eq!(custom.namespace.as_deref(), Some("urn:extra"));
    let value = custom
        .attributes
        .iter()
        .find(|a| a.local_name == "value")
        .unwrap();
    assert_eq!(
        indexed.fragment(&value.source_range),
        Some("value=\"A&amp;B\"")
    );
    assert_eq!(
        indexed.fragment(&(source.len() + 1..source.len() + 2)),
        None
    );
}

#[test]
fn source_index_does_not_expand_supported_inkml_subset() {
    let invalid = "<ink><trace>0 0, '1 1</trace></ink>";
    assert_eq!(
        read(invalid).unwrap_err(),
        read_with_source(invalid).err().unwrap()
    );
}

#[test]
fn invalid_utf8_boundaries_are_not_exposed_as_fragments() {
    let source = "<ink><annotation type=\"label\">é</annotation><trace>0 0</trace></ink>";
    let doc = read_with_source(source).unwrap();
    let offset = source.find('é').unwrap();
    assert_eq!(doc.fragment(&(offset..offset + 2)), Some("é"));
    assert_eq!(doc.fragment(&(offset + 1..offset + 2)), None);
}
