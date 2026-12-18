use std::process::Command;

fn score_math(extra: &[&str]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_inkrec"))
        .args([
            "score-math",
            "../../eval/examples/math/references",
            "../../eval/examples/math/hypotheses",
        ])
        .args(extra)
        .output()
        .unwrap();
    assert!(output.status.success());
    String::from_utf8(output.stdout).unwrap()
}

/// Values computed by hand in docs/evaluation.md, "Maths metrics".
#[test]
fn the_example_scores_as_computed_by_hand() {
    let summary = score_math(&[]);
    let expected = "metric\tvalue
expressions\t3
missing\t1
expression_rate\t0.3333
within_1_error\t0.3333
within_2_errors\t0.6667
structure_rate\t0.6667
symbol_segments_recall\t0.7500
symbol_segments_precision\t1.0000
symbol_classes_recall\t0.6250
symbol_classes_precision\t0.8333
relations_recall\t0.8000
relations_precision\t1.0000
relation_classes_recall\t0.6000
relation_classes_precision\t0.7500
strokes\t11
delta_c\t4
delta_s\t2
delta_r\t6
delta_l\t8
delta_b\t12
mean_delta_bn\t0.3958
mean_delta_e\t0.3595
";
    assert_eq!(summary, expected);
}

#[test]
fn per_file_rows_come_first() {
    let output = score_math(&["--per-file"]);
    let rows: Vec<&str> = output.lines().take(4).collect();
    assert_eq!(
        rows,
        [
            "id\tmissing\tstrokes\tdelta_c\tdelta_s\tdelta_r\tdelta_b\tdelta_bn\tdelta_e\tstructure\tlabel_errors",
            "two-plus-seven\t0\t4\t1\t0\t2\t3\t0.1875\t0.2194\t1\t2",
            "two-plus-two\t0\t4\t0\t0\t0\t0\t0.0000\t0.0000\t1\t0",
            "x-squared\t1\t3\t3\t2\t4\t9\t1.0000\t0.8591\t0\t-",
        ]
    );
    assert!(output.ends_with(&score_math(&[])));
}
