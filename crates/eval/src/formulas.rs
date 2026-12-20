//! Formula text corpora for the LaTeX prior (M8.11f, ADR 0022 section 3).
//!
//! Extraction finds formula candidates in source text (TeX delimiters,
//! wikitext `<math>` tags, presentation MathML). The corpus step keeps the
//! candidates that the LaTeX subset v1 reads, writes them in canonical form
//! (`inkcommons_math::latex::normalize`), removes duplicates and drops every
//! formula whose canonical form is in a held-out prompt list.

use std::collections::{BTreeMap, BTreeSet};

/// Formula candidates between TeX maths delimiters: `$...$`, `$$...$$`,
/// `\(...\)`, `\[...\]` and the `equation`, `equation*`, `displaymath` and
/// `math` environments. Escaped dollars (`\$`) are text.
pub fn tex_candidates(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let b = text.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let rest = &text[i..];
        let found = if rest.starts_with("\\$") {
            i += 2;
            continue;
        } else if rest.starts_with("$$") {
            close(text, i + 2, "$$")
        } else if rest.starts_with('$') {
            close(text, i + 1, "$")
        } else if rest.starts_with("\\(") {
            close(text, i + 2, "\\)")
        } else if rest.starts_with("\\[") {
            close(text, i + 2, "\\]")
        } else if let Some(env) = ["equation*", "equation", "displaymath", "math"]
            .into_iter()
            .find(|e| rest.starts_with(&format!("\\begin{{{e}}}")))
        {
            let start = i + format!("\\begin{{{env}}}").len();
            close(text, start, &format!("\\end{{{env}}}"))
        } else {
            None
        };
        match found {
            Some((body, next)) => {
                out.push(body.to_string());
                i = next;
            }
            None => i += rest.chars().next().map_or(1, char::len_utf8),
        }
    }
    out
}

/// The text from `start` to the closing delimiter, and the index after it.
/// A single `$` does not close at `$$`, and `\$` never closes.
fn close<'a>(text: &'a str, start: usize, delimiter: &str) -> Option<(&'a str, usize)> {
    let mut j = start;
    while j < text.len() {
        let rest = &text[j..];
        if rest.starts_with("\\$") {
            j += 2;
            continue;
        }
        if rest.starts_with(delimiter) && !(delimiter == "$" && rest.starts_with("$$")) {
            return Some((&text[start..j], j + delimiter.len()));
        }
        j += rest.chars().next().map_or(1, char::len_utf8);
    }
    None
}

/// Formula candidates of a rendered HTML post: code blocks are removed,
/// candidates that still hold an HTML tag are dropped (markup inside the
/// formula changed it), and entities are decoded.
pub fn html_candidates(html: &str) -> Vec<String> {
    let mut text = String::with_capacity(html.len());
    let mut rest = html;
    loop {
        let next = ["<pre", "<code"]
            .iter()
            .filter_map(|tag| rest.find(tag).map(|i| (i, *tag)))
            .min();
        let Some((start, tag)) = next else {
            text.push_str(rest);
            break;
        };
        text.push_str(&rest[..start]);
        text.push(' ');
        let close = if tag == "<pre" { "</pre>" } else { "</code>" };
        match rest[start..].find(close) {
            Some(end) => rest = &rest[start + end + close.len()..],
            None => break,
        }
    }
    tex_candidates(&text)
        .into_iter()
        .filter(|c| {
            !c.as_bytes()
                .windows(2)
                .any(|w| w[0] == b'<' && (w[1].is_ascii_alphabetic() || w[1] == b'/'))
        })
        .map(|c| decode_entities(&c))
        .collect()
}

/// Formula candidates of wikitext: the bodies of `<math>` and
/// `<math display=...>` tags. HTML entities in the body are decoded.
pub fn wikitext_candidates(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(open) = rest.find("<math") {
        let after = &rest[open + 5..];
        // `<math>` or `<math ...>`, not `<mathematics>`.
        if !after.starts_with('>') && !after.starts_with(' ') {
            rest = after;
            continue;
        }
        let Some(gt) = after.find('>') else { break };
        if after[..gt].ends_with('/') {
            rest = &after[gt + 1..];
            continue;
        }
        let body = &after[gt + 1..];
        let Some(end) = body.find("</math>") else {
            break;
        };
        out.push(decode_entities(&body[..end]));
        rest = &body[end + 7..];
    }
    out
}

