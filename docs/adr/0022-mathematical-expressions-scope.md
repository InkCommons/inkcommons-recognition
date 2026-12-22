# 0022 · Handwritten mathematical expressions in scope

- Status: accepted
- Date: 2026-12-18
- Task: [M8.0 · #98](https://github.com/InkCommons/inkcommons-recognition/issues/98)

## Context

The [roadmap](../../ROADMAP.md#out-of-scope-for-now) excludes handwritten
mathematics beyond detecting that a region is mathematical.
[Page analysis](0013-page-analysis.md) already returns maths regions as
lists of page stroke ordinals, starting with large stacked fractions, and
gives only text lines to the line recogniser. School and university notes
mix prose and formulas. A formula left as unread ink cannot be searched,
copied as LaTeX or rendered next to the ink.

The [line model](0009-bilstm-ctc-format.md) reads one left-to-right
character sequence. A formula is two-dimensional: a fraction, an exponent,
a root or the limits of a sum have no single reading order. Neither
[result v1](0003-recognition-result-v1.md) nor
[result v2](0020-recognition-result-v2.md) can express that structure.

Two candidate corpora were registered in [`data/datasets.toml`](../../data/datasets.toml)
with status `reviewing`. `crohme` (ICDAR 2023, CC BY-NC-SA 3.0) has traces,
LaTeX, MathML and symbol label graphs. `mathwriting` (2024, CC BY-NC-SA 4.0,
with CC BY-SA 4.0 terms for Wikipedia-derived LaTeX) has expression-level
LaTeX. Both prohibit commercial use and require share-alike.

The [online survey](../research/online-hwr-survey.md) records a Transformer
with CTC of 35M parameters reaching 60% exact match on MathWriting. The
[research preview](../models/m2.5-research-preview.md) runs in a browser
with a safetensors file under 1 MB. The two are two orders of magnitude apart.

## Decision

### 1. Scope

Bring online recognition of handwritten mathematical expressions into scope
as milestone M8. It runs on the strokes of one maths region selected by
[page analysis](0013-page-analysis.md) or by the user. Its output is a
separate annotation. Every recognised symbol references the strokes, or
point ranges within strokes, that form it. No trace is rewritten, reordered
or dropped, including strokes the recogniser cannot explain.

The initial scope is secondary-school and first-year university mathematics:

| Family | In scope |
| --- | --- |
| Digits and letters | `0` to `9`, Latin `a` to `z` and `A` to `Z` |
| Greek | Common lower case (α β γ δ ε θ λ μ π ρ σ τ φ ω) and Δ Σ Π Ω |
| Operators | `+ − ± × ÷ · /`, prime, factorial |
| Relations | `= ≠ < > ≤ ≥ ≈`, `→` in limits |
| Delimiters | `( ) [ ] { } \|` |
| Large operators | `√` with optional index, `∑ ∏ ∫` with limits, `lim` with a subscript, `∞` |
| Punctuation | `,` `.` |
| Named functions | `sin cos tan log ln exp` and `lim`, each one symbol: written cursive, a name is often a single stroke, and a stroke belongs to one symbol |

| Structure | Relation in the symbol label graph |
| --- | --- |
| Horizontal sequence | Right |
| Exponent, index | Superscript, Subscript |
| Fraction, limits of large operators | Above, Below |
| Radicand | Inside |

These six relations are the ones used by CROHME label graphs, so results stay
comparable with published work. M8.3 fixes the exact symbol list and checks
it against the CROHME class list. Matrices, systems and `cases`, arrays,
multi-line derivations, accents and vector arrows, text inside formulas,
chemistry and commutative diagrams are deferred. Each extension needs a task
with its own vocabulary and evaluation.

### 2. Architecture direction

Start with a structural recogniser:

1. segment strokes into symbols,
2. classify symbols,
3. classify spatial relations between symbol pairs,
4. parse globally (two-dimensional grammar or maximum spanning tree over the
   symbol graph) into a symbol label graph, then convert it to LaTeX and
   MathML with n best hypotheses.

Steps 1 to 3 may share a recurrent encoder over strokes, in the spirit of the
current line model. This keeps the symbol to stroke link, explains each
decision, allows a user to correct one symbol at a time, and fits the size
of models that already run in WebAssembly. Encoder-decoder models (BTTR,
CoMER, TAMER, ICAL, PosFormer and the MathWriting baselines) are numerical
references in the M8.1 survey, not dependencies. If M8.1 finds an
architecture clearly better under the same constraints, propose it in a new
ADR instead of changing direction in a task.

All recognition-time code is Rust that builds for `wasm32-unknown-unknown`,
without C or C++ dependencies, threads, file system or network access in
`crates/recognizer`. Training is Julia in `ml/`, weights are exchanged as
safetensors with numerical parity tests. The maths recogniser ships as a
separate WebAssembly export or package, so the size of the
[line package](0010-wasm-package.md) does not change.

### 3. Data and licences

Train first on synthetic maths ink, and build it before any model. No
real maths corpus is approved, and the known ones prohibit commercial
use, so every early M8 model depends on it. It also
gives exact ground truth: which strokes form each symbol and how symbols
relate.

Handwritten formulas belong to the `inkcommons-cursive` engine (M8.5a):
symbol paths with several stroke orders, and the 2D layout of a formula
from the LaTeX subset of M8.3, returning per-symbol stroke indices and
relations. Writing a formula by hand has value of its own, for display
and teaching stroke order in the editors, so it does not live in a
training tool. The engine still never depends on a model. This repository
requests that work through an issue and does not change the engine.

`crates/synth` (M8.5b) samples formulas, calls the engine, applies
augmentations (size, slant, spacing, baseline drift, stroke order), shards
the output, and writes label graphs and manifests. Formula sources need
licences that allow commercial use, like the texts of `data/texts.toml`:
a seeded grammar over the M8.3 subset, formulas written for this project,
or CC0 and CC BY sources. Wikipedia formulas (CC BY-SA) need maintainer
review before use.

Amended 2026-12-19 (maintainer review of formula text sources). These
sources are accepted for training formula models and language-model priors.
Each enters `data/texts.toml` or a separate formula register as a
`[[source]]` once its extracted file and hash exist:

| Source | Licence | Evidence |
| --- | --- | --- |
| Grammars and formulas written for this project | MIT | this repository |
| MATH competition problems | MIT | <https://github.com/hendrycks/math/blob/main/LICENSE> |
| Mathematics dataset generator (synthetic expressions) | Apache-2.0 | <https://github.com/google-deepmind/mathematics_dataset/blob/master/LICENSE> |
| arXiv papers, only those whose own licence is CC0 or CC BY | per paper | <https://info.arxiv.org/help/license/index.html> |
| Open textbooks under CC BY 4.0, first editions only, checked book by book | CC BY 4.0 | <https://openstax.org/subjects/math> |
| Wikipedia formulas | CC BY-SA 4.0 | <https://en.wikipedia.org/wiki/Wikipedia:Copyrights> |
| Mathematics question-and-answer site dumps | CC BY-SA 2.5, 3.0 or 4.0 by post date | <https://math.stackexchange.com/help/licensing> |

Non-commercial sources stay excluded: MathPile, Project Euler, and the
textbook calculus volumes and second editions under CC BY-NC-SA. Each
source keeps its licence, URL and check date in its register entry.

**Share-alike artefacts.** Anything derived from CC BY-SA text, such as
a LaTeX n-gram prior or a fine-tuned scorer, is distributed under
CC BY-SA 4.0 with attribution to its sources. It ships as a separate file
from the MIT model weights and never inside them. Every such artefact has
a permissive-only variant built from the MIT, Apache-2.0, CC0 and CC BY
sources alone, so the product can choose which one to load. Model cards
name the variant and list its sources. The pretrained models used to
build these artefacts are recorded in `data/models.toml`.

**Maths models must allow commercial use** (maintainer requirement,
2026-12-17). Training, tuning, model selection and the evaluation reported
in a model card use only data whose entry in `data/datasets.toml` is
approved and allows commercial use. `crohme` and `mathwriting` prohibit it,
so the maintainer rejected both on 2026-12-18. They are not downloaded or
used in this project, for training, evaluation or comparison. Their
published results may be cited from papers.

Real maths ink with commercial terms comes from two places:

- corpora found by the licence audit of M8.1, entered as `candidate` and
  approved one by one. A first lead is the Detexify and HWRT collection of
  isolated symbols with stroke order, published under the ODbL. Its terms,
  including share-alike on derived databases, must be checked before use;
- maths prompts in the volunteer contribution protocol (M1.5), under a
  licence that allows commercial use.

Report maths corpora separately and never mix them into prose character or
word error rates.

Seshat (C++, GPLv3) may be built and run outside the repository to compare
results. Its code, binaries and calls stay out of the repository.

### 4. Contracts

This decision changes no shared contract. M8.2 proposes a maths result
contract in its own ADR, shared with `inkcommons-core`: symbols with stroke
spans, relations, the label graph, LaTeX and MathML, and several scored
hypotheses, plus the InkML profile extension that stores it. No code that
depends on that contract is written before the ADR is accepted.

### 5. Layout and meaning

Keep two levels of output apart.

**Layout** is what the ink shows: which strokes form which symbol and where
each symbol sits relative to the others. The symbol label graph is the
reference at this level, because it is the only representation that keeps
the link to strokes. LaTeX in the canonical form of M8.3 and Presentation
MathML are projections of it. Presentation MathML targets the MathML Core
subset that browsers render natively. Every hypothesis carries the label
graph and both projections.

**Meaning** is what the formula denotes. Content MathML, OpenMath and MathJSON
describe operations instead of positions:

- Strict Content MathML names each operator by an OpenMath Content
  Dictionary symbol, such as `arith1#plus`, `relation1#eq`, `calculus1#int`
  or `limit1#limit`. The pair of dictionary and name is a stable identifier
  shared by both standards.
- MathJSON, from the CortexJS project, writes expressions as JSON arrays such
  as `["Add", 1, "x"]`. It is the format of MathLive and the Compute Engine.
  `inkcommons-core` already embeds MathLive for its equation dialog, so this
  is the format closest to the editors.

The ink alone does not settle meaning. `f(x)` can be an application or a
product, `dx` an integration variable or two factors, `sin⁻¹` an inverse or a
reciprocal power, `|x|` an absolute value or a divisor bar. A semantic export
is therefore a separate optional stage after parsing. It may return several
interpretations or abstain, and it never replaces the layout or its stroke
links. The recognised label graph stays the editable source.

M8.1 surveys these formats, their versions, their mappings to and from LaTeX
and their licences. M8.2 makes the label graph, LaTeX and Presentation MathML
mandatory in the contract, and decides whether to reserve an optional field
for a semantic export. Semantic export itself is task M8.13. It is generated
in Rust from the label graph, through a table of OpenMath symbols with their
MathJSON and Content MathML spellings. It adds no JavaScript dependency to the
recogniser.

### 6. Proposed milestone

The coordinator may copy this table into `ROADMAP.md` under a new heading
"M8 · Mathematics", with status `todo`. Generation comes first: M8.3 and
M8.5a do not wait for the shared contract of M8.2.

| ID | Task | Where | Depends on |
| --- | --- | --- | --- |
| M8.0 | Scope ADR: initial symbols and structures, architecture direction, data rules, milestone | here `docs/adr/` | |
| M8.1 | Survey of online mathematical expression recognition: structural and encoder-decoder approaches, published sizes and accuracies on CROHME 2014, 2016, 2019 and 2023 and on MathWriting, Rust and WebAssembly feasibility, open engines and their licences, licence audit of real maths ink corpora for commercial use, output formats (LaTeX, Presentation and Content MathML, OpenMath Content Dictionaries, MathJSON) | here `docs/research/` | M8.0 |
| M8.2 | Maths result contract: symbols with stroke spans, relations, label graph, LaTeX, Presentation MathML, scored hypotheses, place of an optional semantic export. ADR, JSON schema, Rust and Julia types, examples, InkML profile extension, shared with `inkcommons-core` | here `docs/spec/`, `schema/`, `crates/`, `ml/` | M8.0 |
| M8.3 | Symbol and relation vocabulary, LaTeX subset accepted as input and its canonical form (one spelling per formula), ground truth label graph format compatible with CROHME `.lg` files. Internal formats only, no shared contract | here `docs/spec/`, `crates/` | M8.0 |
| M8.4 | Metrics in Rust: expression rate exact and within one or two errors, segmentation, symbol and relation scores on label graphs, checked by hand against the lgeval definitions | here `crates/eval`, `docs/` | M8.2, M8.3 |
| M8.5a | Handwritten formulas in the engine: paths for every M8.3 symbol with several stroke orders, 2D layout from the M8.3 LaTeX subset (exponents, indices, fractions, limits, radicands), per-symbol stroke indices and relations, seeded variation | `inkcommons-cursive` | M8.3 |
| M8.5b | Synthetic maths corpus: formula sampling with licences, engine calls, augmentation (size, slant, spacing, baseline drift, stroke order), sharding, InkML with label graphs and manifests | here `crates/synth` | M8.5a |
| M8.6 | Loaders for approved real maths ink that allows commercial use (corpora from the M8.1 audit, volunteer maths ink), with deterministic splits and label graphs where available | here `crates/corpora` | M8.3, approval of at least one such source |
| M8.7 | Isolated symbol classifier trained on synthetic ink | here `ml/` | M8.5b |
| M8.8 | Stroke model for segmentation, symbol and relation classes, safetensors export, Rust parity tests | here `ml/`, `crates/` | M8.7 |
| M8.9 | Global parsing in Rust from candidate graph to label graph, LaTeX and MathML, n best | here `crates/` | M8.8 |
| M8.10 | WebAssembly build, size and latency budget per formula, connection to M5.2 maths regions | here `crates/` | M8.9 |
| M8.11 | Experiments: synthetic only, real only, mixed, on commercially usable real ink, with M8.4 metrics per corpus | here `eval/` | M8.6, M8.9 |
| M8.12 | Model card with licences and evidence that every training and evaluation source allows commercial use, integration issues for `inkcommons-core`, `inkcommons-plugin` and `inkcommons-obsidian` (MathJax rendering next to the ink, per-symbol correction, opening a hypothesis in the MathLive equation dialog) | here `docs/models/`, issues | M8.11 |
| M8.13 | Semantic export from the label graph: Strict Content MathML with OpenMath Content Dictionary symbols and MathJSON, several interpretations or abstention on ambiguity, tested on hand-built cases | here `crates/`, `docs/spec/` | M8.2, M8.9 |
| M8.14 | Maths prompts for volunteer contributions under the M1.5 protocol, with a licence that allows commercial use and per-symbol confirmation by the writer | here `docs/`, capture page | M1.5, M8.3 |

Note (2026-12-20): in the ROADMAP the model card task above is now M8.16;
M8.12 names the maths vocabulary v2 run (ADR 0039, `eval/thresholds/m8.12.toml`).

**Exit criteria:** a synthetic-only maths model runs in a browser on M5.2
regions with known label graph and expression rates, and the same metrics
on at least one approved real maths test set that allows commercial use.

Proposed research questions, numbered after the existing ones:

| ID | Question |
| --- | --- |
| RQ7 | How far does a model trained only on synthetic maths ink carry on real maths ink that allows commercial use, measured by expression rate and label graph scores? |
| RQ8 | How much commercially usable real maths ink, such as isolated symbols or volunteer formulas, closes the gap to a model trained on real data only, and does symbol or structure error dominate what remains? |
| RQ9 | Does writer adaptation (M5.1) also reduce errors on mathematical symbols, and can a confirmed text sample adapt the symbol classifier? |
| RQ10 | Under a browser budget, how close can a structural recogniser come to published encoder-decoder results while keeping symbol to stroke links? |

Replace the roadmap's out-of-scope line with: "Handwritten mathematics beyond
the M8 initial scope: matrices, systems, arrays and diagrams."

## Consequences

- Mathematics becomes a third recognition track next to text lines and
  images. It reuses the InkML reader, preprocessing ideas, the WebAssembly
  packaging pattern, the dataset register and the evaluation tooling, but
  not the CTC decoder or the text result contracts.
- Until a real source with commercial terms is approved, every M8 model and
  measurement is synthetic. RQ7 and RQ8 stay open and M8.6 and M8.11 stay
  blocked. Real maths ink with stroke-level labels and commercial terms is
  scarce, so volunteer collection (M8.14) may be the main real source.
- Published CROHME and MathWriting results can be cited from papers, but
  InkCommons models are never measured on those corpora, so comparison
  with published work (RQ10) stays indirect.
- The critical path runs through the engine: M8.0, M8.3, M8.5a, M8.5b,
  then M8.7. M8.1 and M8.2 run in parallel. No symbol paths are drawn in
  this repository as a workaround. The engine's existing digits, operators
  and Greek letters are a starting point. It has no 2D layout today.
- Handwritten formulas from the engine can reach editors and the website
  independently of recognition, for display and stroke order teaching.
- M8.2 changes a contract shared with `inkcommons-core`. It cannot run in
  parallel with another contract task and waits for its ADR before code.
- Editors receive layout they can always render and correct. Meaning is an
  optional, possibly ambiguous extra. A computer algebra use needs M8.13 and
  must handle abstentions.
- Page analysis may need a better maths detector than stacked fractions
  before M8.10 is useful on real pages. That remains M5.2 work.
