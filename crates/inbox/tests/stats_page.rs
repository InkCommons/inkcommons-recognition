//! The style statistics script (`assets/stats.js`): both languages carry the
//! same strings, and the script stays self-contained (no outbound request, no
//! external library).

use std::collections::BTreeSet;

const STATS: &str = include_str!("../assets/stats.js");
const PAGE: &str = include_str!("../assets/index.html");

/// The keys of the `Object.assign(strings.<lang>, { … });` block.
fn keys(lang: &str) -> BTreeSet<String> {
    let head = format!("Object.assign(strings.{lang}, {{");
    let start = STATS
        .find(&head)
        .unwrap_or_else(|| panic!("no {lang} block"))
        + head.len();
    let end = start + STATS[start..].find("\n});").unwrap();
    let block = &STATS[start..end];
    let mut out = BTreeSet::new();
    let mut rest = block;
    // Each entry is `key: '…'` or `'key': '…'`, separated by commas.
    while let Some(colon) = rest.find(": '") {
        let before = rest[..colon].trim_end();
        let key = before
            .rsplit([',', '\n', '{'])
            .next()
            .unwrap()
            .trim()
            .trim_matches('\'');
        out.insert(key.to_string());
        // Skip the value: the next unescaped quote after `: '`.
        let value = colon + 3;
        let close = rest[value..].find('\'').unwrap();
        rest = &rest[value + close + 1..];
    }
    out
}

#[test]
fn english_and_french_strings_match() {
    let (en, fr) = (keys("en"), keys("fr"));
    assert!(en.len() > 60, "{}", en.len());
    assert_eq!(en, fr);
}

#[test]
fn the_script_is_loaded_after_the_page_script_and_stays_offline() {
    let app = PAGE.find(r#"<script src="app.js">"#).unwrap();
    let stats = PAGE.find(r#"<script src="stats.js">"#).unwrap();
    assert!(app < stats);
    for banned in [
        "fetch(",
        "http://",
        "https://",
        "import ",
        "XMLHttpRequest",
        "innerHTML",
    ] {
        assert!(!STATS.contains(banned), "{banned}");
    }
}
