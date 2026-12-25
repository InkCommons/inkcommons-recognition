//! Population profiles pooled from small hand-made synthetic individual
//! profiles (ADR 0043, 3.11). No real handwriting, no real profile.
use inkcommons_graphometry::style::STYLE_VERSION;
use inkcommons_inbox::population::{compare, export, pool, MIN_WRITERS};
use serde_json::{json, Value};

/// A straight one-stroke shape of 4 points, shifted by `dy`, with one mode.
fn shape(dy: f64, n: usize) -> Value {
    json!({
        "n": n, "n_of": "instances", "status": "ok", "points": 4, "parameterisation": "arc_length",
        "mean": [[0.0, dy], [0.3, dy], [0.6, dy], [0.9, dy]],
        "modes": [{ "variance": 0.01, "vector": [[0.0, 0.5], [0.0, 0.5], [0.0, 0.5], [0.0, 0.5]] }],
        "residual_sd": 0.01,
    })
}

/// One synthetic writer: slant `slant` (sd 0.05, n 10), a letter `a` whose
/// stroke sits at `dy`, a join `on` with `p` connections, and no time channel.
fn writer(slant: f64, dy: f64, p: f64, join_ok: bool) -> Value {
    json!({
        "format": "inkcommons-style-profile", "version": 1,
        "catalogue": "inkcommons-graphometry-measures/1", "created": "2026-12",
        "tool": { "name": "inkcommons-graphometry", "version": "0.0.0",
                  "parameters": { "style_definitions": STYLE_VERSION } },
        "scope": "individual",
        "input": { "files": 2, "samples": 10, "strokes": 40, "characters": 60,
                   "text_aligned": true, "alignment": "forced",
                   "languages": { "fr": 10 }, "roles": { "training": 10 }, "excluded": { "dev": 1 },
                   "channels": { "time": false, "pressure": "absent", "tilt": false },
                   "length_units": ["x_height"] },
        "frame": { "length": "x_height", "origin": "letter baseline-left", "y": "up", "deslanted": true },
        "measures": {
            "word.slant": { "level": "word", "kind": "continuous", "unit": "ratio", "n": 10, "n_of": "words",
                            "status": "ok", "coverage": 1.0, "within": { "mean": slant, "sd": 0.05 },
                            "estimate": { "mean_ci95": [slant - 0.03, slant + 0.03], "method": "bootstrap over samples" } },
            "kinematics.speed": { "level": "kinematics", "kind": "continuous", "unit": "x_height/s", "n": 0,
                                  "n_of": "samples", "status": "unavailable", "reason": "no_time_channel", "coverage": 0.0 },
        },
        "letters": {
            "a": { "n": 12, "n_of": "letters", "status": "ok", "class": "round",
                   "allographs": { "c1": { "n": 12, "n_of": "instances", "status": "ok", "frequency": 1.0,
                                           "assignment": "cluster", "strokes": [{ "shape": shape(dy, 12) }] } } },
            "z": { "n": 2, "n_of": "letters", "status": "low_n", "reason": "too_few", "class": "body",
                   "fallback": { "from": "class:body", "reason": "too_few" } },
        },
        "marks": {},
        "joins": {
            "on": { "n": 10, "n_of": "boundaries", "status": if join_ok { "ok" } else { "low_n" },
                    "p_connect": { "kind": "continuous", "unit": "ratio", "n": 10, "n_of": "boundaries",
                                   "status": if join_ok { "ok" } else { "low_n" }, "within": { "mean": p, "sd": 0.3 } } },
        },
        "layout": { "word_gap": { "kind": "continuous", "unit": "x_height", "n": 30, "n_of": "samples",
                                  "status": "ok", "within": { "mean": 1.0 + slant, "sd": 0.2 } } },
        "kinematics": { "pauses": { "n": 0, "n_of": "pauses", "status": "unavailable", "reason": "no_time_channel" } },
        "pressure": { "level": { "n": 0, "n_of": "strokes", "status": "unavailable", "reason": "no_pressure" } },
        "tilt": {}, "math": {},
        "privacy": { "classification": "personal", "publishable": false },
    })
}

