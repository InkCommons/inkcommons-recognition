//! Symbol vocabularies v1 and v2. See `docs/spec/math-vocabulary.md`.
//!
//! v2 (ADR 0039) is a superset of v1: the 118 symbols of v1 keep their
//! order and spellings, and the 64 symbols of v2 follow them (55 at first,
//! then the 9 of amendment 1, appended before any v2 model existed).

use core::fmt;

/// Broad family of a symbol, used for sampling and reporting.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SymbolClass {
    Digit,
    Latin,
    Greek,
    Operator,
    Relation,
    Delimiter,
    LargeOperator,
    Function,
    Punctuation,
    /// v2: a mark over or under a group, `\overrightarrow`, `\overline`.
    Decoration,
    /// v2: quantifiers and negation, `\forall \exists \nexists \neg`.
    Logic,
    /// v2 (amendment 1): the blackboard-bold number sets `\mathbb{N}` to
    /// `\mathbb{C}`. Operands like letters, but never a variable name; their
    /// scripts may be a lone sign or `*` (`\mathbb{R}_{+}^{*}`).
    Set,
}

/// A version of the vocabulary. Each version is a prefix of the next one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Version {
    /// 118 symbols, `inkcommons-math/1`.
    V1,
    /// 182 symbols, `inkcommons-math/2` (ADR 0039 and its amendment 1).
    V2,
}

impl Version {
    /// Every version, oldest first.
    pub const ALL: [Version; 2] = [Version::V1, Version::V2];
    /// The version read and written by default.
    pub const CURRENT: Version = Version::V2;

    /// Number of symbols.
    pub fn len(self) -> usize {
        match self {
            Version::V1 => 118,
            Version::V2 => VOCABULARY.len(),
        }
    }

    /// Never true: kept for the `len` convention.
    pub fn is_empty(self) -> bool {
        false
    }

    /// Name in results and manifests, `inkcommons-math/1`.
    pub fn name(self) -> &'static str {
        match self {
            Version::V1 => "inkcommons-math/1",
            Version::V2 => "inkcommons-math/2",
        }
    }

    pub fn from_name(name: &str) -> Option<Version> {
        Version::ALL.into_iter().find(|v| v.name() == name)
    }

    /// The version with exactly `len` symbols, such as a model's class count.
    pub fn from_len(len: usize) -> Option<Version> {
        Version::ALL.into_iter().find(|v| v.len() == len)
    }

    /// The symbols of this version, in vocabulary order.
    pub fn symbols(self) -> impl Iterator<Item = Symbol> {
        (0..self.len()).map(|i| Symbol(i as u8))
    }

    pub fn contains(self, symbol: Symbol) -> bool {
        symbol.index() < self.len()
    }

    /// The oldest version that has `symbol`.
    pub fn of(symbol: Symbol) -> Version {
        Version::ALL
            .into_iter()
            .find(|v| v.contains(symbol))
            .expect("every symbol is in the current version")
    }
}

/// One entry of the vocabulary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SymbolInfo {
    /// Canonical LaTeX token. It is also the symbol label in label graphs.
    pub latex: &'static str,
    /// Unicode text for display.
    pub text: &'static str,
    pub class: SymbolClass,
}

const fn s(latex: &'static str, text: &'static str, class: SymbolClass) -> SymbolInfo {
    SymbolInfo { latex, text, class }
}

use SymbolClass::*;

