//! Reader and canonical writer for the LaTeX subsets v1 and v2.
//!
//! [`parse`] and [`normalize`] read the current version, v2 (ADR 0039), a
//! superset of v1. [`parse_version`] reads an earlier version exactly as it
//! was specified, for references written under it.

use core::fmt;
use core::ops::Range;

use crate::tree::{Node, Row, Scripts};
use crate::vocabulary::{Symbol, Version};

/// Maximum nesting of groups, fractions, roots and scripts.
pub const MAX_DEPTH: usize = 32;

/// Why a LaTeX string is outside the subset. `at` is a byte offset.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ParseError {
    Empty,
    UnknownCommand {
        name: String,
        at: usize,
    },
    UnsupportedCharacter {
        character: char,
        at: usize,
    },
    /// `&`, `\\` and environments: arrays are outside v1.
    Unsupported {
        what: &'static str,
        at: usize,
    },
    EmptyGroup {
        at: usize,
    },
    UnclosedGroup {
        at: usize,
    },
    UnexpectedClose {
        at: usize,
    },
    MissingArgument {
        at: usize,
    },
    ScriptWithoutBase {
        at: usize,
    },
    DuplicateScript {
        at: usize,
    },
    ScriptOnFraction {
        at: usize,
    },
    BadDelimiter {
        at: usize,
    },
    TooDeep {
        at: usize,
    },
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParseError::Empty => write!(f, "empty formula"),
            ParseError::UnknownCommand { name, at } => {
                write!(f, "unknown command \\{name} at byte {at}")
            }
            ParseError::UnsupportedCharacter { character, at } => {
                write!(f, "unsupported character {character:?} at byte {at}")
            }
            ParseError::Unsupported { what, at } => {
                write!(f, "{what} at byte {at} is not supported")
            }
            ParseError::EmptyGroup { at } => write!(f, "empty group at byte {at}"),
            ParseError::UnclosedGroup { at } => {
                write!(f, "group opened at byte {at} is not closed")
            }
            ParseError::UnexpectedClose { at } => {
                write!(f, "unexpected closing brace at byte {at}")
            }
            ParseError::MissingArgument { at } => write!(f, "missing argument at byte {at}"),
            ParseError::ScriptWithoutBase { at } => write!(f, "script without a base at byte {at}"),
            ParseError::DuplicateScript { at } => {
                write!(f, "second script of the same kind at byte {at}")
            }
            ParseError::ScriptOnFraction { at } => {
                write!(
                    f,
                    "script on a fraction at byte {at}: wrap the fraction in delimiters"
                )
            }
            ParseError::BadDelimiter { at } => {
                write!(f, "\\left or \\right at byte {at} needs a delimiter")
            }
            ParseError::TooDeep { at } => write!(f, "nesting deeper than {MAX_DEPTH} at byte {at}"),
        }
    }
}

