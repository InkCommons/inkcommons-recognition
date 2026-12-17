use std::collections::BTreeMap;
use std::str;

#[derive(Debug, Default)]
struct Node<T> {
    children: BTreeMap<char, usize>,
    value: T,
}

// Indexed nodes let each beam prefix keep a cursor into the word trie.
// The character model walks its trie backwards from the newest character.
#[derive(Debug)]
struct Trie<T> {
    nodes: Vec<Node<T>>,
}

impl<T: Default> Trie<T> {
    fn new() -> Self {
        Self {
            nodes: vec![Node::default()],
        }
    }

    fn insert(&mut self, chars: impl Iterator<Item = char>) -> &mut T {
        let mut node = 0;
        for c in chars {
            let next = self.nodes.len();
            node = *self.nodes[node].children.entry(c).or_insert(next);
            if node == next {
                self.nodes.push(Node::default());
            }
        }
        &mut self.nodes[node].value
    }
}

/// Case-sensitive words in their original Unicode spelling.
#[derive(Debug)]
pub struct Lexicon(Trie<bool>);

impl Lexicon {
    pub fn new<'a>(words: impl IntoIterator<Item = &'a str>) -> Result<Self, &'static str> {
        let mut trie = Trie::new();
        for word in words {
            if word.is_empty() || word.contains(char::is_whitespace) {
                return Err("expected a non-empty word without whitespace");
            }
            *trie.insert(word.chars()) = true;
        }
        Ok(Self(trie))
    }

    pub(super) fn step(&self, node: usize, c: char) -> Option<usize> {
        self.0.nodes[node].children.get(&c).copied()
    }

    pub(super) fn complete(&self, node: usize) -> bool {
        self.0.nodes[node].value
    }
}

/// Character n-gram log probabilities with longest matching suffix backoff.
#[derive(Debug)]
pub struct LanguageModel {
    grams: Trie<Option<f32>>,
    fallback: f32,
}

impl LanguageModel {
    /// UTF-8 header `inkcommons-char-lm-v1<TAB>fallback`, then one
    /// `log_probability<TAB>gram` per line. Spaces are literal.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, &'static str> {
        fn probability(s: &str) -> Result<f32, &'static str> {
            s.parse::<f32>()
                .ok()
                .filter(|v| v.is_finite() && *v <= 0.0)
                .ok_or("expected a finite non-positive natural log probability")
        }

        let mut lines = str::from_utf8(bytes)
            .map_err(|_| "invalid LM UTF-8")?
            .lines();
        let fallback = lines
            .next()
            .and_then(|line| line.strip_prefix("inkcommons-char-lm-v1\t"))
            .ok_or("invalid character LM header")?;
        let mut model = Self {
            grams: Trie::new(),
            fallback: probability(fallback)?,
        };
        for line in lines {
            let (score, gram) = line.split_once('\t').ok_or("missing n-gram separator")?;
            if gram.is_empty() || gram.contains(['\t', '\r']) {
                return Err("invalid character n-gram");
            }
            let entry = model.grams.insert(gram.chars().rev());
            if entry.replace(probability(score)?).is_some() {
                return Err("duplicate character n-gram");
            }
        }
        Ok(model)
    }

    pub(super) fn score(&self, text: &str, order: usize) -> f64 {
        let mut node = &self.grams.nodes[0];
        let mut score = self.fallback;
        for c in text.chars().rev().take(order) {
            let Some(&next) = node.children.get(&c) else {
                break;
            };
            node = &self.grams.nodes[next];
            if let Some(value) = node.value {
                score = value;
            }
        }
        f64::from(score)
    }
}
