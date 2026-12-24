//! Texts of held-out test and dev prompts, the one list that training pools
//! and training routes leave out.
//!
//! Sources: the maths lists 1 to 5 (`inkcommons-math-prompts`, test and dev
//! prompts, canonical and written LaTeX), the held-out line list
//! (`line-heldout-v1`) and the multi-line list (`multiline-v1`). The Evaluate
//! page's maths list (`eval-extra`) and the contributor path are not held
//! out. Texts compare after [`key`]: NFC, runs of whitespace collapsed to one
//! space, trimmed. Maths prompts compare by canonical LaTeX and as written.
use crate::texts::Texts;
use crate::{line_prompts, math_prompts, multiline_prompts};
use std::collections::BTreeMap;
use std::sync::OnceLock;
use unicode_normalization::UnicodeNormalization;

/// Comparison key of a text: NFC, whitespace runs collapsed, trimmed.
pub fn key(text: &str) -> String {
    let nfc: String = text.nfc().collect();
    nfc.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Every held-out text, by [`key`], with where it is held out (list, half
/// and prompt id, never the text itself).
pub fn texts() -> &'static BTreeMap<String, String> {
    static HELD: OnceLock<BTreeMap<String, String>> = OnceLock::new();
    HELD.get_or_init(|| {
        let mut out = BTreeMap::new();
        for version in 1..=9 {
            let Some(list) = math_prompts::list_version(version) else {
                continue;
            };
            for p in &list.prompts {
                let half = if p.split == "test" { "test" } else { "dev" };
                let place = format!("maths list {version}, {half} prompt {}", p.id);
                out.entry(key(&p.canonical)).or_insert(place.clone());
                out.entry(key(&p.latex)).or_insert(place);
            }
        }
        for p in line_prompts::repository().prompts {
            out.entry(key(&p.text))
                .or_insert(format!("held-out line list, {} prompt {}", p.split, p.id));
        }
        for p in multiline_prompts::repository().prompts {
            out.entry(key(&p.truth()))
                .or_insert(format!("multi-line list, {} prompt {}", p.split, p.id));
        }
        out.remove("");
        out
    })
}

/// Where `text` is held out, if it is the text of a held-out prompt.
pub fn place(text: &str) -> Option<&'static str> {
    texts().get(&key(text)).map(String::as_str)
}

/// Remove held-out texts from the training split of every source, at draw
/// time: the registered lists, their hashes and the other splits stay as
/// they are. Returns the number of prompts removed.
pub fn remove_from_training(lists: &mut Texts) -> usize {
    let mut removed = 0;
    for source in &mut lists.source {
        for pool in [&mut source.train.words, &mut source.train.lines] {
            let before = pool.len();
            pool.retain(|p| place(p).is_none());
            removed += before - pool.len();
        }
    }
    removed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_ignore_spacing_and_unicode_composition() {
        assert_eq!(key("  a \t b\n"), "a b");
        assert_eq!(key("e\u{301}t\u{e9}"), "\u{e9}t\u{e9}");
    }

    #[test]
    fn every_list_contributes_and_places_name_no_text() {
        let held = texts();
        for list in [
            "maths list 2",
            "maths list 4",
            "maths list 5",
            "held-out line list",
            "multi-line list",
        ] {
            assert!(held.values().any(|p| p.starts_with(list)), "{list}");
        }
        for list in [
            "maths list 4, test",
            "maths list 4, dev",
            "held-out line list, test",
            "held-out line list, dev",
        ] {
            assert!(held.values().any(|p| p.starts_with(list)), "{list}");
        }
        let line = line_prompts::repository().prompts.remove(0);
        assert!(place(&format!(" {} ", line.text)).is_some());
    }
}
