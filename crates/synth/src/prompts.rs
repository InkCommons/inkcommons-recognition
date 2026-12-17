//! Rebuild the portable text register from locally supplied book editions.
use crate::{config::PromptConfig, sha256, Config, Result, DEFAULT, USAGE};
use fastrand::Rng;
use inkcommons_eval::{
    metrics::normalize,
    texts::{self, Book, Files, List, Source, Texts},
};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

pub fn build(mut args: impl Iterator<Item = String>) -> Result<()> {
    let (mut raw, mut recipe, mut out) = (None, None, None);
    let mut config = DEFAULT.to_owned();
    while let Some(flag) = args.next() {
        let path = PathBuf::from(args.next().ok_or(USAGE)?);
        match flag.as_str() {
            "--raw" => raw = Some(path),
            "--recipe" => recipe = Some(fs::read_to_string(path)?),
            "--out" => out = Some(path),
            "--config" => config = fs::read_to_string(path)?,
            _ => return Err(USAGE.into()),
        }
    }
    let raw = raw.ok_or(USAGE)?;
    let recipe = recipe.ok_or(USAGE)?;
    let out = out.ok_or(USAGE)?;
    let cfg: Config = toml::from_str(&config)?;
    let params = cfg.prompts.ok_or("missing [prompts] in config")?;
    let mut lists = texts::check(&recipe).map_err(|e| e.join("\n"))?;
    expand(&mut lists, &raw, &params)?;
    // Reserve a new list directory. Publish the register only after verifying
    // the four files on disk, so a failed run cannot replace an existing set.
    let parent = out.parent().ok_or(USAGE)?;
    if out.try_exists()? {
        return Err(format!("{} already exists", out.display()).into());
    }
    fs::create_dir_all(parent)?;
    fs::create_dir(parent.join("texts"))?;
    for source in &mut lists.source {
        let write = |unit: &str, pools| -> Result<List> {
            let (list, content) =
                List::encode(format!("texts/{}-{unit}.txt", source.language), pools);
            fs::File::create_new(parent.join(&list.path))?.write_all(content.as_bytes())?;
            Ok(list)
        };
        let mut pools = [&mut source.train, &mut source.valid, &mut source.test];
        source.files = Some(Files {
            words: write(
                "words",
                pools.each_mut().map(|p| std::mem::take(&mut p.words)),
            )?,
            lines: write("lines", pools.map(|p| std::mem::take(&mut p.lines)))?,
        });
    }
    let output = format!(
        "# Built by inksynth {} build-texts. Edit data/synth/recipe.toml and rebuild.\n\
         # recipe_sha256 = {}\n# config_sha256 = {}\n# prompts = {}\n\
         # Original prompts and compilation under MIT. See the book entries for source rights.\n\n{}",
        env!("CARGO_PKG_VERSION"), sha256(&recipe), sha256(&config),
        serde_json::to_string(&params)?, toml::to_string_pretty(&lists)?
    );
    texts::check_in(&output, parent).map_err(|e| e.join("\n"))?;
    fs::File::create_new(&out)?.write_all(output.as_bytes())?;
    println!("{} bytes in {}", output.len(), out.display());
    Ok(())
}

fn read_book(raw: &Path, book: &Book) -> Result<String> {
    let path = raw.join(book.url.rsplit('/').next().unwrap());
    let bytes = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    if format!("{:x}", Sha256::digest(&bytes)) != book.sha256 {
        return Err(format!("{}: SHA-256 mismatch", path.display()).into());
    }
    let text = match book.encoding.as_str() {
        "ISO-8859-1" => bytes.into_iter().map(char::from).collect(),
        _ => String::from_utf8(bytes)?,
    };
    let [first, last] = book.body;
    let body: Vec<_> = text
        .lines()
        .skip(first - 1)
        .take(last - first + 1)
        .collect();
    if body.len() != last - first + 1 || body.iter().any(|s| s.to_lowercase().contains("gutenberg"))
    {
        return Err(format!("{}: invalid book boundaries", book.title).into());
    }
    Ok(body.join("\n"))
}

