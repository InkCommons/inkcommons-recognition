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
separator_expression_rate\t0.3333
separator_within_1_error\t0.3333
separator_within_2_errors\t0.6667
separator_delta_c\t4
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

/// References without strokes, as for written prompts, are compared by
/// layout. Values as in the unit tests of `compare_layout`.
#[test]
fn layout_only_references_are_compared_by_layout() {
    let dir = std::path::Path::new("../../data/generated")
        .join(format!("test-score-layout-{}", std::process::id()));
    let (refs, hyps) = (dir.join("refs"), dir.join("hyps"));
    std::fs::create_dir_all(&refs).unwrap();
    std::fs::create_dir_all(&hyps).unwrap();
    let layout = "O, a, x, 1.0\nO, b, 2, 1.0\nO, c, +, 1.0\nO, d, 1, 1.0\n\
        R, a, b, Sup, 1.0\nR, a, c, Right, 1.0\nR, c, d, Right, 1.0\n";
    std::fs::write(refs.join("one.lg"), layout).unwrap();
    std::fs::write(refs.join("two.lg"), layout).unwrap();
    // Same layout over strokes, and a wrong label over strokes.
    std::fs::write(
        hyps.join("one.lg"),
        "O, a, x, 1.0, 0, 1\nO, b, 2, 1.0, 2\nO, c, +, 1.0, 3, 4\nO, d, 1, 1.0, 5\n\
         R, a, b, Sup, 1.0\nR, a, c, Right, 1.0\nR, c, d, Right, 1.0\n",
    )
    .unwrap();
    std::fs::write(
        hyps.join("two.lg"),
        "O, a, y, 1.0, 0\nO, b, 2, 1.0, 1\nO, c, +, 1.0, 2\nO, d, 1, 1.0, 3\n\
         R, a, b, Sup, 1.0\nR, a, c, Right, 1.0\nR, c, d, Right, 1.0\n",
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_inkrec"))
        .args(["score-math"])
        .args([&refs, &hyps])
        .output()
        .unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(output.status.success());
    let out = String::from_utf8(output.stdout).unwrap();
    for row in [
        "comparison\tlayout",
        "expression_rate\t0.5000",
        "within_1_error\t1.0000",
        "symbol_classes_recall\t0.8750",
        "symbols\t8",
        "delta_s\t0",
    ] {
        assert!(out.lines().any(|l| l == row), "{row}\n{out}");
    }
}

/// A decimal comma read as a point is one class error in the main rows and
/// none in the separator-insensitive rows.
#[test]
fn separator_rows_fold_decimal_separators() {
    let dir = std::path::Path::new("../../data/generated")
        .join(format!("test-score-separator-{}", std::process::id()));
    let (refs, hyps) = (dir.join("refs"), dir.join("hyps"));
    std::fs::create_dir_all(&refs).unwrap();
    std::fs::create_dir_all(&hyps).unwrap();
    let graph = |latex: &str| {
        let mut g = inkcommons_math::LabelGraph::from_latex(latex).unwrap();
        g.symbols.iter_mut().for_each(|s| s.source = None);
        inkcommons_math::lg::write(&g)
    };
    std::fs::write(refs.join("fr.lg"), graph("0{,}25")).unwrap();
    std::fs::write(hyps.join("fr.lg"), graph("0.25")).unwrap();
    std::fs::write(refs.join("other.lg"), graph("x, 1")).unwrap();
    std::fs::write(hyps.join("other.lg"), graph("x. 1")).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_inkrec"))
        .args(["score-math"])
        .args([&refs, &hyps])
        .output()
        .unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(output.status.success());
    let out = String::from_utf8(output.stdout).unwrap();
    for row in [
        "expression_rate\t0.0000",
        "delta_c\t2",
        // Only the comma between digits folds; `x, 1` keeps its error.
        "separator_expression_rate\t0.5000",
        "separator_delta_c\t1",
    ] {
        assert!(out.lines().any(|l| l == row), "{row}\n{out}");
    }
}