fn close(a: &Value, b: f64) {
    let a = a.as_f64().unwrap_or_else(|| panic!("not a number: {a}"));
    assert!((a - b).abs() < 1e-3, "{a} != {b}");
}

#[test]
fn summaries_pool_within_and_between_writers() {
    let w = [
        writer(0.1, 0.0, 0.5, true),
        writer(0.2, 0.1, 0.6, true),
        writer(0.3, 0.2, 0.7, true),
    ];
    let refs: Vec<&Value> = w.iter().collect();
    let pooled = pool(&refs, "2026-12").unwrap();
    let p = &pooled.profile;
    assert_eq!(p["scope"], "population");
    assert_eq!(p["population"]["writers"], 3);
    assert_eq!(p["privacy"]["publishable"], false);
    assert_eq!(p["input"]["samples"], 30);
    assert_eq!(p["input"]["excluded"]["dev"], 3);
    let slant = &p["measures"]["word.slant"];
    close(&slant["within"]["mean"], 0.2);
    close(&slant["within"]["sd"], 0.05);
    close(&slant["between"]["mean"], 0.2);
    close(&slant["between"]["sd"], 0.1);
    assert_eq!(slant["n"], 30);
    assert_eq!(slant["level"], "word");
    // Fewer than 5 writers: kept for the preview, but not `ok`.
    assert_eq!(slant["status"], "low_n");
    assert_eq!(slant["reason"], "too_few_writers");
    assert_eq!(slant["estimate"]["method"], "bootstrap over writers");
    let ci = slant["estimate"]["mean_ci95"].as_array().unwrap();
    assert!(ci[0].as_f64().unwrap() <= 0.2 && ci[1].as_f64().unwrap() >= 0.2);
    // No quantiles below 20 writers.
    assert!(slant["between"].get("q05").is_none());
    assert_eq!(pooled.writers["measures/word.slant"], 3);
    // Unavailable everywhere: the writers' reason.
    assert_eq!(p["measures"]["kinematics.speed"]["status"], "unavailable");
    assert_eq!(
        p["measures"]["kinematics.speed"]["reason"],
        "no_time_channel"
    );
    assert_eq!(p["kinematics"]["pauses"]["reason"], "no_time_channel");
    close(&p["layout"]["word_gap"]["between"]["mean"], 1.2);
    // Joins: the pair's p(connect) between writers.
    close(&p["joins"]["on"]["p_connect"]["between"]["mean"], 0.6);
    assert_eq!(pooled.writers["joins/on"], 3);
    // Letters: pooled mean shape, between-writer model of the mean shapes.
    let a = &p["letters"]["a"]["allographs"]["pooled"];
    let stroke = &a["strokes"][0]["shape"];
    close(&stroke["mean"][0][1], 0.1);
    close(&stroke["between"]["mean"][2][1], 0.1);
    assert_eq!(stroke["between"]["n"], 3);
    // Between-writer modes need 10 writers.
    assert!(stroke["between"].get("modes").is_none());
    close(&stroke["modes"][0]["variance"], 0.01);
    assert_eq!(p["letters"]["z"]["status"], "low_n");
    assert_eq!(p["letters"]["z"]["fallback"]["from"], "class:body");
}

#[test]
fn one_writer_is_compared_with_the_set() {
    let w = [
        writer(0.1, 0.0, 0.5, true),
        writer(0.2, 0.1, 0.6, true),
        writer(0.3, 0.2, 0.7, true),
    ];
    let refs: Vec<&Value> = w.iter().collect();
    let pooled = pool(&refs, "2026-12").unwrap();
    let c = compare(&pooled, &w[2]);
    close(&c["measures/word.slant"]["value"], 0.3);
    close(&c["measures/word.slant"]["z"], 1.0);
    // Two writers below, itself counted half.
    close(&c["measures/word.slant"]["percentile"], 250.0 / 3.0);
    assert!(c.contains_key("joins/on/p_connect"));
    // An outsider above every writer of the set.
    let c = compare(&pooled, &writer(0.6, 0.0, 0.5, true));
    close(&c["measures/word.slant"]["z"], 4.0);
    close(&c["measures/word.slant"]["percentile"], 100.0);
    assert!(!c.contains_key("measures/kinematics.speed"));
}

