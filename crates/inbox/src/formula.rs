//! Maths readings for the page: presentation MathML, written by the same
//! code as the site's prompt pages (`crates/math`, `LabelGraph::mathml`, used
//! by `inkrec math-prompts`), the LaTeX as written, and the canonical tokens.
//!
//! References use the LaTeX of the prompt list (`\int_{1}^{e} \frac{1}{t}\,dt = 1`);
//! other readings (models, the Evaluate page) only have canonical tokens,
//! shown compacted. MathML is null when the LaTeX does not parse: the page
//! then shows the code.
use inkcommons_eval::math_prompts;
use inkcommons_math::LabelGraph;
use serde_json::{json, Value};

/// MathML of canonical LaTeX, if it parses into vocabulary v1.
pub fn mathml(canonical: &str) -> Option<String> {
    LabelGraph::from_latex(canonical)
        .ok()
        .and_then(|g| g.mathml().ok())
}

/// Canonical tokens (`x ^ { 2 } - 5 x`) as compact LaTeX (`x^{2} - 5x`):
/// spaces only around relations and binary operators, and after a command
/// followed by a letter.
pub fn compact(tokens: &str) -> String {
    const SPACED: [&str; 16] = [
        "=",
        "+",
        "-",
        "<",
        ">",
        "\\leq",
        "\\geq",
        "\\neq",
        "\\leqslant",
        "\\geqslant",
        "\\times",
        "\\div",
        "\\pm",
        "\\approx",
        "\\to",
        "\\cdot",
    ];
    let mut out = String::new();
    let mut previous: Option<&str> = None;
    // The previous token was an operator written with spaces around it.
    let mut after_binary = false;
    for token in tokens.split_whitespace() {
        let operator = SPACED.contains(&token);
        // A sign at the start, after an opening bracket or after another
        // operator stays unary: `-3`, `{-1}`, `= -2`.
        let binary = operator
            && !matches!(previous, None | Some("{") | Some("(") | Some("["))
            && !previous.is_some_and(|p| SPACED.contains(&p));
        let after_command = previous.is_some_and(|p| {
            p.len() > 1 && p.starts_with('\\') && p[1..].chars().all(|c| c.is_ascii_alphabetic())
        }) && token.starts_with(|c: char| c.is_ascii_alphanumeric());
        if !out.is_empty()
            && (binary
                || after_binary
                || (operator && !binary && previous.is_some_and(|p| SPACED.contains(&p)))
                || after_command)
        {
            out.push(' ');
        }
        out.push_str(token);
        after_binary = binary;
        previous = Some(token);
    }
    out
}

/// The view of one maths reading: `latex` as written (or compacted),
/// `tokens` (canonical), `mathml` (or null).
pub fn view(canonical: &str, written: Option<&str>) -> Value {
    json!({
        "latex": written.map(String::from).unwrap_or_else(|| compact(canonical)),
        "tokens": canonical,
        "mathml": mathml(canonical),
    })
}

/// The LaTeX of a prompt as written in its list, from the manifest's
/// `prompts` (list identifier and version) and the sample's prompt id.
pub fn written(prompts: &Value, prompt: &str) -> Option<String> {
    let list = prompts["list"].as_str()?;
    let version = prompts["version"].as_u64()? as u32;
    let text = math_prompts::source_in(list, version)?;
    let parsed = math_prompts::parse(text).ok()?;
    parsed.get(prompt).map(|p| p.latex.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_latex_becomes_mathml() {
        let m = mathml("\\frac { 1 } { t }").unwrap();
        assert!(m.starts_with("<math") && m.contains("<mfrac"));
        assert!(mathml("\\frac { 1").is_none());
        let v = view("x ^ { 2 }", None);
        assert_eq!(v["latex"], "x^{2}");
        assert_eq!(v["tokens"], "x ^ { 2 }");
        assert!(v["mathml"].as_str().unwrap().contains("<msup"));
        assert!(view("\\frac {", None)["mathml"].is_null());
    }

    #[test]
    fn compact_keeps_latex_readable() {
        assert_eq!(compact("x ^ { 2 } - 5 x + 6 = 0"), "x^{2} - 5x + 6 = 0");
        assert_eq!(compact("\\int f ( x ) d x"), "\\int f(x)dx");
        assert_eq!(compact("- 3 x = \\pi"), "-3x = \\pi");
        assert_eq!(compact("\\sin x"), "\\sin x");
        assert_eq!(compact("y = - 2 x"), "y = -2x");
    }

    #[test]
    fn references_use_the_list_latex() {
        let prompts = json!({"list": "inkcommons-math-prompts", "version": 1});
        let w = written(&prompts, "m04").unwrap();
        assert!(!w.contains(" ^ "), "{w}");
        assert!(written(&prompts, "zz99").is_none());
        assert!(written(&json!({"list": "other", "version": 1}), "m04").is_none());
    }
}