impl std::error::Error for ParseError {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tok {
    Sym(Symbol),
    Open,
    Close,
    Sup,
    Sub,
    Frac,
    Sqrt,
    /// `\left` or `\right`: the next token is a delimiter or `.`.
    Sizer,
    /// `.` after `\left` or `\right`. Only valid there.
    Dot,
    Ignore,
    /// v2: `\vec`, `\overrightarrow`, `\overleftarrow`, `\overline` or
    /// `\underline`, with its decoration symbol.
    Decorate(Symbol),
    /// v2: `\mathbf` or `\boldsymbol`, read as a vector arrow.
    Bold,
}

fn symbol(token: &str) -> Symbol {
    Symbol::from_latex(token).expect("alias targets are in the vocabulary")
}

/// v2: `\\|`, `\\Vert` or `‖`: opens a norm unless one is open, or as
/// `\\left` and `\\right` say.
fn norm_bar(side: Option<bool>, norm_open: &mut bool) -> Tok {
    let open = side.unwrap_or(!*norm_open);
    *norm_open = open;
    Tok::Sym(symbol(if open { "\\lVert" } else { "\\rVert" }))
}

/// Commands that v2 adds besides its symbols' own tokens.
fn command_v2(name: &str) -> Option<Tok> {
    let canonical = match name {
        "vec" | "overrightarrow" => return Some(Tok::Decorate(symbol("\\overrightarrow"))),
        "overleftarrow" => return Some(Tok::Decorate(symbol("\\overleftarrow"))),
        "overline" => return Some(Tok::Decorate(symbol("\\overline"))),
        "underline" => return Some(Tok::Decorate(symbol("\\underline"))),
        "mathbf" | "boldsymbol" => return Some(Tok::Bold),
        "lnot" => "\\neg",
        "owns" => "\\ni",
        "larr" | "gets" => "\\leftarrow",
        "lArr" | "impliedby" => "\\Leftarrow",
        "lrArr" | "iff" => "\\Leftrightarrow",
        "lrarr" | "harr" => "\\leftrightarrow",
        "implies" => "\\Rightarrow",
        "land" => "\\wedge",
        "colon" => ":",
        // Amendment 1: the number sets' macros and the asterisk's name.
        "N" => "\\mathbb{N}",
        "Z" => "\\mathbb{Z}",
        "D" => "\\mathbb{D}",
        "Q" => "\\mathbb{Q}",
        "R" => "\\mathbb{R}",
        "C" => "\\mathbb{C}",
        "ast" => "*",
        _ => return None,
    };
    Some(Tok::Sym(symbol(canonical)))
}

/// v2 (amendment 1): the letter after `\mathbb`, braced or not, as one
/// number-set symbol. `rest` starts after `\mathbb`; returns the symbol and
/// the bytes read from `rest`. Only `N Z D Q R C` are symbols.
fn blackboard(rest: &str) -> Option<(Symbol, usize)> {
    let skipped = rest.len() - rest.trim_start().len();
    let after = &rest[skipped..];
    let (letter, read) = match after.strip_prefix('{') {
        Some(inner) => {
            let pad = inner.len() - inner.trim_start().len();
            let letter = inner[pad..].chars().next()?;
            let tail = &inner[pad + letter.len_utf8()..];
            let close = tail.len() - tail.trim_start().len();
            if !tail[close..].starts_with('}') {
                return None;
            }
            (letter, 1 + pad + letter.len_utf8() + close + 1)
        }
        None => {
            let letter = after.chars().next()?;
            (letter, letter.len_utf8())
        }
    };
    if !matches!(letter, 'N' | 'Z' | 'D' | 'Q' | 'R' | 'C') {
        return None;
    }
    Some((symbol(&format!("\\mathbb{{{letter}}}")), skipped + read))
}

/// `\not` followed by a relation: one v2 symbol. `rest` starts after `\not`;
/// returns the symbol and the bytes read from `rest`.
fn negated(rest: &str) -> Option<(Symbol, usize)> {
    let skipped = rest.len() - rest.trim_start().len();
    let after = &rest[skipped..];
    if after.starts_with('=') {
        return Some((symbol("\\neq"), skipped + 1));
    }
    let name: String = after
        .strip_prefix('\\')?
        .chars()
        .take_while(char::is_ascii_alphabetic)
        .collect();
    let token = match name.as_str() {
        "in" => "\\notin",
        "ni" | "owns" => "\\not\\ni",
        "exists" => "\\nexists",
        _ => return None,
    };
    Some((symbol(token), skipped + 1 + name.len()))
}

fn command(name: &str, at: usize, version: Version) -> Result<Tok, ParseError> {
    if version >= Version::V2 {
        if let Some(tok) = command_v2(name) {
            return Ok(tok);
        }
    }
    let canonical = match name {
        "frac" | "dfrac" | "tfrac" => return Ok(Tok::Frac),
        "sqrt" => return Ok(Tok::Sqrt),
        "left" | "right" => return Ok(Tok::Sizer),
        "," | ":" | ";" | "!" | " " | "quad" | "qquad" | "displaystyle" | "textstyle"
        | "limits" | "nolimits" => return Ok(Tok::Ignore),
        "\\" => {
            return Err(ParseError::Unsupported {
                what: "a line break",
                at,
            })
        }
        "begin" | "end" => {
            return Err(ParseError::Unsupported {
                what: "an environment",
                at,
            })
        }
        "{" | "lbrace" => "\\{",
        "}" | "rbrace" => "\\}",
        "le" => "\\leq",
        "ge" => "\\geq",
        "ne" => "\\neq",
        "lt" => "<",
        "gt" => ">",
        "rightarrow" => "\\to",
        "vert" | "mid" => "|",
        "prime" => "'",
        "varepsilon" => "\\epsilon",
        "varphi" => "\\phi",
        // Spellings of the formula editor and other input tools.
        "lvert" | "rvert" => "|",
        "longrightarrow" => "\\to",
        "leqslant" => "\\leq",
        "geqslant" => "\\geq",
        "cdotp" | "centerdot" => "\\cdot",
        "exponentialE" => "e",
        "imaginaryI" => "i",
        "differentialD" => "d",
        "omicron" => "o",
        // Greek capitals drawn like Latin ones are Latin capitals.
        "Alpha" => "A",
        "Beta" => "B",
        "Epsilon" => "E",
        "Zeta" => "Z",
        "Eta" => "H",
        "Iota" => "I",
        "Kappa" => "K",
        "Mu" => "M",
        "Nu" => "N",
        "Omicron" => "O",
        "Rho" => "P",
        "Tau" => "T",
        "Chi" => "X",
        _ => {
            let token = format!("\\{name}");
            return Symbol::from_latex(&token)
                .filter(|&s| version.contains(s))
                .map(Tok::Sym)
                .ok_or(ParseError::UnknownCommand {
                    name: name.to_string(),
                    at,
                });
        }
    };
    Ok(Tok::Sym(
        Symbol::from_latex(canonical).expect("alias targets are in the vocabulary"),
    ))
}

fn tokenize(source: &str, version: Version) -> Result<Vec<(Tok, Range<usize>)>, ParseError> {
    let mut tokens = Vec::new();
    let mut chars = source.char_indices().peekable();
    let mut previous_sizer = false;
    // `\left` (true) or `\right` (false) just before, for norm bars.
    let mut sizer_side: Option<bool> = None;
    // v2: whether a norm bar `\|` is open, so that the next one closes it.
    let mut norm_open = false;

    while let Some((at, c)) = chars.next() {
        let mut end = at + c.len_utf8();
        let tok = match c {
            c if c.is_whitespace() => continue,
            '{' => Tok::Open,
            '}' => Tok::Close,
            '^' => Tok::Sup,
            '_' => Tok::Sub,
            '~' => Tok::Ignore,
            '&' => {
                return Err(ParseError::Unsupported {
                    what: "an alignment tab",
                    at,
                })
            }
            '.' if previous_sizer => Tok::Dot,
            '\\' => {
                let mut name = String::new();
                while let Some(&(i, n)) = chars.peek() {
                    if !n.is_ascii_alphabetic() {
                        break;
                    }
                    name.push(n);
                    end = i + 1;
                    chars.next();
                }
                if name.is_empty() {
                    match chars.next() {
                        Some((i, n)) => {
                            name.push(n);
                            end = i + n.len_utf8();
                        }
                        None => return Err(ParseError::UnknownCommand { name, at }),
                    }
                }
                let v2 = version >= Version::V2;
                match name.as_str() {
                    "|" | "Vert" if v2 => norm_bar(sizer_side, &mut norm_open),
                    "not" if v2 => match negated(&source[end..]) {
                        Some((s, read)) => {
                            let stop = end + read;
                            while chars.peek().is_some_and(|&(i, _)| i < stop) {
                                chars.next();
                            }
                            end = stop;
                            Tok::Sym(s)
                        }
                        None => return Err(ParseError::UnknownCommand { name, at }),
                    },
                    "mathbb" if v2 => match blackboard(&source[end..]) {
                        Some((s, read)) => {
                            let stop = end + read;
                            while chars.peek().is_some_and(|&(i, _)| i < stop) {
                                chars.next();
                            }
                            end = stop;
                            Tok::Sym(s)
                        }
                        None => return Err(ParseError::UnknownCommand { name, at }),
                    },
                    "char" => char_code(&mut chars, at, &mut end, version)?,
                    "doubleprime" => double_prime(&mut tokens, at..end),
                    "mathrm" | "mathit" | "operatorname" => match wrapped(source, end, version) {
                        Wrapped::Function(symbol, close) => {
                            while chars.peek().is_some_and(|&(i, _)| i < close) {
                                chars.next();
                            }
                            end = close;
                            Tok::Sym(symbol)
                        }
                        // `\mathrm{d}`: the group that follows is read and spliced.
                        Wrapped::Splice if name != "operatorname" => Tok::Ignore,
                        Wrapped::Splice => return Err(ParseError::UnknownCommand { name, at }),
                        Wrapped::Word(word) => {
                            return Err(ParseError::UnknownCommand {
                                name: format!("{name}{{{word}}}"),
                                at,
                            })
                        }
                    },
                    _ => {
                        let tok = command(&name, at, version)?;
                        if let Tok::Sym(s) = tok {
                            if s.is("\\lVert") {
                                norm_open = true;
                            } else if s.is("\\rVert") {
                                norm_open = false;
                            }
                        }
                        match (name.as_str(), tok) {
                            ("left", _) => sizer_side = Some(true),
                            ("right", _) => sizer_side = Some(false),
                            _ => {}
                        }
                        tok
                    }
                }
            }
            '″' => double_prime(&mut tokens, at..end),
            '‖' if version >= Version::V2 => norm_bar(sizer_side, &mut norm_open),
            c => match Symbol::from_char(c).filter(|&s| version.contains(s)) {
                Some(s) if s.is("\\sqrt") => Tok::Sqrt,
                Some(s) => Tok::Sym(s),
                None => return Err(ParseError::UnsupportedCharacter { character: c, at }),
            },
        };
        previous_sizer = tok == Tok::Sizer;
        if tok != Tok::Sizer {
            sizer_side = None;
        }
        if tok != Tok::Ignore {
            tokens.push((tok, at..end));
        }
    }
    Ok(tokens)
}

/// `\doubleprime` or `″`: two primes, as the braced group `{''}` so that
/// `f^\doubleprime` reads `f ^ { ' ' }` like `f^{\prime\prime}`. Pushes the
/// opening brace and both primes, and returns the closing brace.
fn double_prime(tokens: &mut Vec<(Tok, Range<usize>)>, span: Range<usize>) -> Tok {
    let prime = Symbol::from_latex("'").expect("the prime is in the vocabulary");
    tokens.push((Tok::Open, span.clone()));
    tokens.push((Tok::Sym(prime), span.clone()));
    tokens.push((Tok::Sym(prime), span));
    Tok::Close
}

/// `\char"0391` or `\char913`: the character with that code point.
fn char_code(
    chars: &mut core::iter::Peekable<core::str::CharIndices<'_>>,
    at: usize,
    end: &mut usize,
    version: Version,
) -> Result<Tok, ParseError> {
    let hex = chars.peek().is_some_and(|&(_, c)| c == '"');
    if hex {
        chars.next();
    }
    let mut digits = String::new();
    while let Some(&(i, c)) = chars.peek() {
        if !(if hex {
            c.is_ascii_hexdigit()
        } else {
            c.is_ascii_digit()
        }) {
            break;
        }
        digits.push(c);
        *end = i + 1;
        chars.next();
    }
    let code = u32::from_str_radix(&digits, if hex { 16 } else { 10 }).ok();
    let character = code
        .and_then(char::from_u32)
        .ok_or(ParseError::UnknownCommand {
            name: "char".to_string(),
            at,
        })?;
    match Symbol::from_char(character).filter(|&s| version.contains(s)) {
        Some(s) if s.is("\\sqrt") => Ok(Tok::Sqrt),
        Some(s) => Ok(Tok::Sym(s)),
        None => Err(ParseError::UnsupportedCharacter { character, at }),
    }
}

/// What follows `\mathrm`, `\mathit` or `\operatorname`.
enum Wrapped {
    /// A braced function name, `\operatorname{sin}`, and the byte after `}`.
    Function(Symbol, usize),
    /// No word of two letters or more: `\mathrm{d}`, `\mathrm A`.
    Splice,
    /// Any other word, `\mathrm{abs}`: rejected, not read as letters.
    Word(String),
}

fn wrapped(source: &str, start: usize, version: Version) -> Wrapped {
    let rest = &source[start..];
    let open = rest.len() - rest.trim_start().len();
    let Some(inner) = rest[open..].strip_prefix('{') else {
        return Wrapped::Splice;
    };
    let Some(close) = inner.find('}') else {
        return Wrapped::Splice;
    };
    let word = inner[..close].trim();
    if word.len() >= 2 && word.bytes().all(|b| b.is_ascii_alphabetic()) {
        let function = Symbol::from_latex(&format!("\\{word}"))
            .filter(|s| s.class() == crate::SymbolClass::Function || s.is("\\lim"))
            .filter(|&s| version.contains(s));
        return match function {
            Some(symbol) => Wrapped::Function(symbol, start + open + 1 + close + 1),
            None => Wrapped::Word(word.to_string()),
        };
    }
    // `\mathrm{\Delta}` keeps its command; only plain words are names.
    let plain_word = !word.contains('\\')
        && word
            .as_bytes()
            .windows(2)
            .any(|w| w[0].is_ascii_alphabetic() && w[1].is_ascii_alphabetic());
    if plain_word {
        return Wrapped::Word(word.to_string());
    }
    Wrapped::Splice
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Until {
    End,
    Brace,
    Bracket,
}

struct Parser {
    tokens: Vec<(Tok, Range<usize>)>,
    pos: usize,
    len: usize,
}

impl Parser {
    fn peek(&self) -> Option<Tok> {
        self.tokens.get(self.pos).map(|t| t.0)
    }

    fn at(&self) -> usize {
        self.tokens.get(self.pos).map_or(self.len, |t| t.1.start)
    }

    fn span(&self) -> Range<usize> {
        self.tokens[self.pos].1.clone()
    }

    fn row(&mut self, until: Until, opened_at: usize, depth: usize) -> Result<Row, ParseError> {
        if depth > MAX_DEPTH {
            return Err(ParseError::TooDeep { at: opened_at });
        }
        let mut nodes = Vec::new();
        loop {
            let at = self.at();
            let Some(tok) = self.peek() else {
                if until == Until::End {
                    break;
                }
                return Err(ParseError::UnclosedGroup { at: opened_at });
            };
            match tok {
                Tok::Close => {
                    if until != Until::Brace {
                        return Err(ParseError::UnexpectedClose { at });
                    }
                    self.pos += 1;
                    break;
                }
                Tok::Sym(s) if until == Until::Bracket && s.is("]") => {
                    self.pos += 1;
                    break;
                }
                Tok::Sup | Tok::Sub => {
                    self.pos += 1;
                    let argument = self.argument(at, depth + 1)?;
                    let scripts = match nodes.last_mut() {
                        None => return Err(ParseError::ScriptWithoutBase { at }),
                        Some(Node::Fraction { .. }) => {
                            return Err(ParseError::ScriptOnFraction { at })
                        }
                        Some(Node::Symbol { scripts, .. })
                        | Some(Node::Root { scripts, .. })
                        | Some(Node::Decorated { scripts, .. }) => scripts,
                    };
                    let slot = if tok == Tok::Sup {
                        &mut scripts.sup
                    } else {
                        &mut scripts.sub
                    };
                    if slot.is_some() {
                        return Err(ParseError::DuplicateScript { at });
                    }
                    *slot = Some(argument);
                }
                Tok::Open => {
                    self.pos += 1;
                    let group = self.row(Until::Brace, at, depth + 1)?;
                    nodes.extend(group.0);
                }
                Tok::Sizer => {
                    self.pos += 1;
                    match self.peek() {
                        Some(Tok::Dot) => self.pos += 1,
                        Some(Tok::Sym(s)) if s.class() == crate::SymbolClass::Delimiter => {
                            nodes.push(self.symbol(s));
                        }
                        _ => return Err(ParseError::BadDelimiter { at }),
                    }
                }
                Tok::Dot => return Err(ParseError::BadDelimiter { at }),
                Tok::Ignore => self.pos += 1,
                Tok::Sym(_) | Tok::Frac | Tok::Sqrt | Tok::Decorate(_) | Tok::Bold => {
                    nodes.push(self.atom(depth)?)
                }
            }
        }
        if nodes.is_empty() {
            return Err(if until == Until::End {
                ParseError::Empty
            } else {
                ParseError::EmptyGroup { at: opened_at }
            });
        }
        Ok(Row(nodes))
    }

    fn symbol(&mut self, symbol: Symbol) -> Node {
        let span = self.span();
        self.pos += 1;
        Node::Symbol {
            symbol,
            scripts: Scripts::default(),
            span: Some(span),
        }
    }

    /// A symbol, a fraction or a root. The current token must start one.
    fn atom(&mut self, depth: usize) -> Result<Node, ParseError> {
        let at = self.at();
        if depth > MAX_DEPTH {
            return Err(ParseError::TooDeep { at });
        }
        match self.peek() {
            Some(Tok::Sym(s)) => Ok(self.symbol(s)),
            Some(Tok::Frac) => {
                let span = self.span();
                self.pos += 1;
                let numerator = self.argument(at, depth + 1)?;
                let denominator = self.argument(at, depth + 1)?;
                Ok(Node::Fraction {
                    numerator,
                    denominator,
                    span: Some(span),
                })
            }
            Some(Tok::Sqrt) => {
                let span = self.span();
                self.pos += 1;
                let index = match self.peek() {
                    Some(Tok::Sym(s)) if s.is("[") => {
                        let open = self.at();
                        self.pos += 1;
                        Some(self.row(Until::Bracket, open, depth + 1)?)
                    }
                    _ => None,
                };
                let radicand = self.argument(at, depth + 1)?;
                Ok(Node::Root {
                    index,
                    radicand,
                    scripts: Scripts::default(),
                    span: Some(span),
                })
            }
            Some(Tok::Decorate(_) | Tok::Bold) => {
                let span = self.span();
                let decoration = match self.peek() {
                    Some(Tok::Decorate(d)) => d,
                    _ => symbol("\\overrightarrow"),
                };
                self.pos += 1;
                let body = self.argument(at, depth + 1)?;
                Ok(decorated(decoration, body, span))
            }
            _ => Err(ParseError::MissingArgument { at }),
        }
    }

    /// A braced group or a single atom.
    fn argument(&mut self, command_at: usize, depth: usize) -> Result<Row, ParseError> {
        match self.peek() {
            Some(Tok::Open) => {
                let at = self.at();
                self.pos += 1;
                self.row(Until::Brace, at, depth)
            }
            Some(Tok::Sym(_) | Tok::Frac | Tok::Sqrt | Tok::Decorate(_) | Tok::Bold) => {
                Ok(Row(vec![self.atom(depth)?]))
            }
            _ => Err(ParseError::MissingArgument {
                at: if self.pos < self.tokens.len() {
                    self.at()
                } else {
                    command_at
                },
            }),
        }
    }
}

/// A decoration node, with the v2 input rules: a bold letter under an arrow
/// is the arrow's letter (`\vec{\mathbf{u}}`), and `\vec{i}`, `\vec{j}` are
/// the dotless unit vectors.
fn decorated(decoration: Symbol, mut body: Row, span: Range<usize>) -> Node {
    if decoration.is("\\overrightarrow") {
        if let [Node::Decorated {
            decoration: inner,
            body: inner_body,
            scripts,
            ..
        }] = body.0.as_slice()
        {
            if *inner == decoration && scripts.is_empty() {
                body = inner_body.clone();
            }
        }
        if let [Node::Symbol {
            symbol: letter,
            scripts,
            ..
        }] = body.0.as_mut_slice()
        {
            if scripts.is_empty() && (letter.is("i") || letter.is("j")) {
                *letter = symbol(if letter.is("i") { "\\imath" } else { "\\jmath" });
            }
        }
    }
    Node::Decorated {
        decoration,
        body,
        scripts: Scripts::default(),
        span: Some(span),
    }
}

/// v2: a superscript made only of primes, `f^\prime` or `f^{\prime\prime}`,
/// becomes primes after its base, as handwriting is read: `f '`.
fn inline_primes(row: Row) -> Row {
    fn scripts(s: Scripts) -> Scripts {
        Scripts {
            sub: s.sub.map(inline_primes),
            sup: s.sup.map(inline_primes),
        }
    }
    fn only_primes(row: &Row) -> bool {
        row.0.iter().all(|n| {
            matches!(n, Node::Symbol { symbol, scripts, .. } if symbol.is("'") && scripts.is_empty())
        })
    }
    let mut out = Vec::with_capacity(row.0.len());
    for node in row.0 {
        let (node, primes) = match node {
            Node::Symbol {
                symbol,
                scripts: s,
                span,
            } => {
                let mut s = scripts(s);
                let primes = s.sup.take_if(|sup| only_primes(sup));
                (
                    Node::Symbol {
                        symbol,
                        scripts: s,
                        span,
                    },
                    primes,
                )
            }
            Node::Root {
                index,
                radicand,
                scripts: s,
                span,
            } => {
                let mut s = scripts(s);
                let primes = s.sup.take_if(|sup| only_primes(sup));
                let node = Node::Root {
                    index: index.map(inline_primes),
                    radicand: inline_primes(radicand),
                    scripts: s,
                    span,
                };
                (node, primes)
            }
            Node::Decorated {
                decoration,
                body,
                scripts: s,
                span,
            } => {
                let mut s = scripts(s);
                let primes = s.sup.take_if(|sup| only_primes(sup));
                let node = Node::Decorated {
                    decoration,
                    body: inline_primes(body),
                    scripts: s,
                    span,
                };
                (node, primes)
            }
            Node::Fraction {
                numerator,
                denominator,
                span,
            } => {
                let node = Node::Fraction {
                    numerator: inline_primes(numerator),
                    denominator: inline_primes(denominator),
                    span,
                };
                (node, None)
            }
        };
        out.push(node);
        out.extend(primes.into_iter().flat_map(|p| p.0));
    }
    Row(out)
}

/// Read a formula in the current LaTeX subset, v2. Spans in the tree refer
/// to `source`.
pub fn parse(source: &str) -> Result<Row, ParseError> {
    parse_version(source, Version::CURRENT)
}

/// Read a formula in the LaTeX subset of `version`, as that version
/// specifies it: v1 rejects the symbols and commands of v2 and keeps
/// `f ^ { ' }` for `f^\prime`.
pub fn parse_version(source: &str, version: Version) -> Result<Row, ParseError> {
    let tokens = tokenize(source, version)?;
    let mut parser = Parser {
        tokens,
        pos: 0,
        len: source.len(),
    };
    let row = parser.row(Until::End, 0, 0)?;
    Ok(if version >= Version::V2 {
        inline_primes(row)
    } else {
        row
    })
}

/// Canonical LaTeX: one space-separated token sequence per layout.
pub fn canonical(row: &Row) -> String {
    let mut out = Vec::new();
    write_row(row, &mut out);
    out.join(" ")
}

/// Read `source` and write it back in canonical form.
pub fn normalize(source: &str) -> Result<String, ParseError> {
    parse(source).map(|row| canonical(&row))
}

/// [`normalize`] under the rules of `version`.
pub fn normalize_version(source: &str, version: Version) -> Result<String, ParseError> {
    parse_version(source, version).map(|row| canonical(&row))
}

fn write_group(row: &Row, out: &mut Vec<&'static str>) {
    out.push("{");
    write_row(row, out);
    out.push("}");
}

fn write_scripts(scripts: &Scripts, out: &mut Vec<&'static str>) {
    if let Some(sub) = &scripts.sub {
        out.push("_");
        write_group(sub, out);
    }
    if let Some(sup) = &scripts.sup {
        out.push("^");
        write_group(sup, out);
    }
}

fn write_row(row: &Row, out: &mut Vec<&'static str>) {
    for node in &row.0 {
        match node {
            Node::Symbol {
                symbol, scripts, ..
            } => {
                out.push(symbol.latex());
                write_scripts(scripts, out);
            }
            Node::Fraction {
                numerator,
                denominator,
                ..
            } => {
                out.push("\\frac");
                write_group(numerator, out);
                write_group(denominator, out);
            }
            Node::Root {
                index,
                radicand,
                scripts,
                ..
            } => {
                out.push("\\sqrt");
                if let Some(index) = index {
                    // A closing bracket inside the index must be braced.
                    out.push("[");
                    for node in &index.0 {
                        let bracket = matches!(node, Node::Symbol { symbol, .. } if symbol.is("]"));
                        if bracket {
                            out.push("{");
                        }
                        write_row(&Row(vec![node.clone()]), out);
                        if bracket {
                            out.push("}");
                        }
                    }
                    out.push("]");
                }
                write_group(radicand, out);
                write_scripts(scripts, out);
            }
            Node::Decorated {
                decoration,
                body,
                scripts,
                ..
            } => {
                // One arrow in ink, two spellings: `\vec` over one symbol.
                let arrow = decoration.is("\\overrightarrow");
                out.push(if arrow && body.symbol_count() == 1 {
                    "\\vec"
                } else {
                    decoration.latex()
                });
                write_group(body, out);
                write_scripts(scripts, out);
            }
        }
    }
}
