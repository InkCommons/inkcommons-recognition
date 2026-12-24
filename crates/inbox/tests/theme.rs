//! The page's colours: every colour is a CSS variable of the light and the dark
//! theme, every foreground/background pair meets WCAG AA in both themes, and
//! no colour is written anywhere else (in particular not on the ink, which is
//! drawn in `currentColor`).

use std::collections::BTreeMap;

const STYLE: &str = include_str!("../assets/app.css");
const SCRIPT: &str = include_str!("../assets/app.js");
const STATS: &str = include_str!("../assets/stats.js");
const PAGE: &str = include_str!("../assets/index.html");

const LIGHT: &str = ":root, :root[data-theme=light] {";
const DARK: &str = ":root[data-theme=dark] {";

/// The `--name: value;` declarations of the block that starts with `head`.
fn block(head: &str) -> BTreeMap<String, String> {
    let start = STYLE
        .find(head)
        .unwrap_or_else(|| panic!("no block {head}"))
        + head.len();
    let end = start + STYLE[start..].find('}').unwrap();
    STYLE[start..end]
        .split(';')
        .filter_map(|d| d.trim().strip_prefix("--"))
        .map(|d| {
            let (k, v) = d.split_once(':').unwrap();
            (k.trim().to_string(), v.trim().to_string())
        })
        .collect()
}

/// The CSS outside the two variable blocks, without comments.
fn rules() -> String {
    let mut rest = STYLE.to_string();
    while let Some(start) = rest.find("/*") {
        let end = start + rest[start..].find("*/").unwrap() + 2;
        rest.replace_range(start..end, "");
    }
    for head in [LIGHT, DARK] {
        let start = rest.find(head).unwrap();
        let end = start + rest[start..].find('}').unwrap() + 1;
        rest.replace_range(start..end, "");
    }
    rest
}

fn rgb(hex: &str) -> [f64; 3] {
    let h = hex
        .strip_prefix('#')
        .unwrap_or_else(|| panic!("not a hex colour: {hex}"));
    assert_eq!(h.len(), 6, "use #rrggbb: {hex}");
    let c = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).unwrap() as f64 / 255.0;
    [c(0), c(2), c(4)]
}

fn luminance(hex: &str) -> f64 {
    let lin = |c: f64| {
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let [r, g, b] = rgb(hex);
    0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b)
}

fn contrast(a: &str, b: &str) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// Foreground, background and the minimum ratio: 4.5 for text, 3 for strokes,
/// borders and other graphics.
const PAIRS: &[(&str, &str, f64)] = &[
    ("ink", "ink-surface", 4.5),
    ("fg", "bg", 4.5),
    ("fg", "surface", 4.5),
    ("muted", "bg", 4.5),
    ("muted", "surface", 4.5),
    ("link", "bg", 4.5),
    ("link", "surface", 4.5),
    ("ok", "bg", 4.5),
    ("ok", "surface", 4.5),
    ("error", "bg", 4.5),
    ("error", "surface", 4.5),
    ("warn", "bg", 4.5),
    ("warn", "surface", 4.5),
    ("fg", "mark-bg", 4.5),
    ("fg", "mark-accent-bg", 4.5),
    ("mark-del", "mark-bg", 4.5),
    ("mark-del", "surface", 4.5),
    ("input-fg", "input-bg", 4.5),
    ("button-fg", "button-bg", 4.5),
    ("disabled-fg", "disabled-bg", 4.5),
    ("fg", "drop-over-bg", 4.5),
    ("link", "ink-surface", 4.5),
    ("muted", "ink-surface", 3.0),
    ("pen-tip", "ink-surface", 3.0),
    ("input-border", "input-bg", 3.0),
    ("button-border", "button-bg", 3.0),
    ("drop-border", "bg", 3.0),
    ("route-train", "surface", 3.0),
    ("route-eval", "ink-surface", 3.0),
    ("route-eval", "surface", 3.0),
    ("route-exclude", "surface", 3.0),
    ("focus", "bg", 3.0),
];

#[test]
fn both_themes_define_the_same_variables() {
    let (light, dark) = (block(LIGHT), block(DARK));
    assert_eq!(
        light.keys().collect::<Vec<_>>(),
        dark.keys().collect::<Vec<_>>()
    );
    for key in ["ink", "ink-surface", "fg", "bg"] {
        assert!(light.contains_key(key), "--{key}");
    }
    // Every variable a rule uses exists.
    for used in rules().split("var(--").skip(1) {
        let name = &used[..used.find(')').unwrap()];
        assert!(light.contains_key(name), "--{name} is used but not defined");
    }
}

#[test]
fn every_pair_meets_wcag_aa_in_both_themes() {
    for (theme, vars) in [("light", block(LIGHT)), ("dark", block(DARK))] {
        for &(fg, bg, min) in PAIRS {
            let ratio = contrast(&vars[fg], &vars[bg]);
            assert!(
                ratio >= min,
                "{theme}: --{fg} on --{bg} is {ratio:.2}:1, below {min}:1"
            );
        }
    }
}

/// `#abc`, `#aabbcc` or `#aabbccdd` not followed by more name characters.
fn hex_colours(text: &str) -> Vec<String> {
    let bytes = text.as_bytes();
    let mut found = Vec::new();
    for (i, _) in text.match_indices('#') {
        let n = bytes[i + 1..]
            .iter()
            .take_while(|b| b.is_ascii_alphanumeric() || **b == b'-' || **b == b'_')
            .count();
        let word = &text[i + 1..i + 1 + n];
        if matches!(n, 3 | 4 | 6 | 8) && word.bytes().all(|b| b.is_ascii_hexdigit()) {
            found.push(text[i..i + 1 + n].to_string());
        }
    }
    found
}

#[test]
fn no_colour_outside_the_theme_variables() {
    let rest = rules();
    assert!(hex_colours(&rest).is_empty(), "{:?}", hex_colours(&rest));
    for f in [
        "rgb(",
        "rgba(",
        "hsl(",
        "hsla(",
        "@media (prefers-color-scheme",
    ] {
        assert!(!rest.contains(f), "{f} outside the variable blocks");
    }
    for (name, text) in [
        ("app.js", SCRIPT),
        ("stats.js", STATS),
        ("index.html", PAGE),
    ] {
        assert!(
            hex_colours(text).is_empty(),
            "{name}: {:?}",
            hex_colours(text)
        );
        assert!(!text.contains("style="), "{name}: inline style");
    }
    // The ink takes its colour from the theme.
    assert!(SCRIPT.contains("stroke: 'currentColor'"));
    assert!(rest.contains("color: var(--ink); background: var(--ink-surface)"));
}

#[test]
fn hex_finder_finds_colours_and_skips_ids() {
    assert_eq!(
        hex_colours("a { color: #1a1a2e; b: #fff }"),
        ["#1a1a2e", "#fff"]
    );
    assert!(hex_colours("#/captures #grid #route-split").is_empty());
}