/// Decode the HTML entities that occur in wikitext and in dump attributes.
pub fn decode_entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let tail = &rest[amp..];
        let entity = tail.find(';').filter(|&k| k <= 10).map(|k| &tail[..=k]);
        let decoded = entity.and_then(|e| match e {
            "&lt;" => Some('<'),
            "&gt;" => Some('>'),
            "&amp;" => Some('&'),
            "&quot;" => Some('"'),
            "&apos;" | "&#39;" => Some('\''),
            "&nbsp;" | "&#160;" => Some(' '),
            _ => e
                .strip_prefix("&#x")
                .and_then(|h| u32::from_str_radix(h.trim_end_matches(';'), 16).ok())
                .or_else(|| {
                    e.strip_prefix("&#")
                        .and_then(|d| d.trim_end_matches(';').parse().ok())
                })
                .and_then(char::from_u32),
        });
        match (entity, decoded) {
            (Some(e), Some(c)) => {
                out.push(c);
                rest = &tail[e.len()..];
            }
            _ => {
                out.push('&');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Presentation MathML to LaTeX, for the elements the subset can hold:
/// `mi`, `mn`, `mo`, `mrow`, `mfrac`, `msup`, `msub`, `msubsup`, `msqrt`,
/// `mfenced`, `mstyle`, `mpadded` and `semantics` (first child). Anything
/// else (tables, text, roots of other degrees) returns `None`.
pub fn mathml_to_latex(node: roxmltree::Node) -> Option<String> {
    let kids: Vec<_> = node.children().filter(|n| n.is_element()).collect();
    let all = |kids: &[roxmltree::Node]| -> Option<String> {
        let parts: Option<Vec<String>> = kids.iter().map(|k| mathml_to_latex(*k)).collect();
        Some(parts?.join(" "))
    };
    let group = |n: roxmltree::Node| mathml_to_latex(n).map(|s| format!("{{{s}}}"));
    match node.tag_name().name() {
        "math" | "mrow" | "mstyle" | "mpadded" => all(&kids),
        "semantics" => kids.first().and_then(|k| mathml_to_latex(*k)),
        "mi" | "mn" | "mo" => {
            let text = node.text().unwrap_or("").trim();
            if text.is_empty() {
                return Some(String::new());
            }
            let mut out = String::new();
            for c in text.chars() {
                match inkcommons_math::Symbol::from_char(c) {
                    Some(s) if !c.is_ascii() => {
                        out.push_str(s.latex());
                        out.push(' ');
                    }
                    _ if c.is_ascii() => out.push(c),
                    _ => match c {
                        '\u{2212}' => out.push('-'),
                        '\u{2009}' | '\u{00A0}' | '\u{2061}' | '\u{2062}' | '\u{2063}' => {}
                        _ => return None,
                    },
                }
            }
            // Function names written as one identifier.
            if node.tag_name().name() == "mi"
                && ["sin", "cos", "tan", "log", "ln", "exp", "lim"].contains(&text)
            {
                return Some(format!("\\{text} "));
            }
            Some(out)
        }
        "mfrac" if kids.len() == 2 => Some(format!("\\frac{}{}", group(kids[0])?, group(kids[1])?)),
        "msup" if kids.len() == 2 => Some(format!(
            "{{{}}}^{}",
            mathml_to_latex(kids[0])?,
            group(kids[1])?
        )),
        "msub" if kids.len() == 2 => Some(format!(
            "{{{}}}_{}",
            mathml_to_latex(kids[0])?,
            group(kids[1])?
        )),
        "msubsup" if kids.len() == 3 => Some(format!(
            "{{{}}}_{}^{}",
            mathml_to_latex(kids[0])?,
            group(kids[1])?,
            group(kids[2])?
        )),
        "msqrt" => Some(format!("\\sqrt{{{}}}", all(&kids)?)),
        "mfenced" => {
            let open = node.attribute("open").unwrap_or("(");
            let close = node.attribute("close").unwrap_or(")");
            Some(format!("{open} {} {close}", all(&kids)?))
        }
        _ => None,
    }
}

/// Formula candidates of a document holding MathML (`m:math` or `math`).
pub fn mathml_candidates(xml: &str) -> Vec<String> {
    let Ok(doc) = roxmltree::Document::parse(xml) else {
        return Vec::new();
    };
    doc.descendants()
        .filter(|n| n.is_element() && n.tag_name().name() == "math")
        .filter_map(mathml_to_latex)
        .collect()
}

/// Canonical form of a candidate in the LaTeX subset v1, or `None`.
/// Trailing sentence punctuation and slanted inequality forms are accepted.
pub fn canonical(candidate: &str) -> Option<String> {
    let mut s = candidate
        .replace("\\leqslant", "\\leq")
        .replace("\\geqslant", "\\geq")
        .replace("\\dots", "")
        .replace('\n', " ");
    let trimmed = s.trim().trim_end_matches(['.', ',', ';', ' ']).to_string();
    s = trimmed;
    if s.is_empty() || s.len() > 400 {
        return None;
    }
    inkcommons_math::latex::normalize(&s).ok()
}

/// Canonical forms of every `latex = "..."` prompt of a prompt list.
pub fn held_out_forms(list: &str) -> Result<BTreeSet<String>, String> {
    let value: toml::Value = toml::from_str(list).map_err(|e| e.to_string())?;
    let prompts = value
        .get("prompt")
        .and_then(|p| p.as_array())
        .ok_or("no [[prompt]] table")?;
    let mut out = BTreeSet::new();
    for p in prompts {
        if let Some(latex) = p.get("latex").and_then(|l| l.as_str()) {
            let form = inkcommons_math::latex::normalize(latex)
                .map_err(|e| format!("prompt {latex:?}: {e}"))?;
            out.insert(form);
        }
    }
    Ok(out)
}

/// Result of the corpus step.
#[derive(Debug, Default)]
pub struct Corpus {
    /// Canonical forms, sorted, each once.
    pub forms: BTreeSet<String>,
    pub candidates: usize,
    pub outside_subset: usize,
    pub held_out: usize,
    /// Distinct held-out forms that were found and dropped.
    pub held_out_forms: BTreeMap<String, usize>,
    /// Every kept form in input order, repeats included (model samples);
    /// empty unless asked for.
    pub kept: Vec<String>,
}

/// Canonicalise candidates, drop duplicates and held-out forms.
pub fn corpus<S: AsRef<str>>(
    candidates: impl IntoIterator<Item = S>,
    held_out: &BTreeSet<String>,
    repeats: bool,
) -> Corpus {
    let mut c = Corpus::default();
    for candidate in candidates {
        c.candidates += 1;
        match canonical(candidate.as_ref()) {
            None => c.outside_subset += 1,
            Some(form) if held_out.contains(&form) => {
                c.held_out += 1;
                *c.held_out_forms.entry(form).or_insert(0) += 1;
            }
            Some(form) => {
                if repeats {
                    c.kept.push(form.clone());
                }
                c.forms.insert(form);
            }
        }
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn html_posts_drop_code_and_markup_and_decode_entities() {
        let body = "<p>Let $a &lt; b$ and $x<em>1</em>$.</p><pre><code>$cost = 3$</code></pre>\
                    <p>Also <code>$y$</code> and $$\\frac{1}{2}$$</p>";
        assert_eq!(html_candidates(body), ["a < b", "\\frac{1}{2}"]);
    }

    #[test]
    fn tex_delimiters_are_found_and_escaped_dollars_skipped() {
        let text = "Cost \\$5. Solve $2x+3=7$ and $$x^2=4.$$ Then \\(y=1\\), \\[z\\] \
                    \\begin{equation}a+b\\end{equation} $unclosed";
        assert_eq!(
            tex_candidates(text),
            ["2x+3=7", "x^2=4.", "y=1", "z", "a+b"]
        );
    }

    #[test]
    fn wikitext_math_tags_and_entities() {
        let text = "a <math>x &lt; 2</math> b <math display=\"block\">\\frac{1}{2}</math> \
                    <mathematics> <math/> <math>y</math>";
        assert_eq!(wikitext_candidates(text), ["x < 2", "\\frac{1}{2}", "y"]);
        assert_eq!(decode_entities("&#x3C;&#60;&amp;&foo;"), "<<&&foo;");
    }

    #[test]
    fn mathml_reads_the_subset() {
        let xml = r#"<p xmlns:m="http://www.w3.org/1998/Math/MathML"><m:math><m:mrow>
            <m:msup><m:mi>x</m:mi><m:mn>2</m:mn></m:msup><m:mo>&#x2212;</m:mo>
            <m:mfrac><m:mn>1</m:mn><m:mn>2</m:mn></m:mfrac><m:mo>&#x2264;</m:mo>
            <m:msqrt><m:mn>3</m:mn></m:msqrt></m:mrow></m:math>
            <m:math><m:mtable/></m:math></p>"#;
        let found = mathml_candidates(xml);
        assert_eq!(found.len(), 1);
        assert_eq!(
            canonical(&found[0]).unwrap(),
            canonical("x^2 - \\frac{1}{2} \\leq \\sqrt{3}").unwrap()
        );
    }

    #[test]
    fn corpus_keeps_the_subset_and_drops_held_out_forms() {
        let held = held_out_forms("[[prompt]]\nid = \"a\"\nlatex = \"2x + 3 = 7\"\n").unwrap();
        let c = corpus(
            [
                "2x+3=7",
                "x^2 = 4.",
                "x^{2}=4",
                "\\mathbb{R}",
                "\\begin{array}a\\end{array}",
            ],
            &held,
            true,
        );
        assert_eq!(c.candidates, 5);
        assert_eq!(c.held_out, 1);
        assert_eq!(c.outside_subset, 2);
        assert_eq!(c.forms.len(), 1);
        assert!(c.forms.contains(&canonical("x^2=4").unwrap()));
        assert_eq!(c.kept.len(), 2);
        assert!(corpus(["x^2=4"], &held, false).kept.is_empty());
    }
}
