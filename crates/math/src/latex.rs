//! Reader and canonical writer for the LaTeX subset v1.

use core::fmt;
use core::ops::Range;

use crate::tree::{Node, Row, Scripts};
use crate::vocabulary::Symbol;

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
}

fn command(name: &str, at: usize) -> Result<Tok, ParseError> {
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

fn tokenize(source: &str) -> Result<Vec<(Tok, Range<usize>)>, ParseError> {
    let mut tokens = Vec::new();
    let mut chars = source.char_indices().peekable();
    let mut previous_sizer = false;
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
                match name.as_str() {
                    "char" => char_code(&mut chars, at, &mut end)?,
                    "doubleprime" => double_prime(&mut tokens, at..end),
                    "mathrm" | "mathit" | "operatorname" => match wrapped(source, end) {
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
                    _ => command(&name, at)?,
                }
            }
            '″' => double_prime(&mut tokens, at..end),
            c => match Symbol::from_char(c) {
                Some(s) if s.is("\\sqrt") => Tok::Sqrt,
                Some(s) => Tok::Sym(s),
                None => return Err(ParseError::UnsupportedCharacter { character: c, at }),
            },
        };
        previous_sizer = tok == Tok::Sizer;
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
    match Symbol::from_char(character) {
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

fn wrapped(source: &str, start: usize) -> Wrapped {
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
            .filter(|s| s.class() == crate::SymbolClass::Function || s.is("\\lim"));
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
                        Some(Node::Symbol { scripts, .. }) | Some(Node::Root { scripts, .. }) => {
                            scripts
                        }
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
                Tok::Sym(_) | Tok::Frac | Tok::Sqrt => nodes.push(self.atom(depth)?),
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
            Some(Tok::Sym(_) | Tok::Frac | Tok::Sqrt) => Ok(Row(vec![self.atom(depth)?])),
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

/// Read a formula in the LaTeX subset v1. Spans in the tree refer to `source`.
pub fn parse(source: &str) -> Result<Row, ParseError> {
    let tokens = tokenize(source)?;
    let mut parser = Parser {
        tokens,
        pos: 0,
        len: source.len(),
    };
    parser.row(Until::End, 0, 0)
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
        }
    }
}
