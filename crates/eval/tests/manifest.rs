use inkcommons_eval::manifest::check;

#[test]
fn the_repository_manifest_is_valid() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/datasets.toml");
    if let Err(problems) = check(&std::fs::read_to_string(path).unwrap()) {
        panic!("{}", problems.join("\n"));
    }
}

#[test]
fn approval_requires_licence_evidence() {
    let problems = check(
        r#"[[dataset]]
id = "x"
name = "X"
url = "https://example.org"
mode = "online"
languages = ["fr"]
status = "approved"
licence = "unknown"
"#,
    )
    .unwrap_err();
    assert_eq!(problems.len(), 4, "{problems:?}");
}
