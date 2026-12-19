use std::process::Command;

fn score_example() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_inkrec"));
    command.args([
        "score",
        "../../eval/examples/refs.tsv",
        "../../eval/examples/hyps.tsv",
    ]);
    command
}

#[test]
fn default_output_is_micro_averaged_per_variant() {
    let output = score_example().output().unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert_eq!(
        stdout.lines().skip(1).collect::<Vec<_>>(),
        [
            "\tstrict\t2\t0\t13\t54\t0.2407\t6\t9\t0.6667",
            "\tlenient\t2\t0\t1\t50\t0.0200\t1\t8\t0.1250",
            "\tseparator\t2\t0\t13\t54\t0.2407\t6\t9\t0.6667",
        ]
    );
}

#[test]
fn per_sample_output_reproduces_the_example_report() {
    let output = score_example().arg("--per-sample").output().unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).unwrap();
    let report = include_str!("../../../eval/reports/example.md");
    assert!(report.contains(&format!("```tsv\n{stdout}```")));
}
