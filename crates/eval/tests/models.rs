use inkcommons_eval::models::check;

#[test]
fn the_repository_register_is_valid() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/models.toml");
    if let Err(problems) = check(&std::fs::read_to_string(path).unwrap()) {
        panic!("{}", problems.join("\n"));
    }
}

const CANDIDATE: &str = r#"[[model]]
id = "x-0.5b"
name = "X"
url = "https://example.org"
role = "teacher"
status = "candidate"
licence = "unknown"
"#;

const FACTS: &str = r#"params = "0.5B"
training_data = "Not disclosed"
uses = { outputs_training = "allowed", commercial = "allowed" }
licence_url = "https://example.org/licence"
checked = "2026-12-19"
"#;

#[test]
fn review_requires_facts_and_evidence() {
    check(CANDIDATE).unwrap();
    let review = CANDIDATE.replace("candidate", "reviewing");
    let problems = check(&review).unwrap_err();
    for field in [
        "params",
        "training_data",
        "uses",
        "licence_url",
        "checked",
        "known licence",
    ] {
        assert!(problems.iter().any(|p| p.contains(field)), "{problems:?}");
    }
    let complete = review.replace("unknown", "Apache-2.0") + FACTS;
    check(&complete).unwrap();
    assert!(check(&complete.replace("2026-12-19", "19/12/2026")).is_err());
    let problems = check(&complete.replace("reviewing", "approved")).unwrap_err();
    assert_eq!(problems, ["x-0.5b: approved models need a reviewer"]);
}

#[test]
fn approval_requires_commercial_use_and_training_on_outputs() {
    let approved = CANDIDATE
        .replace("candidate", "approved")
        .replace("unknown", "Apache-2.0")
        + FACTS
        + "reviewer = \"M\"\n";
    check(&approved).unwrap();
    for (from, to, field) in [
        (
            "commercial = \"allowed\"",
            "commercial = \"prohibited\"",
            "commercial",
        ),
        (
            "outputs_training = \"allowed\"",
            "outputs_training = \"conditional\"",
            "outputs_training",
        ),
    ] {
        let problems = check(&approved.replace(from, to)).unwrap_err();
        assert!(problems.iter().any(|p| p.contains(field)), "{problems:?}");
    }
}

#[test]
fn rejection_needs_a_reason_and_fields_are_strict() {
    let rejected = CANDIDATE.replace("candidate", "rejected");
    assert!(check(&rejected).is_err());
    check(&(rejected.clone() + "notes = \"NC weights\"\n")).unwrap();
    assert!(check(&CANDIDATE.replace("teacher", "product")).is_err());
    assert!(check(&(CANDIDATE.to_owned() + "shipped = true\n")).is_err());
}

#[test]
fn revision_is_a_full_commit_hash() {
    let pinned = |r: &str| CANDIDATE.to_owned() + &format!("revision = \"{r}\"\n");
    check(&pinned("93efa2f097d58c2a74874c7e644dbc9b0cee75a2")).unwrap();
    assert!(check(&pinned("93efa2f")).is_err());
    assert!(check(&pinned("main")).is_err());
}
