use inkcommons_eval::metrics::{cer, edit_distance, normalize, wer, Tally};

#[test]
fn edit_distance_counts_insertions_deletions_and_substitutions() {
    let d = |a: &str, b: &str| {
        edit_distance(
            &a.chars().collect::<Vec<_>>(),
            &b.chars().collect::<Vec<_>>(),
        )
    };
    assert_eq!(d("kitten", "sitting"), 3);
    assert_eq!(d("", "abc"), 3);
    assert_eq!(d("abc", "abc"), 0);
}

#[test]
fn normalisation_keeps_accents_and_case() {
    assert_eq!(
        normalize("  L\u{2019}e\u{301}te\u{301}\u{a0} Été "),
        "L'été Été"
    );
}

#[test]
fn cer_and_wer_on_french() {
    assert_eq!(
        cer("été", "ete"),
        Tally {
            errors: 2,
            reference: 3
        }
    );
    assert_eq!(
        wer("il fait beau", "il fait bon"),
        Tally {
            errors: 1,
            reference: 3
        }
    );
    assert_eq!(cer("", "").rate(), 0.0);
    assert_eq!(cer("", "x").rate(), 1.0);
}