fn letter(c: char) -> bool {
    c.is_ascii_alphabetic() || "àâäçéèêëîïôöùûüÿæœÀÂÄÇÉÈÊËÎÏÔÖÙÛÜŸÆŒ".contains(c)
}

fn word(token: &str) -> bool {
    token.chars().count() <= 24
        && token
            .split(['-', '\''])
            .all(|part| !part.is_empty() && part.chars().all(letter))
}

#[derive(Default)]
struct Candidates {
    words: BTreeMap<String, usize>,
    lines: BTreeSet<String>,
}

impl Candidates {
    fn collect(&mut self, body: &str, language: &str) {
        // The Latin-1 edition spells œ as oe. Restore
        // common stems only (a blanket replacement would corrupt words).
        let mut prose = body.replace("--", "—");
        if language == "fr" {
            for stem in ["oeur", "oeuvr", "oeuf", "oeil", "oeud", "voeu"] {
                prose = prose.replace(stem, &stem.replace("oe", "œ"));
            }
        }
        for paragraph in prose.split("\n\n") {
            let text = normalize(paragraph);
            if text.starts_with("Chapitre ")
                || text.starts_with("CHAPTER ")
                || !text.contains(char::is_lowercase)
            {
                continue;
            }
            for token in text.split(|c: char| !c.is_alphabetic() && !matches!(c, '-' | '\'')) {
                let token = token.trim_matches('\'');
                if !word(token) || (token.chars().count() == 1 && !"aAàÀyYôÔiI".contains(token))
                {
                    continue;
                }
                let key = if language == "en" && (token == "I" || token.starts_with("I'")) {
                    token.to_owned()
                } else {
                    token.to_lowercase()
                };
                *self.words.entry(key).or_default() += 1;
            }
            // Do not turn the text after a title like "Mr." into a new sentence.
            let mut start = 0;
            for (end, _) in text.match_indices(['.', '!', '?']) {
                let sentence = &text[start..=end];
                if matches!(
                    sentence
                        .trim_start_matches([' ', '"', '—'])
                        .split_whitespace()
                        .next_back(),
                    Some("M." | "Mr." | "Mrs." | "Dr." | "Mme.")
                ) {
                    continue;
                }
                start = end + 1;
                let s = sentence.trim_start_matches([' ', '"', '—']);
                if !(8..=42).contains(&s.chars().count())
                    || !s.starts_with(char::is_uppercase)
                    || !s.contains(char::is_lowercase)
                {
                    continue;
                }
                let content = s[..s.len() - 1].trim_end();
                if (3..=9).contains(&content.split_whitespace().count())
                    && content
                        .split_whitespace()
                        .all(|t| word(t.trim_end_matches(',')))
                {
                    self.lines.insert(s.to_owned());
                }
            }
        }
    }
}

fn expand(lists: &mut Texts, raw: &Path, params: &PromptConfig) -> Result<()> {
    let mut seen = HashSet::new();
    for source in &lists.source {
        for (_, pool) in source.splits() {
            seen.extend(
                pool.words
                    .iter()
                    .chain(&pool.lines)
                    .map(|p| normalize(p).to_lowercase()),
            );
        }
    }
    let mut rng = Rng::with_seed(params.seed);
    for source in &mut lists.source {
        let mut candidates = Candidates::default();
        for book in lists.book.iter().filter(|b| b.language == source.language) {
            candidates.collect(&read_book(raw, book)?, &source.language);
        }
        // Shuffle a sorted input before the stable frequency sort so ties
        // near the cutoff do not favour the start of the alphabet.
        let mut words: Vec<_> = candidates.words.into_iter().collect();
        rng.shuffle(&mut words);
        words.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
        let mut lines: Vec<_> = candidates.lines.into_iter().collect();
        rng.shuffle(&mut lines);
        distribute(
            source,
            &mut seen,
            params.words,
            words.into_iter().map(|(w, _)| w),
            true,
        )?;
        distribute(source, &mut seen, params.lines, lines.into_iter(), false)?;
    }
    Ok(())
}