/// The vocabulary in a fixed order. The index of an entry never changes:
/// v1 is the first 118 entries, v2 all of them.
pub static VOCABULARY: &[SymbolInfo] = &[
    s("0", "0", Digit),
    s("1", "1", Digit),
    s("2", "2", Digit),
    s("3", "3", Digit),
    s("4", "4", Digit),
    s("5", "5", Digit),
    s("6", "6", Digit),
    s("7", "7", Digit),
    s("8", "8", Digit),
    s("9", "9", Digit),
    s("a", "a", Latin),
    s("b", "b", Latin),
    s("c", "c", Latin),
    s("d", "d", Latin),
    s("e", "e", Latin),
    s("f", "f", Latin),
    s("g", "g", Latin),
    s("h", "h", Latin),
    s("i", "i", Latin),
    s("j", "j", Latin),
    s("k", "k", Latin),
    s("l", "l", Latin),
    s("m", "m", Latin),
    s("n", "n", Latin),
    s("o", "o", Latin),
    s("p", "p", Latin),
    s("q", "q", Latin),
    s("r", "r", Latin),
    s("s", "s", Latin),
    s("t", "t", Latin),
    s("u", "u", Latin),
    s("v", "v", Latin),
    s("w", "w", Latin),
    s("x", "x", Latin),
    s("y", "y", Latin),
    s("z", "z", Latin),
    s("A", "A", Latin),
    s("B", "B", Latin),
    s("C", "C", Latin),
    s("D", "D", Latin),
    s("E", "E", Latin),
    s("F", "F", Latin),
    s("G", "G", Latin),
    s("H", "H", Latin),
    s("I", "I", Latin),
    s("J", "J", Latin),
    s("K", "K", Latin),
    s("L", "L", Latin),
    s("M", "M", Latin),
    s("N", "N", Latin),
    s("O", "O", Latin),
    s("P", "P", Latin),
    s("Q", "Q", Latin),
    s("R", "R", Latin),
    s("S", "S", Latin),
    s("T", "T", Latin),
    s("U", "U", Latin),
    s("V", "V", Latin),
    s("W", "W", Latin),
    s("X", "X", Latin),
    s("Y", "Y", Latin),
    s("Z", "Z", Latin),
    s("\\alpha", "α", Greek),
    s("\\beta", "β", Greek),
    s("\\gamma", "γ", Greek),
    s("\\delta", "δ", Greek),
    s("\\epsilon", "ε", Greek),
    s("\\theta", "θ", Greek),
    s("\\lambda", "λ", Greek),
    s("\\mu", "μ", Greek),
    s("\\pi", "π", Greek),
    s("\\rho", "ρ", Greek),
    s("\\sigma", "σ", Greek),
    s("\\tau", "τ", Greek),
    s("\\phi", "φ", Greek),
    s("\\omega", "ω", Greek),
    s("\\Delta", "Δ", Greek),
    s("\\Sigma", "Σ", Greek),
    s("\\Pi", "Π", Greek),
    s("\\Omega", "Ω", Greek),
    s("+", "+", Operator),
    s("-", "−", Operator),
    s("\\pm", "±", Operator),
    s("\\times", "×", Operator),
    s("\\div", "÷", Operator),
    s("\\cdot", "·", Operator),
    s("/", "/", Operator),
    s("!", "!", Operator),
    s("'", "′", Operator),
    s("=", "=", Relation),
    s("\\neq", "≠", Relation),
    s("<", "<", Relation),
    s(">", ">", Relation),
    s("\\leq", "≤", Relation),
    s("\\geq", "≥", Relation),
    s("\\approx", "≈", Relation),
    s("\\to", "→", Relation),
    s("(", "(", Delimiter),
    s(")", ")", Delimiter),
    s("[", "[", Delimiter),
    s("]", "]", Delimiter),
    s("\\{", "{", Delimiter),
    s("\\}", "}", Delimiter),
    s("|", "|", Delimiter),
    s("\\sqrt", "√", LargeOperator),
    s("\\sum", "∑", LargeOperator),
    s("\\prod", "∏", LargeOperator),
    s("\\int", "∫", LargeOperator),
    s("\\lim", "lim", LargeOperator),
    s("\\infty", "∞", LargeOperator),
    s("\\sin", "sin", Function),
    s("\\cos", "cos", Function),
    s("\\tan", "tan", Function),
    s("\\log", "log", Function),
    s("\\ln", "ln", Function),
    s("\\exp", "exp", Function),
    s(",", ",", Punctuation),
    s(".", ".", Punctuation),
    // v2 (ADR 0039). Vectors.
    s("\\overrightarrow", "→", Decoration),
    s("\\overleftarrow", "←", Decoration),
    s("\\lVert", "‖", Delimiter),
    s("\\rVert", "‖", Delimiter),
    s("\\wedge", "∧", Operator),
    s("\\perp", "⊥", Relation),
    s("\\imath", "ı", Latin),
    s("\\jmath", "ȷ", Latin),
    s(";", ";", Punctuation),
    // Logic and arrows.
    s("\\Rightarrow", "⇒", Relation),
    s("\\Leftarrow", "⇐", Relation),
    s("\\Leftrightarrow", "⇔", Relation),
    s("\\leftarrow", "←", Relation),
    s("\\leftrightarrow", "↔", Relation),
    s("\\exists", "∃", Logic),
    s("\\nexists", "∄", Logic),
    s("\\forall", "∀", Logic),
    s("\\neg", "¬", Logic),
    // Sets.
    s("\\in", "∈", Relation),
    s("\\notin", "∉", Relation),
    s("\\ni", "∋", Relation),
    s("\\not\\ni", "∌", Relation),
    s("\\cup", "∪", Operator),
    s("\\cap", "∩", Operator),
    s("\\subset", "⊂", Relation),
    s("\\subseteq", "⊆", Relation),
    s("\\complement", "∁", Operator),
    // Decorations.
    s("\\overline", "‾", Decoration),
    s("\\underline", "_", Decoration),
    // Calculus.
    s("\\partial", "∂", Operator),
    s("\\iint", "∬", LargeOperator),
    // Functions.
    s("\\arcsin", "arcsin", Function),
    s("\\arccos", "arccos", Function),
    s("\\arctan", "arctan", Function),
    // Punctuation.
    s(":", ":", Punctuation),
    // Greek.
    s("\\zeta", "ζ", Greek),
    s("\\eta", "η", Greek),
    s("\\iota", "ι", Greek),
    s("\\kappa", "κ", Greek),
    s("\\nu", "ν", Greek),
    s("\\xi", "ξ", Greek),
    s("\\upsilon", "υ", Greek),
    s("\\chi", "χ", Greek),
    s("\\psi", "ψ", Greek),
    s("\\vartheta", "ϑ", Greek),
    s("\\varpi", "ϖ", Greek),
    s("\\varrho", "ϱ", Greek),
    s("\\varsigma", "ς", Greek),
    s("\\Gamma", "Γ", Greek),
    s("\\Theta", "Θ", Greek),
    s("\\Lambda", "Λ", Greek),
    s("\\Xi", "Ξ", Greek),
    s("\\Upsilon", "Υ", Greek),
    s("\\Phi", "Φ", Greek),
    s("\\Psi", "Ψ", Greek),
    // Amendment 1 (2026-12-20): number sets, ℓ, the asterisk and arg.
    s("\\mathbb{N}", "ℕ", Set),
    s("\\mathbb{Z}", "ℤ", Set),
    s("\\mathbb{D}", "𝔻", Set),
    s("\\mathbb{Q}", "ℚ", Set),
    s("\\mathbb{R}", "ℝ", Set),
    s("\\mathbb{C}", "ℂ", Set),
    s("\\ell", "ℓ", Latin),
    s("*", "*", Operator),
    s("\\arg", "arg", Function),
];

