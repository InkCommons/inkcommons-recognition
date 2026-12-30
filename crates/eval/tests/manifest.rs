use inkcommons_eval::manifest::{check, training_refusal, Permission};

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

fn repository_register() -> String {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/datasets.toml");
    std::fs::read_to_string(path).unwrap()
}

#[test]
fn the_volunteer_words_collection_is_never_a_training_input() {
    let register = repository_register();
    let refusal = training_refusal(&register, "inkcommons-volunteer-words-v1")
        .expect("inkcommons-volunteer-words-v1 must be refused as a training input");
    assert!(
        refusal.contains("prohibited") && refusal.contains("2026-12-24"),
        "{refusal}"
    );
    let entry = check(&register)
        .unwrap()
        .dataset
        .into_iter()
        .find(|d| d.id == "inkcommons-volunteer-words-v1")
        .unwrap();
    // Evaluation stays as reviewed.
    assert!(matches!(
        entry.uses.unwrap().evaluation,
        Permission::Conditional
    ));
    // Training inputs that the register allows still pass; unknown ids do not.
    assert_eq!(training_refusal(&register, "inkcommons-synthetic"), None);
    assert!(training_refusal(&register, "no-such-dataset").is_some());
}

#[test]
fn the_register_records_the_maintainer_decisions_of_2026_12_30() {
    let register = repository_register();
    let datasets = check(&register).unwrap().dataset;
    let entry = |id: &str| datasets.iter().find(|d| d.id == id).unwrap();
    // Volunteer maths: training only under the per-session condition of its
    // notes (eval-extra sessions with training ticked), which the inbox and
    // the Julia corpus gate enforce; the id itself is not refused.
    let math = entry("inkcommons-volunteer-math");
    let uses = math.uses.as_ref().unwrap();
    assert!(matches!(uses.training, Permission::Conditional));
    assert!(matches!(uses.evaluation, Permission::Allowed));
    assert!(matches!(uses.commercial, Permission::Allowed));
    for needle in [
        "eval-extra",
        "inkcommons-math-eval-prompts",
        "2026-12-19",
        "2026-12-30",
    ] {
        assert!(
            math.notes.contains(needle),
            "volunteer-math notes lack {needle}"
        );
    }
    assert_eq!(
        training_refusal(&register, "inkcommons-volunteer-math"),
        None
    );
    // IBM_UB_1 and IBM_UB_2 are not pursued: rejected, so never training.
    for id in ["ibm-ub-1", "ibm-ub-2"] {
        assert_eq!(entry(id).status, "rejected", "{id}");
        assert!(entry(id).notes.contains("2026-12-17"), "{id}");
        let refusal = training_refusal(&register, id).unwrap();
        assert!(refusal.contains("rejected"), "{refusal}");
    }
    // The published synthetic documents corpus has its own CC BY 4.0 entry.
    let documents = entry("inkcommons-synthetic-documents");
    assert_eq!(documents.status, "approved");
    assert_eq!(documents.licence, "CC-BY-4.0");
    assert!(documents.notes.contains("PluColl") && documents.notes.contains("do not train on"));
}

#[test]
fn training_refusal_follows_the_entry() {
    let reviewed = CANDIDATE
        .replace("candidate", "reviewing")
        .replace("unknown", "custom")
        + FACTS
        + "licence_url = \"https://example.org/terms\"\nchecked = \"2026-12-17\"\n";
    assert_eq!(training_refusal(&reviewed, "x"), None);
    let prohibited = reviewed.replace("training = \"conditional\"", "training = \"prohibited\"");
    assert!(training_refusal(&prohibited, "x").is_some());
    let unknown = reviewed.replace("training = \"conditional\"", "training = \"unknown\"");
    assert!(training_refusal(&unknown, "x").is_some());
    assert!(
        training_refusal(CANDIDATE, "x").is_some(),
        "no uses recorded"
    );
    assert!(training_refusal(&reviewed.replace("reviewing", "rejected"), "x").is_some());
}

#[test]
fn commercial_prohibition_rules_out_allowed_training() {
    let reviewed = CANDIDATE
        .replace("candidate", "reviewing")
        .replace("unknown", "custom")
        + FACTS
        + "licence_url = \"https://example.org/terms\"\nchecked = \"2026-12-17\"\n";
    let allowed = reviewed.replace("training = \"conditional\"", "training = \"allowed\"");
    let problems = check(&allowed).unwrap_err();
    assert!(
        problems.iter().any(|p| p.contains("commercial")),
        "{problems:?}"
    );
}

#[test]
fn a_training_decision_needs_prohibited_training_a_date_and_a_reason() {
    let reviewed = CANDIDATE
        .replace("candidate", "reviewing")
        .replace("unknown", "custom")
        + FACTS
        + "licence_url = \"https://example.org/terms\"\nchecked = \"2026-12-17\"\n";
    let decision = "training_decision = { decided = \"2026-12-24\", reason = \"why\" }\n";
    let prohibited = reviewed.replace("training = \"conditional\"", "training = \"prohibited\"");
    check(&(prohibited.clone() + decision)).unwrap();
    let problems = check(&(reviewed + decision)).unwrap_err();
    assert!(
        problems.iter().any(|p| p.contains("training_decision")),
        "{problems:?}"
    );
    let bad = decision.replace("2026-12-24", "24/12").replace("why", " ");
    assert_eq!(check(&(prohibited + &bad)).unwrap_err().len(), 2);
}
