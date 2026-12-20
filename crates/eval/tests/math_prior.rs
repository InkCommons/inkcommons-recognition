//! `inkrec math-prior`: held-out lists 1 to 4 (M8.11e) and, for the M8.12
//! prior, the diagnostic list 5 too are left out of the prior's lines.

use inkcommons_eval::math_prompts;
use std::fs;
use std::process::Command;

#[test]
fn the_diagnostic_list_is_left_out_on_request_only() {
    let held = math_prompts::list_in(math_prompts::LIST_ID, 4)
        .unwrap()
        .prompts[0]
        .canonical
        .clone();
    let diagnostic = math_prompts::list_in(math_prompts::LIST_ID, 5)
        .unwrap()
        .prompts[0]
        .canonical
        .clone();
    let dir = std::env::temp_dir().join(format!("inkrec-math-prior-{}", std::process::id()));
    fs::create_dir_all(dir.join("train")).unwrap();
    let row = serde_json::json!({ "latex": [held, diagnostic, "x + 1 = 2"] });
    fs::write(dir.join("train/index.jsonl"), format!("{row}\n")).unwrap();
    let run = |flag: &str| {
        let mut c = Command::new(env!("CARGO_BIN_EXE_inkrec"));
        c.arg("math-prior")
            .arg(&dir)
            .arg("train")
            .arg(dir.join(format!("prior{flag}.tsv")));
        if !flag.is_empty() {
            c.arg(flag);
        }
        let out = c.output().unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap()
    };
    let four = run("--exclude-held-out");
    let five = run("--exclude-held-out-and-diagnostic");
    let none = run("");
    fs::remove_dir_all(&dir).unwrap();
    assert!(four.contains("1 held-out lines left out"), "{four}");
    assert!(four.contains(": 2 lines"), "{four}");
    assert!(five.contains("2 held-out lines left out"), "{five}");
    assert!(five.contains(": 1 lines"), "{five}");
    assert!(none.contains(": 3 lines"), "{none}");
}
