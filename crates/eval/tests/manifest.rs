use inkcommons_eval::manifest::{check, Permission};

#[test]
fn the_repository_manifest_is_valid() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/datasets.toml");
    if let Err(problems) = check(&std::fs::read_to_string(path).unwrap()) {
        panic!("{}", problems.join("\n"));
    }
}

const CANDIDATE: &str = r#"[[dataset]]
id = "x"
name = "X"
url = "https://example.org"
mode = "online"
languages = ["fr"]
status = "candidate"
licence = "unknown"
"#;

const FACTS: &str = r#"access = "direct"
writers = "1"
samples = "20 words"
uses = { training = "conditional", evaluation = "allowed", commercial = "prohibited" }
"#;

#[test]
fn approval_requires_licence_evidence() {
    let source = CANDIDATE.replace("candidate", "approved") + FACTS;
    let problems = check(&source).unwrap_err();
    assert_eq!(problems.len(), 4, "{problems:?}");
}

#[test]
fn review_requires_facts_and_evidence_but_no_reviewer() {
    check(CANDIDATE).unwrap();
    let review = CANDIDATE.replace("candidate", "reviewing");
    let problems = check(&review).unwrap_err();
    for field in [
        "access",
        "writers",
        "samples",
        "uses",
        "licence_url",
        "checked",
        "known licence",
    ] {
        assert!(problems.iter().any(|p| p.contains(field)), "{problems:?}");
    }
    let complete = review.replace("unknown", "custom")
        + FACTS
        + "licence_url = \"https://example.org/terms\"\nchecked = \"2026-12-17\"\n";
    check(&complete).unwrap();
    assert!(
        check(&complete.replace("https://example.org/terms", "http://example.org/terms")).is_err()
    );
    assert!(check(&complete.replace("2026-12-17", "17/12/2026")).is_err());
    assert!(check(&complete.replace("20 words", " ")).is_err());
    let problems = check(&complete.replace("reviewing", "approved")).unwrap_err();
    assert_eq!(problems, ["x: approved datasets need a reviewer"]);
}

#[test]
fn uses_distinguish_unknown_from_prohibited_and_reject_typos() {
    let source = CANDIDATE.to_owned() + FACTS;
    let manifest = check(&source.replace("prohibited", "unknown")).unwrap();
    let uses = manifest.dataset[0].uses.as_ref().unwrap();
    assert!(matches!(uses.training, Permission::Conditional));
    assert!(matches!(uses.evaluation, Permission::Allowed));
    assert!(matches!(uses.commercial, Permission::Unknown));
    assert!(check(&source.replace("prohibited", "maybe")).is_err());
    assert!(check(&source.replace("training", "train")).is_err());
    assert!(check(&source.replace("evaluation = \"allowed\", ", "")).is_err());
}
