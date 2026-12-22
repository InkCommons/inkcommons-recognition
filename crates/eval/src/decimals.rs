//! Decimal separators in the page language (docs/data/math-capture.md,
//! docs/data/contribution-protocol.md). Prompt lists store one canonical
//! form; the capture pages show decimals in the writer's page language (`fr`:
//! decimal comma, `en`: decimal point) and export exactly what they showed,
//! with the page language per sample (`lang`). Validators accept both forms
//! and change nothing; scoring adds a separator-insensitive view.
use inkcommons_math::{LabelGraph, Relation, Symbol, SymbolClass};

/// Page languages a sample may record in `lang`.
pub const LANGS: [&str; 2] = ["fr", "en"];

fn digit(token: &str) -> bool {
    token.len() == 1 && token.as_bytes()[0].is_ascii_digit()
}

/// The French display form of a canonical LaTeX token sequence: every `.`
/// token between two digit tokens becomes `,`, the canonical form of the
/// decimal comma `{,}` (`latex::normalize("0{,}001")` is `0 , 0 0 1`).
/// Nothing else changes.
pub fn french_latex(canonical: &str) -> String {
    let tokens: Vec<&str> = canonical.split(' ').collect();
    (0..tokens.len())
        .map(|i| {
            let between =
                i > 0 && i + 1 < tokens.len() && digit(tokens[i - 1]) && digit(tokens[i + 1]);
            if tokens[i] == "." && between {
                ","
            } else {
                tokens[i]
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Check the LaTeX a maths sample records against its prompt's canonical
/// LaTeX and the sample's optional page language: `en` needs the prompt form,
/// `fr` the French form ([`french_latex`]), and without `lang` either is
/// accepted. The two are the same when the prompt has no decimal.
pub fn check_math_latex(latex: &str, canonical: &str, lang: Option<&str>) -> Result<(), String> {
    let french = french_latex(canonical);
    let ok = match lang {
        Some("en") => latex == canonical,
        Some("fr") => latex == french,
        None => latex == canonical || latex == french,
        Some(_) => return Err("lang must be fr or en".into()),
    };
    if ok {
        Ok(())
    } else if lang.is_some() && (latex == canonical || latex == french) {
        Err(format!(
            "LaTeX does not use the decimal separator of lang {:?}",
            lang.unwrap_or_default()
        ))
    } else {
        Err("LaTeX differs from the prompt list".into())
    }
}

/// The optional per-sample `lang` of a capture manifest: absent, "fr" or "en".
pub fn lang(sample: &serde_json::Value) -> Result<Option<&str>, String> {
    match sample.get("lang") {
        None => Ok(None),
        Some(v) => v
            .as_str()
            .filter(|l| LANGS.contains(l))
            .map(Some)
            .ok_or_else(|| "lang must be fr or en".to_string()),
    }
}

/// The optional per-sample `model_shown` of a maths capture manifest:
/// absent or a boolean.
pub fn model_shown(sample: &serde_json::Value) -> Result<Option<bool>, String> {
    match sample.get("model_shown") {
        None => Ok(None),
        Some(v) => v
            .as_bool()
            .map(Some)
            .ok_or_else(|| "model_shown must be a boolean".to_string()),
    }
}

/// Fold decimal separators in a text: a comma, a point or the LaTeX decimal
/// comma `{,}` between two ASCII digits becomes `.`. Used only for the
/// separator-insensitive score, never on stored data.
pub fn fold_text(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        let after_digit = i > 0 && chars[i - 1].is_ascii_digit();
        let before = |at: usize| chars.get(at).is_some_and(char::is_ascii_digit);
        if after_digit && matches!(chars[i], ',' | '.') && before(i + 1) {
            out.push('.');
            i += 1;
        } else if after_digit && chars[i..].starts_with(&['{', ',', '}']) && before(i + 3) {
            out.push('.');
            i += 3;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

/// Whether a text prompt as shown by a page is the stored prompt in a page
/// convention: equal, or equal once decimal separators between digits are
/// folded ([`fold_text`]) and a narrow no-break space (U+202F) between digits
/// is read as the stored space. Only prompts of language `und` may be shown
/// in either convention; the caller decides that.
pub fn shown_as(shown: &str, stored: &str) -> bool {
    let key = |text: &str| {
        let chars: Vec<char> = fold_text(text).chars().collect();
        (0..chars.len())
            .map(|i| {
                let between = i > 0
                    && chars[i - 1].is_ascii_digit()
                    && chars.get(i + 1).is_some_and(char::is_ascii_digit);
                if chars[i] == '\u{202f}' && between {
                    ' '
                } else {
                    chars[i]
                }
            })
            .collect::<String>()
    };
    shown == stored || key(shown) == key(stored)
}

/// Fold decimal separators in a label graph: a `,` symbol whose left
/// neighbour (by a Right relation) and right neighbour are digits becomes
/// `.`. Strokes and relations are kept. Used only for the
/// separator-insensitive score.
pub fn fold_graph(graph: &LabelGraph) -> LabelGraph {
    let comma = Symbol::from_latex(",").expect("in the vocabulary");
    let point = Symbol::from_latex(".").expect("in the vocabulary");
    let is_digit = |i: usize| graph.symbols[i].symbol.class() == SymbolClass::Digit;
    let mut folded = graph.clone();
    for (i, s) in graph.symbols.iter().enumerate() {
        if s.symbol != comma {
            continue;
        }
        let right = |e: &&inkcommons_math::Edge| e.relation == Relation::Right;
        let left_digit = graph
            .edges
            .iter()
            .filter(right)
            .any(|e| e.child == i && e.parent < graph.symbols.len() && is_digit(e.parent));
        let right_digit = graph
            .edges
            .iter()
            .filter(right)
            .any(|e| e.parent == i && e.child < graph.symbols.len() && is_digit(e.child));
        if left_digit && right_digit {
            folded.symbols[i].symbol = point;
        }
    }
    folded
}

#[cfg(test)]
mod tests {
    use super::*;
    use inkcommons_math::latex;
    use serde_json::json;

    #[test]
    fn the_french_form_is_the_canonical_decimal_comma() {
        // The canonical form of the LaTeX decimal comma: braces are not kept.
        assert_eq!(latex::normalize("0{,}001").unwrap(), "0 , 0 0 1");
        let prompt = latex::normalize("10^{-3} = 0.001").unwrap();
        assert_eq!(prompt, "1 0 ^ { - 3 } = 0 . 0 0 1");
        let french = french_latex(&prompt);
        assert_eq!(french, "1 0 ^ { - 3 } = 0 , 0 0 1");
        assert_eq!(latex::normalize("10^{-3} = 0{,}001").unwrap(), french);
        assert_eq!(
            french_latex(r"g \approx 9 . 8 1 m / s ^ { 2 }"),
            r"g \approx 9 , 8 1 m / s ^ { 2 }"
        );
        // Only a point between two digits: not a point after a letter or at the end.
        for same in ["x . 1", "1 .", ". 5", "1 , 2", r"\frac { 1 } { 2 } . 5"] {
            assert_eq!(french_latex(same), same);
        }
    }

    #[test]
    fn maths_latex_follows_lang_and_accepts_both_without_it() {
        let prompt = "4 ^ { - 1 } = 0 . 2 5";
        let french = "4 ^ { - 1 } = 0 , 2 5";
        assert!(check_math_latex(prompt, prompt, None).is_ok());
        assert!(check_math_latex(french, prompt, None).is_ok());
        assert!(check_math_latex(prompt, prompt, Some("en")).is_ok());
        assert!(check_math_latex(french, prompt, Some("fr")).is_ok());
        let err = check_math_latex(prompt, prompt, Some("fr")).unwrap_err();
        assert!(err.contains("decimal separator"), "{err}");
        let err = check_math_latex(french, prompt, Some("en")).unwrap_err();
        assert!(err.contains("decimal separator"), "{err}");
        // Not canonical, or another formula: refused whatever the language.
        for bad in ["4 ^ { - 1 } = 0 { , } 2 5", "4 ^ { - 1 } = 0 2 5", ""] {
            for lang in [None, Some("fr"), Some("en")] {
                let err = check_math_latex(bad, prompt, lang).unwrap_err();
                assert!(err.contains("differs from the prompt list"), "{bad}: {err}");
            }
        }
        assert!(check_math_latex(prompt, prompt, Some("de")).is_err());
        // Without decimals the two forms are one.
        assert!(check_math_latex("1 , 2", "1 , 2", Some("fr")).is_ok());
        assert!(check_math_latex("1 , 2", "1 , 2", Some("en")).is_ok());
    }

    #[test]
    fn lang_and_model_shown_are_optional_and_typed() {
        assert_eq!(lang(&json!({})).unwrap(), None);
        assert_eq!(lang(&json!({"lang": "fr"})).unwrap(), Some("fr"));
        assert_eq!(lang(&json!({"lang": "en"})).unwrap(), Some("en"));
        for bad in [json!("FR"), json!("und"), json!(""), json!(null), json!(1)] {
            assert!(lang(&json!({ "lang": bad })).is_err(), "{bad}");
        }
        assert_eq!(model_shown(&json!({})).unwrap(), None);
        assert_eq!(
            model_shown(&json!({"model_shown": true})).unwrap(),
            Some(true)
        );
        assert_eq!(
            model_shown(&json!({"model_shown": false})).unwrap(),
            Some(false)
        );
        for bad in [json!("true"), json!(1), json!(null)] {
            assert!(
                model_shown(&json!({ "model_shown": bad })).is_err(),
                "{bad}"
            );
        }
    }

    #[test]
    fn separators_between_digits_fold_to_one_symbol() {
        assert_eq!(fold_text("3,14"), fold_text("3.14"));
        assert_eq!(fold_text("3,14"), "3.14");
        assert_eq!(fold_text("0{,}25"), "0.25");
        assert_eq!(fold_text("-0,5 %"), "-0.5 %");
        assert_eq!(fold_text("12,50 €"), "12.50 €");
        // Not between digits: kept.
        for same in ["a, b.", "3, 14", "3 ,14", "x{,}1", ",5", "5,"] {
            assert_eq!(fold_text(same), same);
        }
        let fold = |s: &str| {
            fold_graph(&LabelGraph::from_latex(s).unwrap())
                .canonical_latex()
                .unwrap()
        };
        assert_eq!(fold("0{,}25"), "0 . 2 5");
        assert_eq!(fold("0.25"), "0 . 2 5");
        assert_eq!(fold("f(x, y)"), "f ( x , y )");
        assert_eq!(fold("1, x"), "1 , x");
    }

    #[test]
    fn shown_prompts_may_use_either_decimal_separator() {
        assert!(shown_as("3,14", "3,14"));
        assert!(shown_as("3.14", "3,14"));
        assert!(shown_as("-273,15", "-273.15"));
        assert!(shown_as("1\u{202f}000", "1 000"));
        assert!(shown_as("1 000", "1 000"));
        for (shown, stored) in [
            ("3,15", "3,14"),
            ("3 14", "3,14"),
            ("1\u{202f}000", "1000"),
            ("a\u{202f}b", "a b"),
        ] {
            assert!(!shown_as(shown, stored), "{shown} {stored}");
        }
    }
}