fn distribute(
    source: &mut Source,
    seen: &mut HashSet<String>,
    target: usize,
    candidates: impl Iterator<Item = String>,
    words: bool,
) -> Result<()> {
    let [train, valid, test] =
        [&mut source.train, &mut source.valid, &mut source.test].map(|pool| {
            if words {
                &mut pool.words
            } else {
                &mut pool.lines
            }
        });
    let existing = train.len() + valid.len() + test.len();
    let needed = target
        .checked_sub(existing)
        .ok_or("target smaller than curated list")?;
    let mut prompts = candidates.filter(|text| seen.insert(text.to_lowercase()));
    for index in 0..needed {
        let text = prompts.next().ok_or_else(|| {
            format!(
                "{}: insufficient distinct prompts for target {target}",
                source.language
            )
        })?;
        match index % 10 {
            8 if valid.len() < target / 10 => valid.push(text),
            9 if test.len() < target / 10 => test.push(text),
            _ => train.push(text),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{RECIPE, TEXTS};
    use inkcommons_cursive::{export_inkml, layout_french_hand, FrenchHand, FrenchStyle};

    #[test]
    fn counts_normalized_tokens_and_keeps_short_sentences() {
        let mut c = Candidates::default();
        c.collect(
            "L’e\u{301}te\u{301} est\nla saison du coeur. L'été vient-il vite?\n\nSans point",
            "fr",
        );
        assert_eq!(c.words["l'été"], 2);
        assert_eq!(c.words["vient-il"], 1);
        assert!(c.lines.contains("L'été est la saison du cœur."));
        assert!(c.lines.contains("L'été vient-il vite?"));
        assert_eq!(c.lines.len(), 2);
        assert!(!word("foo--bar") && !word("foo-") && !word("foo3"));
    }

    #[test]
    fn builds_from_pinned_bodies_and_rejects_changed_inputs() {
        let dir = Path::new("../../data/generated").join(format!("books-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let mut lists = texts::check(RECIPE).unwrap();
        for s in &mut lists.source {
            for pool in [&mut s.train, &mut s.valid, &mut s.test] {
                pool.words.truncate(1);
                pool.lines.truncate(1);
            }
        }
        lists
            .book
            .retain(|b| b.url.ends_with("17489-8.txt") || b.url.ends_with("766-0.txt"));
        for b in &mut lists.book {
            let bytes: &[u8] = if b.language == "fr" {
                b"Header header header.\r\nLa cl\xe9 est ici.\r\nCl\xe9 cl\xe9!\r\nFooter footer footer."
            } else {
                b"Header header header.\nThe key is here.\nKey key!\nFooter footer footer."
            };
            b.body = [2, 3];
            b.sha256 = format!("{:x}", Sha256::digest(bytes));
            fs::write(dir.join(b.url.rsplit('/').next().unwrap()), bytes).unwrap();
        }
        let recipe = dir.join("recipe.toml");
        fs::write(&recipe, toml::to_string(&lists).unwrap()).unwrap();
        let config = dir.join("config.toml");
        fs::write(
            &config,
            DEFAULT
                .replace("words = 20000", "words = 5")
                .replace("lines = 2000", "lines = 4"),
        )
        .unwrap();
        let run = |out: &str| {
            build(
                [
                    "--raw",
                    dir.to_str().unwrap(),
                    "--recipe",
                    recipe.to_str().unwrap(),
                    "--config",
                    config.to_str().unwrap(),
                    "--out",
                    dir.join(out).join("texts.toml").to_str().unwrap(),
                ]
                .into_iter()
                .map(str::to_owned),
            )
        };
        run("a").unwrap();
        run("b").unwrap();
        let output = fs::read_to_string(dir.join("a/texts.toml")).unwrap();
        assert_eq!(
            output,
            fs::read_to_string(dir.join("b/texts.toml")).unwrap()
        );
        let built = texts::check_in(&output, &dir.join("a")).unwrap();
        texts::check_in(&output, &dir.join("b")).unwrap();
        assert_eq!(built.source[0].train.words[1], "clé");
        assert_eq!(built.source[1].train.words[1], "key");
        assert_eq!(built.source[1].train.lines[1], "The key is here.");
        assert!(!output.contains("clé") && !output.contains("The key"));
        let path = dir.join("a/texts/fr-words.txt");
        let content = fs::read_to_string(&path).unwrap();
        assert!(
            content.ends_with('\n') && !content.contains("header") && !content.contains("footer")
        );
        fs::write(&path, content.replace("clé", "clef")).unwrap();
        let errors = texts::check_in(&output, &dir.join("a")).unwrap_err();
        assert!(errors[0].contains("SHA-256 mismatch"));
        fs::remove_file(path).unwrap();
        let errors = texts::check_in(&output, &dir.join("a")).unwrap_err();
        assert!(errors[0].contains("fr-words.txt"));
        fs::write(dir.join("766-0.txt"), "changed").unwrap();
        assert!(run("c").unwrap_err().to_string().contains("SHA-256"));
        assert!(!dir.join("c").exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn shipped_prompts_cover_the_alphabet_and_render_in_every_hand() {
        assert!(TEXTS.len() < 10_000);
        let mut bytes = TEXTS.len() + RECIPE.len();
        assert!(TEXTS.contains(&sha256(RECIPE)));
        assert!(TEXTS.contains(&sha256(DEFAULT)));
        let lists = texts::check_with(TEXTS, crate::embedded_list).unwrap();
        let recipe = texts::check(RECIPE).unwrap();
        assert_eq!(lists.book.len(), 9);
        let mut chars = BTreeSet::new();
        for (s, original) in lists.source.iter().zip(&recipe.source) {
            let train: HashSet<_> = s
                .train
                .words
                .iter()
                .chain(&s.train.lines)
                .flat_map(|t| t.chars())
                .collect();
            let mut required = "abcdefghijklmnopqrstuvwxyz0123456789'-".to_owned();
            if s.language == "fr" {
                required.push_str("àâäçéèêëîïôöùûüÿæœ’");
            }
            for c in required.chars().chain(required.to_uppercase().chars()) {
                assert!(train.contains(&c), "{} missing {c}", s.language);
            }
            for ((split, pool), (_, curated)) in s.splits().into_iter().zip(original.splits()) {
                let n = if split == "train" { 1600 } else { 200 };
                assert_eq!((pool.words.len(), pool.lines.len()), (10 * n, n));
                assert!(pool.words.starts_with(&curated.words));
                assert!(pool.lines.starts_with(&curated.lines));
                assert!(pool.lines.iter().all(|l| l.chars().count() <= 42));
                for c in pool.words.iter().chain(&pool.lines).flat_map(|t| t.chars()) {
                    assert!(train.contains(&c), "{} unseen {c}", s.language);
                    chars.insert(c);
                }
                bytes += pool
                    .words
                    .iter()
                    .chain(&pool.lines)
                    .map(|p| p.len() + 1)
                    .sum::<usize>();
            }
        }
        assert!(bytes < 1_000_000);
        let text: String = chars.into_iter().filter(|c| *c != ' ').collect();
        for hand in FrenchHand::ALL {
            let points =
                layout_french_hand(&text, 42, &hand.pen(), &FrenchStyle::default(), hand).unwrap();
            export_inkml(&text, &points, hand.name(), 42, "fr").unwrap();
        }
    }
}
