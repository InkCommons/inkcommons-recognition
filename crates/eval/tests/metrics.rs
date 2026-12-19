use inkcommons_eval::metrics::Variant::{Lenient, Strict};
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

fn check_normalization(input: &str, strict: &str, lenient: &str) {
    assert_eq!(Strict.normalize(input), strict);
    assert_eq!(Lenient.normalize(input), lenient);
}

#[test]
fn nfc_equates_decomposed_and_precomposed_accents() {
    check_normalization("e\u{301}te\u{301} café", "été café", "ete cafe");
    assert_eq!(Strict.score("café", "cafe\u{301}").0.errors, 0);
}

#[test]
fn accents_and_case_are_significant_only_in_strict_scoring() {
    check_normalization(
        "ÇA coûte Noël déjà",
        "ÇA coûte Noël déjà",
        "ca coute noel deja",
    );
    check_normalization("London UK", "London UK", "london uk");
    assert_eq!(Strict.score("Hello", "hello").1.errors, 1);
    assert_eq!(Lenient.score("ete", "ÉTÉ").1.errors, 0);
}

#[test]
fn apostrophes_keep_elisions_and_contractions_in_one_word() {
    for apostrophe in ['\'', '‘', '’', 'ʼ'] {
        let input = format!("l{apostrophe}été don{apostrophe}t");
        check_normalization(&input, "l'été don't", "lete dont");
        assert_eq!(Strict.score(&input, "l'été don't").1.reference, 2);
    }
    assert_eq!(Lenient.score("don't", "don t").1.errors, 2);
}

#[test]
fn french_and_english_double_quotes_share_one_spelling() {
    check_normalization("«oui» “yes”", r#""oui" "yes""#, "oui yes");
}

#[test]
fn both_ligatures_expand_only_in_lenient_scoring() {
    check_normalization("Œuf cœur Æsir æ", "Œuf cœur Æsir æ", "oeuf coeur aesir ae");
    assert_eq!(Strict.score("œ", "oe").0.reference, 1);
    assert_eq!(Lenient.score("œ", "oe").0.reference, 2);
    assert_eq!(Lenient.score("encyclopædia", "encyclopedia").0.errors, 1);
}

#[test]
fn punctuation_separates_words_but_symbols_and_digits_survive() {
    let text = "«Jean-Paul», hello…world! — 2+3 €";
    check_normalization(
        text,
        "\"Jean-Paul\", hello…world! — 2+3 €",
        "jean paul hello world 2+3 €",
    );
    assert_eq!(Strict.score("hello,world!", "hello world").1.reference, 1);
    assert_eq!(Lenient.score("hello,world!", "hello world").1.reference, 2);
}

#[test]
fn whitespace_is_trimmed_and_collapsed_in_both_variants() {
    check_normalization(
        "\t  a\u{a0}b\u{202f}c\u{2009}d\r\n e  ",
        "a b c d e",
        "a b c d e",
    );
    for variant in [Strict, Lenient] {
        let (chars, words) = variant.score("é  a", "éa");
        assert_eq!(chars.reference, 3);
        assert_eq!(chars.errors, 1);
        assert_eq!(words.reference, 2);
    }
}

#[test]
fn empty_normalized_references_still_contribute_insertions() {
    let (mut chars, words) = Lenient.score("?!", "two words");
    assert_eq!(chars.reference, 0);
    assert_eq!(chars.rate(), 1.0);
    assert_eq!(words.errors, 2);
    assert_eq!(Lenient.score("!", "?").1.rate(), 0.0);
    chars.add(Lenient.score("a", "a").0);
    assert_eq!(chars.rate(), 9.0);
}

#[test]
fn the_separator_variant_folds_decimal_separators_only() {
    use inkcommons_eval::metrics::Variant::Separator;
    let (chars, words) = Separator.score("3,14", "3.14");
    assert_eq!((chars.errors, words.errors), (0, 0));
    let (chars, _) = Strict.score("3,14", "3.14");
    assert_eq!(chars.errors, 1);
    let (chars, _) = Separator.score("0{,}25", "0.25");
    assert_eq!(chars.errors, 0);
    // Other punctuation and case are kept, as in the strict variant.
    let (chars, _) = Separator.score("a, b", "a. b");
    assert_eq!(chars.errors, 1);
    let (chars, _) = Separator.score("Été", "été");
    assert_eq!(chars.errors, 1);
    // A narrow no-break space is already whitespace for the strict variant.
    assert_eq!(Strict.score("1\u{202f}000", "1 000").0.errors, 0);
}
