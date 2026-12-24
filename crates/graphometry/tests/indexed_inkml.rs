// SPDX-FileCopyrightText: 2026 InkCommons contributors
// SPDX-License-Identifier: MIT

use inkcommons_graphometry::{measure_inkml, Status, TimeUnit};

#[test]
fn measurements_keep_a_lossless_source_index_without_assuming_units() {
    let source = r##"<ink xmlns="http://www.w3.org/2003/InkML"><definitions><context xml:id="ctx"><traceFormat><channel name="X" units="mm"/><channel name="Y" units="mm"/><channel name="T" units="ms" respectTo="#clock"/></traceFormat></context><timestamp xml:id="clock">2026-01-02T03:04:05Z</timestamp></definitions><traceGroup contextRef="#ctx"><trace xml:id="t0" timeOffset="42">0 0 0, 3 4 1000</trace></traceGroup></ink>"##;
    let indexed = measure_inkml(source, "synthetic", None).unwrap();
    assert_eq!(indexed.source.source(), source);
    let trace = &indexed.source.elements[indexed.source.trace_element_indices[0]];
    assert!(indexed
        .source
        .fragment(&trace.source_range)
        .unwrap()
        .contains("timeOffset=\"42\""));
    let channel = indexed
        .source
        .elements
        .iter()
        .find(|e| {
            e.local_name == "channel" && e.attributes.iter().any(|a| a.local_name == "respectTo")
        })
        .unwrap();
    let units = channel
        .attributes
        .iter()
        .find(|a| a.local_name == "units")
        .unwrap();
    assert_eq!(
        indexed.source.fragment(&units.source_range),
        Some("units=\"ms\"")
    );
    assert_eq!(indexed.report.strokes[0].trace_id.as_deref(), Some("t0"));
    assert_eq!(indexed.report.source.time_unit, None);
    let speed = indexed.report.strokes[0]
        .measurements
        .iter()
        .find(|m| m.metric_id == "stroke.mean_velocity")
        .unwrap();
    assert_eq!(speed.status, Status::Unavailable);
    let attested = measure_inkml(source, "synthetic", Some(TimeUnit::Milliseconds)).unwrap();
    let speed = attested.report.strokes[0]
        .measurements
        .iter()
        .find(|m| m.metric_id == "stroke.mean_velocity")
        .unwrap();
    assert_eq!(speed.status, Status::Estimated);
    assert_eq!(speed.value, Some(5.));
    assert_eq!(attested.source.source(), source);
}