#[test]
fn export_needs_five_writers_and_keeps_only_status_below_five() {
    let few = [writer(0.1, 0.0, 0.5, true), writer(0.2, 0.1, 0.6, true)];
    let refs: Vec<&Value> = few.iter().collect();
    let err = export(&pool(&refs, "2026-12").unwrap()).unwrap_err();
    assert!(err.contains("5 writers"), "{err}");

    // Five writers; the join is well measured by two of them only.
    let w: Vec<Value> = (0..MIN_WRITERS)
        .map(|i| writer(0.1 * i as f64, 0.05 * i as f64, 0.5, i < 2))
        .collect();
    let refs: Vec<&Value> = w.iter().collect();
    let pooled = pool(&refs, "2026-12").unwrap();
    let out = export(&pooled).unwrap();
    assert_eq!(out["privacy"]["publishable"], true);
    assert_eq!(out["privacy"]["classification"], "aggregate");
    assert_eq!(out["population"]["writers"], 5);
    let slant = &out["measures"]["word.slant"];
    assert_eq!(slant["status"], "ok");
    close(&slant["between"]["sd"], 0.1581);
    let join = &out["joins"]["on"];
    assert_eq!(join["status"], "low_n");
    assert_eq!(join["reason"], "too_few_writers");
    assert!(join.get("p_connect").is_none(), "{join}");
    let a = &out["letters"]["a"]["allographs"]["pooled"]["strokes"][0]["shape"];
    assert_eq!(a["status"], "ok");
    assert_eq!(a["between"]["status"], "ok");
    // No per-writer value: none of the writers' slants is in the file.
    let text = out.to_string();
    for own in ["\"mean\":0.1,", "\"mean\":0.4,", "\"mean\":0.0,"] {
        assert!(!text.contains(own), "{own}");
    }
}

#[test]
fn only_individual_profiles_of_one_catalogue_are_pooled() {
    let a = writer(0.1, 0.0, 0.5, true);
    let mut b = writer(0.2, 0.0, 0.5, true);
    b["catalogue"] = json!("inkcommons-graphometry-measures/2");
    assert!(pool(&[&a, &b], "2026-12").is_err());
    let mut c = writer(0.2, 0.0, 0.5, true);
    c["scope"] = json!("population");
    assert!(pool(&[&a, &c], "2026-12").is_err());
    let mut d = writer(0.2, 0.0, 0.5, true);
    d["version"] = json!(2);
    assert!(pool(&[&a, &d], "2026-12").is_err());
}

#[test]
fn profiles_of_older_definitions_are_never_pooled() {
    let a = writer(0.1, 0.0, 0.5, true);
    let mut old = writer(0.2, 0.0, 0.5, true);
    old["tool"]["parameters"]["style_definitions"] = json!(STYLE_VERSION - 1);
    let err = pool(&[&a, &old], "2026-12").err().unwrap();
    assert!(err.contains("recompute"), "{err}");
    let mut none = writer(0.2, 0.0, 0.5, true);
    none["tool"]["parameters"] = json!({});
    assert!(pool(&[&a, &none], "2026-12").is_err());
    let pooled = pool(&[&a], "2026-12").unwrap();
    assert_eq!(
        pooled.profile["tool"]["parameters"]["style_definitions"],
        json!(STYLE_VERSION)
    );
}

/// Set `STYLE_POPULATION_DUMP=DIR` to write a synthetic exported population
/// for schema validation.
#[test]
fn dump_for_schema_validation() {
    let Ok(dir) = std::env::var("STYLE_POPULATION_DUMP") else {
        return;
    };
    let w: Vec<Value> = (0..6)
        .map(|i| writer(0.1 * i as f64, 0.05 * i as f64, 0.5, true))
        .collect();
    let refs: Vec<&Value> = w.iter().collect();
    let out = export(&pool(&refs, "2026-12").unwrap()).unwrap();
    std::fs::write(
        format!("{dir}/population.json"),
        serde_json::to_string_pretty(&out).unwrap(),
    )
    .unwrap();
}
