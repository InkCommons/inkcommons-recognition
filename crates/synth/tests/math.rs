use inkcommons_inkml::math;
use inkcommons_math::LabelGraph;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::process::Command;

fn run(out: &Path, config: &Path, seed: &str) -> bool {
    Command::new(env!("CARGO_BIN_EXE_inksynth"))
        .arg("math")
        .arg("--out")
        .arg(out)
        .arg("--config")
        .arg(config)
        .args(["--seed", seed, "--limit", "40"])
        .output()
        .unwrap()
        .status
        .success()
}

fn files(dir: &Path) -> BTreeMap<String, String> {
    let mut result = BTreeMap::new();
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap().to_owned();
        if path.is_dir() {
            for (file, contents) in files(&path) {
                result.insert(format!("{name}/{file}"), contents);
            }
        } else {
            result.insert(name, fs::read_to_string(path).unwrap());
        }
    }
    result
}

#[test]
fn pages_are_reproducible_labelled_by_line_and_split_by_page_and_hand() {
    let base = Path::new("../../data/generated");
    fs::create_dir_all(base).unwrap();
    let dir = base.join(format!("test-math-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let config = dir.join("math.toml");
    let defaults = include_str!("../../../data/synth/math.toml");
    fs::write(
        &config,
        defaults.replace("shard_size = 250", "shard_size = 4"),
    )
    .unwrap();
    let (a, b, c) = (dir.join("a"), dir.join("b"), dir.join("c"));
    assert!(run(&a, &config, "7"));
    assert!(
        !run(&a, &config, "7"),
        "never writes into an existing corpus"
    );
    assert!(run(&b, &config, "7"));
    assert!(run(&c, &config, "8"));
    let corpus = files(&a);
    let replica = files(&b);
    let other = files(&c);
    fs::remove_dir_all(&dir).unwrap();
    assert!(corpus == replica, "the same seed gives the same bytes");
    assert!(corpus != other);

    let manifest: Value = serde_json::from_str(&corpus["manifest.json"]).unwrap();
    assert_eq!(manifest["kind"], "math");
    assert_eq!(manifest["samples"], 40);
    assert_eq!(manifest["vocabulary"], "inkcommons-math/1");
    assert_eq!(manifest["grammar"], "inksynth-math-1");
    assert_eq!(
        manifest["engine_commit"],
        "ef369fc07bb054d8f04d607023f3e6406fcda47a"
    );
    assert!(corpus["LICENSE"].starts_with("MIT License"));

    let mut pages: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut templates = BTreeSet::new();
    let mut total = 0;
    for split in ["train", "valid", "test"] {
        let hands: BTreeSet<&str> = manifest["hands"][split]
            .as_array()
            .unwrap()
            .iter()
            .map(|h| h.as_str().unwrap())
            .collect();
        let Some(index) = corpus.get(&format!("{split}/index.jsonl")) else {
            continue;
        };
        let rows: Vec<Value> = index
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(manifest["counts"][split], rows.len());
        total += rows.len();
        for row in rows {
            assert!(hands.contains(row["hand"].as_str().unwrap()));
            let path = row["path"].as_str().unwrap();
            assert!(path.starts_with(&format!("{split}/")));
            let (doc, annotation) = math::read(&corpus[path]).unwrap();
            let regions = annotation.unwrap().regions;
            let lines: Vec<&str> = row["latex"]
                .as_array()
                .unwrap()
                .iter()
                .map(|l| l.as_str().unwrap())
                .collect();
            // One region per line, in writing order, that together hold
            // every trace once.
            assert_eq!(regions.len(), lines.len());
            assert_eq!(row["lines"], lines.len());
            assert_eq!(row["strokes"], doc.ink.strokes.len());
            let strokes: Vec<u32> = regions.iter().flat_map(|r| r.strokes.clone()).collect();
            assert_eq!(
                strokes,
                (0..doc.ink.strokes.len() as u32).collect::<Vec<_>>()
            );
            let source: Value = serde_json::from_str(doc.annotation("source").unwrap()).unwrap();
            let mut symbols = 0;
            let mut bottom = f32::MIN;
            for (i, (region, line)) in regions.into_iter().zip(&lines).enumerate() {
                let truth = region.truth.unwrap();
                assert_eq!(truth.latex, *line);
                let graph = LabelGraph::from_latex(&truth.latex).unwrap();
                let labels: Vec<&str> = graph.symbols.iter().map(|s| s.symbol.latex()).collect();
                let truth_labels: Vec<&str> =
                    truth.symbols.iter().map(|s| s.label.as_str()).collect();
                assert_eq!(labels, truth_labels);
                assert!(region.strokes.len() >= labels.len());
                symbols += labels.len();
                // Each line is written below the previous one.
                let ys = region
                    .strokes
                    .iter()
                    .flat_map(|&s| doc.ink.strokes[s as usize].points.iter().map(|p| p.y));
                let (top, low) = ys.fold((f32::MAX, f32::MIN), |(a, b), y| (a.min(y), b.max(y)));
                assert!(top > bottom, "line {i} overlaps the line above");
                bottom = low;
                let provenance = &source["lines"][i];
                assert_eq!(provenance["latex"], *line);
                assert_eq!(
                    provenance["variants"].as_array().unwrap().len(),
                    labels.len()
                );
            }
            assert_eq!(row["symbols"], symbols);
            assert_eq!(source["hand"], row["hand"]);
            assert_eq!(source["template"], row["template"]);
            if row["template"] == "physics" {
                assert_eq!(source["ornate_capitals"], false);
            }
            templates.insert(row["template"].as_str().unwrap().to_owned());
            pages
                .entry(lines.join("\n"))
                .or_default()
                .insert(split.to_owned());
        }
    }
    assert_eq!(total, 40);
    assert!(templates.len() >= 10, "{templates:?}");
    // A page never appears in two splits.
    assert!(pages.values().all(|splits| splits.len() == 1));
}

#[test]
fn text_lines_belong_to_no_maths_region() {
    let base = Path::new("../../data/generated");
    fs::create_dir_all(base).unwrap();
    let dir = base.join(format!("test-math-text-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let config = dir.join("mixed.toml");
    fs::write(&config, include_str!("../../../data/synth/math-mixed.toml")).unwrap();
    let out = dir.join("a");
    assert!(run(&out, &config, "3"));
    let corpus = files(&out);
    fs::remove_dir_all(&dir).unwrap();
    let manifest: Value = serde_json::from_str(&corpus["manifest.json"]).unwrap();
    assert_eq!(manifest["config"]["page"]["text_lines"], 0.5);
    let (mut with_text, mut text_lines) = (0, 0);
    for (name, xml) in &corpus {
        if !name.ends_with(".inkml") {
            continue;
        }
        let (doc, annotation) = math::read(xml).unwrap();
        let regions = annotation.unwrap().regions;
        let source: Value = serde_json::from_str(
            doc.annotations
                .iter()
                .find(|(k, _)| k == "source")
                .map(|(_, v)| v.as_str())
                .unwrap(),
        )
        .unwrap();
        let lines = source["lines"].as_array().unwrap();
        let texts = lines.iter().filter(|l| l.get("text").is_some()).count();
        assert_eq!(regions.len() + texts, lines.len());
        let in_regions: usize = regions.iter().map(|r| r.strokes.len()).sum();
        assert_eq!(in_regions < doc.ink.strokes.len(), texts > 0);
        with_text += usize::from(texts > 0);
        text_lines += texts;
    }
    assert!(with_text > 0 && text_lines > 0);
}

/// M8.11e: grammar 2, and function names written letter by letter on about
/// half the pages, each name still one symbol of the truth owning all the
/// strokes of its letters.
#[test]
fn grammar_two_pages_write_function_names_letter_by_letter_as_one_symbol() {
    let base = Path::new("../../data/generated");
    fs::create_dir_all(base).unwrap();
    let dir = base.join(format!("test-math-m811e-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let config = dir.join("m811e.toml");
    fs::write(&config, include_str!("../../../data/synth/math-m811e.toml")).unwrap();
    let out = dir.join("a");
    assert!(run(&out, &config, "40"));
    let corpus = files(&out);
    fs::remove_dir_all(&dir).unwrap();
    let manifest: Value = serde_json::from_str(&corpus["manifest.json"]).unwrap();
    assert_eq!(manifest["grammar"], "inksynth-math-2");
    let functions = [r"\sin", r"\cos", r"\tan", r"\ln", r"\log", r"\exp"];
    // Strokes of each function symbol, on pages written letter by letter or not.
    let (mut letters, mut joined) = (Vec::new(), Vec::new());
    for (name, xml) in &corpus {
        if !name.ends_with(".inkml") {
            continue;
        }
        let (doc, annotation) = math::read(xml).unwrap();
        let source: Value = serde_json::from_str(
            doc.annotations
                .iter()
                .find(|(k, _)| k == "source")
                .map(|(_, v)| v.as_str())
                .unwrap(),
        )
        .unwrap();
        assert_eq!(source["grammar"], "inksynth-math-2");
        let by_letter = source["function_letters"].as_bool().unwrap();
        for region in annotation.unwrap().regions {
            let truth = region.truth.unwrap();
            // Every stroke of the region belongs to exactly one symbol.
            let owned: usize = truth.symbols.iter().map(|s| s.ink.len()).sum();
            assert_eq!(owned, region.strokes.len(), "{name}");
            LabelGraph::from_latex(&truth.latex).unwrap();
            for s in &truth.symbols {
                if functions.contains(&s.label.as_str()) {
                    if by_letter { &mut letters } else { &mut joined }.push(s.ink.len());
                }
            }
        }
    }
    assert!(
        !letters.is_empty() && !joined.is_empty(),
        "{letters:?} {joined:?}"
    );
    // A name written letter by letter has a stroke per letter at least.
    assert!(letters.iter().all(|&n| n >= 2), "{letters:?}");
    let mean = |v: &[usize]| v.iter().sum::<usize>() as f64 / v.len() as f64;
    assert!(
        mean(&letters) > mean(&joined) + 1.0,
        "{letters:?} {joined:?}"
    );
}

/// M8.12: the v2 config and its control c1 load and generate; they name
/// grammars 3 and 1 and vocabularies v2 and v1.
#[test]
fn m812_configs_name_their_grammar_and_vocabulary() {
    let base = Path::new("../../data/generated");
    fs::create_dir_all(base).unwrap();
    let dir = base.join(format!("test-math-m812-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    for (name, text, grammar, vocabulary) in [
        (
            "m812",
            include_str!("../../../data/synth/math-m812.toml"),
            "inksynth-math-3",
            "inkcommons-math/2",
        ),
        (
            "m812-c1",
            include_str!("../../../data/synth/math-m812-c1.toml"),
            "inksynth-math-1",
            "inkcommons-math/1",
        ),
    ] {
        let config = dir.join(format!("{name}.toml"));
        fs::write(&config, text).unwrap();
        let out = dir.join(name);
        assert!(run(&out, &config, "3"), "{name}");
        let manifest: Value = serde_json::from_str(&files(&out)["manifest.json"]).unwrap();
        assert_eq!(manifest["grammar"], grammar, "{name}");
        assert_eq!(manifest["vocabulary"], vocabulary, "{name}");
    }
    fs::remove_dir_all(&dir).unwrap();
}

/// M8.12 amendment 1: the order corpus is a paired twin of math-m812. The
/// same pages, labels and points, some lines written in another order, and
/// times still increasing.
#[test]
fn the_order_corpus_is_math_m812_in_another_order() {
    let base = Path::new("../../data/generated");
    fs::create_dir_all(base).unwrap();
    let dir = base.join(format!("test-math-order-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let mut pages = Vec::new();
    for (name, text) in [
        ("m812", include_str!("../../../data/synth/math-m812.toml")),
        (
            "order",
            include_str!("../../../data/synth/math-m812-order.toml"),
        ),
    ] {
        let config = dir.join(format!("{name}.toml"));
        fs::write(&config, text).unwrap();
        let out = dir.join(name);
        assert!(run(&out, &config, "3"), "{name}");
        pages.push(
            files(&out)
                .into_iter()
                .filter(|(f, _)| f.ends_with(".inkml"))
                .collect::<Vec<_>>(),
        );
    }
    assert_eq!(pages[0].len(), pages[1].len());
    let mut reordered = 0;
    for ((f, plain), (g, order)) in pages[0].iter().zip(&pages[1]) {
        assert_eq!(f, g);
        let (a, ta) = math::read(plain).unwrap();
        let (b, tb) = math::read(order).unwrap();
        let points = |ink: &inkcommons_recognizer::Ink| {
            let mut p: Vec<(i64, i64)> = ink
                .strokes
                .iter()
                .flat_map(|s| {
                    s.points
                        .iter()
                        .map(|p| ((p.x * 1e3) as i64, (p.y * 1e3) as i64))
                })
                .collect();
            p.sort_unstable();
            p
        };
        assert_eq!(a.ink.strokes.len(), b.ink.strokes.len(), "{f}");
        assert_eq!(points(&a.ink), points(&b.ink), "{f}");
        let times: Vec<f32> = b
            .ink
            .strokes
            .iter()
            .flat_map(|s| s.points.iter().map(|p| p.t.unwrap()))
            .collect();
        assert!(times.windows(2).all(|w| w[0] <= w[1]), "{f}");
        let (ta, tb) = (ta.unwrap(), tb.unwrap());
        for (ra, rb) in ta.regions.iter().zip(&tb.regions) {
            let (sa, sb) = (ra.truth.as_ref().unwrap(), rb.truth.as_ref().unwrap());
            assert_eq!(sa.latex, sb.latex, "{f}");
            assert_eq!(sa.relations, sb.relations, "{f}");
        }
        let source: Value = serde_json::from_str(b.annotation("source").unwrap()).unwrap();
        reordered += source["order_lines"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|k| !k.is_null())
            .count();
    }
    assert!(reordered > 0);
    fs::remove_dir_all(&dir).unwrap();
}

/// M8.17b: the xc supplement redraws every x of a non-physics page as a
/// crossed x of two strokes, and its pages are reproducible.
#[test]
fn the_xc_supplement_writes_every_x_as_two_strokes() {
    let base = Path::new("../../data/generated");
    fs::create_dir_all(base).unwrap();
    let dir = base.join(format!("test-math-xc-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let config = dir.join("xc.toml");
    fs::write(
        &config,
        include_str!("../../../data/synth/math-m817b-xc.toml"),
    )
    .unwrap();
    let (a, b) = (dir.join("a"), dir.join("b"));
    assert!(run(&a, &config, "3") && run(&b, &config, "3"));
    let pages = files(&a);
    assert_eq!(pages, files(&b));
    let manifest: Value = serde_json::from_str(&pages["manifest.json"]).unwrap();
    assert_eq!(manifest["config"]["formula"]["crossed_x"], 1.0);
    let mut crossed = 0;
    for (f, text) in pages.iter().filter(|(f, _)| f.ends_with(".inkml")) {
        let (doc, truth) = math::read(text).unwrap();
        let source: Value = serde_json::from_str(doc.annotation("source").unwrap()).unwrap();
        if source["template"] == "physics" {
            continue;
        }
        for region in truth.unwrap().regions {
            for s in &region.truth.unwrap().symbols {
                if s.label == "x" {
                    assert_eq!(s.ink.len(), 2, "{f}");
                    crossed += 1;
                }
            }
        }
    }
    assert!(crossed > 10, "{crossed}");
    fs::remove_dir_all(&dir).unwrap();
}