/// A symbol of the vocabulary.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Symbol(u8);

/// Where `^` and `_` arguments of a symbol are placed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScriptPlacement {
    /// At the corners: relations `Sup` and `Sub`.
    Corner,
    /// Above and below the symbol: relations `Above` and `Below`.
    Limits,
}

impl Symbol {
    /// Every symbol in vocabulary order.
    pub fn all() -> impl Iterator<Item = Symbol> {
        (0..VOCABULARY.len()).map(|i| Symbol(i as u8))
    }

    /// Position in [`VOCABULARY`].
    pub fn index(self) -> usize {
        self.0 as usize
    }

    /// Symbol at a vocabulary position.
    pub fn from_index(index: usize) -> Option<Symbol> {
        (index < VOCABULARY.len()).then_some(Symbol(index as u8))
    }

    pub fn info(self) -> &'static SymbolInfo {
        &VOCABULARY[self.index()]
    }

    /// Canonical LaTeX token and label.
    pub fn latex(self) -> &'static str {
        self.info().latex
    }

    /// Unicode text for display.
    pub fn text(self) -> &'static str {
        self.info().text
    }

    pub fn class(self) -> SymbolClass {
        self.info().class
    }

    /// Symbol whose canonical LaTeX token is `token`. Aliases are not accepted
    /// here; the LaTeX reader maps them first.
    pub fn from_latex(token: &str) -> Option<Symbol> {
        VOCABULARY
            .iter()
            .position(|info| info.latex == token)
            .map(|i| Symbol(i as u8))
    }

    /// Symbol written as a single character in LaTeX source or Unicode text.
    pub fn from_char(c: char) -> Option<Symbol> {
        let token = match c {
            '−' | '–' => "-",
            '±' => "\\pm",
            '×' => "\\times",
            '÷' => "\\div",
            '·' | '⋅' => "\\cdot",
            '′' => "'",
            '≠' => "\\neq",
            '≤' => "\\leq",
            '≥' => "\\geq",
            '≈' => "\\approx",
            '→' => "\\to",
            '∞' => "\\infty",
            '∑' => "\\sum",
            '∏' => "\\prod",
            '∫' => "\\int",
            '√' => "\\sqrt",
            // Greek letters drawn like Latin ones.
            'Α' => "A",
            'Β' => "B",
            'Ε' => "E",
            'Ζ' => "Z",
            'Η' => "H",
            'Ι' => "I",
            'Κ' => "K",
            'Μ' => "M",
            'Ν' => "N",
            'Ο' => "O",
            'Ρ' => "P",
            'Τ' => "T",
            'Χ' => "X",
            'ο' => "o",
            // Other forms of v1 letters.
            'ϵ' => "\\epsilon",
            'ϕ' => "\\phi",
            // The asterisk operator of Unicode is the ASCII asterisk.
            '∗' => "*",
            _ => {
                if c.is_ascii() {
                    let mut buf = [0u8; 4];
                    return Symbol::from_latex(c.encode_utf8(&mut buf))
                        .filter(|s| s.latex().len() == 1);
                }
                // Greek letters of v1 and every v2 symbol written as one
                // character. Decorations are commands, and `‖` is read by
                // the LaTeX reader as an opening or closing norm bar.
                return VOCABULARY
                    .iter()
                    .enumerate()
                    .position(|(i, info)| {
                        (info.class == Greek || i >= Version::V1.len())
                            && info.class != Decoration
                            && info.class != Delimiter
                            && info.text.chars().eq([c])
                    })
                    .map(|i| Symbol(i as u8));
            }
        };
        Symbol::from_latex(token)
    }

    /// Placement of `^` and `_` arguments.
    pub fn script_placement(self) -> ScriptPlacement {
        match self.latex() {
            "\\sum" | "\\prod" | "\\lim" => ScriptPlacement::Limits,
            _ => ScriptPlacement::Corner,
        }
    }

    /// v2: the relation that links a decoration to the first symbol of
    /// the group it decorates, `Below` for marks over the group and `Above`
    /// for `\\underline`. `None` for every other symbol.
    pub fn decorated_by(self) -> Option<crate::Relation> {
        match self.latex() {
            "\\overrightarrow" | "\\overleftarrow" | "\\overline" => Some(crate::Relation::Below),
            "\\underline" => Some(crate::Relation::Above),
            _ => None,
        }
    }

    /// Whether `\\int`-like: corner scripts, and `Above` and `Below` limits
    /// accepted as the same layout.
    pub fn is_integral(self) -> bool {
        matches!(self.latex(), "\\int" | "\\iint")
    }

    /// Label in `.lg` files. Identical to [`Symbol::latex`] except for the
    /// comma, which is `COMMA` because fields are comma separated.
    pub fn lg_label(self) -> &'static str {
        match self.latex() {
            "," => "COMMA",
            other => other,
        }
    }

    /// Inverse of [`Symbol::lg_label`].
    pub fn from_lg_label(label: &str) -> Option<Symbol> {
        match label {
            "COMMA" => Symbol::from_latex(","),
            "," => None,
            other => Symbol::from_latex(other),
        }
    }

    pub(crate) fn is(self, token: &str) -> bool {
        self.latex() == token
    }
}

impl fmt::Display for Symbol {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.latex())
    }
}
