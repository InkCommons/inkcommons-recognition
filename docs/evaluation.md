# Evaluation protocol for French and English

Report **strict CER and WER** as the primary measures of transcription accuracy.
Report **lenient CER and WER** alongside them to show how much spelling,
typography and word boundaries affect the result. Lenient scoring can hide a
change in meaning such as French `ou` and `où`.

## Test sets and splits

- Use [approved data](data-policy.md). Give each writer a stable, pseudonymous
  key and assign the whole writer to train, validation or test. Keep that
  assignment across languages, sessions and corpora wherever identities can
  be linked. Keep derivatives and augmentations with their source. For
  synthetic ink, group by base hand across settings and seeds.
- Use an official split if it is writer-disjoint. Otherwise partition writer
  keys deterministically and record the algorithm, seed and proportions. Check
  for overlap before training. If writer identity cannot be verified, label
  those results exploratory and keep them outside the fixed benchmark.
- Freeze a versioned test manifest per language, corpus and origin (real or
  synthetic) with sample IDs, writer keys and reference version. Keep it
  under the same access controls as the data. Use validation for checkpoint
  selection, decoder tuning and early stopping. Never train or tune on the
  fixed test sets, including their transcripts. Version corrections and
  rescore all systems being compared.
- Score each manifest separately. Keep French and English results separate
  and always distinguish synthetic from real ink. Report the sample unit
  (e.g. word or line) and use the same boundaries for every system.

## Text normalisation

Apply the same rules to each reference and hypothesis, regardless of language.
Only the scorer's copies change. Preserve the original text and ink.

### Strict

1. Compose canonically equivalent Unicode sequences with NFC.
2. Map `‘`, `’` and `ʼ` (U+2018, U+2019, U+02BC) to ASCII `'`.
   Map `«`, `»`, `“` and `”` to ASCII `"`.
3. Trim Unicode whitespace and replace each internal run with one ASCII
   space. This includes tabs, no-break spaces (U+00A0), narrow no-break
   spaces (U+202F) and thin spaces (U+2009).

Keep case, accents, ligatures and punctuation. Spaces next to punctuation
still count, including the space before a French exclamation mark.

### Lenient

Start with the strict text and apply these steps in order.

1. Lowercase with Unicode's locale-independent mapping, decompose with NFD
   and remove all Unicode marks (general categories `M*`).
2. Expand `œ` to `oe` and `æ` to `ae`, including lowercased `Œ` and `Æ`.
3. Delete ASCII apostrophes so contractions and elisions stay together.
   Replace every other Unicode punctuation character (`P*`) with a space so
   adjacent words stay distinct. Keep digits and symbols such as `+` and `€`.
4. Trim and collapse whitespace again.

| Input | Strict | Lenient |
| --- | --- | --- |
| `L’été` | `L'été` | `lete` |
| `Don’t` | `Don't` | `dont` |
| `« Mon cœur ! »` | `" Mon cœur ! "` | `mon coeur` |
| `“Encyclopædia”` | `"Encyclopædia"` | `encyclopaedia` |
| `Jean-Paul,hello…world` | `Jean-Paul,hello…world` | `jean paul hello world` |

### Separator

The strict text with decimal separators folded: a comma, a point or the
LaTeX decimal comma `{,}` between two ASCII digits becomes `.`. The pages
show decimals in the page language (French `3,14`, English `3.14`, see the
[contribution protocol](data/contribution-protocol.md#input-method-and-readings))
and the reference is what was shown, so `0,25` read as `0.25` is a strict
error and no separator error. The difference between the strict and
separator rows counts those mismatches. Nothing else changes: other
punctuation, case and spaces are as in the strict variant (which already
reads the narrow no-break space U+202F of French thousands as a space).

| Input | Strict | Separator |
| --- | --- | --- |
| `3,14` | `3,14` | `3.14` |
| `0{,}25` | `0{,}25` | `0.25` |
| `a, b. 3, 1` | `a, b. 3, 1` | `a, b. 3, 1` |

## Metrics

For each sample and variant, compute Levenshtein distance with cost one per
insertion, deletion or substitution. Align samples independently.

| Rate | Units | Corpus calculation |
| --- | --- | --- |
| Character error rate (CER) | Unicode scalar values, including spaces | Total character edits / total reference characters |
| Word error rate (WER) | Nonempty whitespace-separated tokens | Total word edits / total reference words |

Use each variant's own normalised reference lengths. Sum counts before
dividing (micro-average). For instance, strict `été` against `ete` costs
2/3 characters and 1/1 words. Both lenient distances are zero.

Insertions can push a rate above 1. An empty reference contributes zero
units and all hypothesis units as insertions. If the total reference length
is zero, report 0 for zero edits and 1 otherwise. Keep the counts visible
so readers can identify this case.

## Scoring files

For a local synthetic split, `inkrec batch MODEL.safetensors CORPUS SPLIT OUT`
loads the adjacent `MODEL.alphabet.txt` and uses the model's feature settings
with greedy CTC. Supply a new output directory. It writes `refs.tsv` and
`hyps.tsv` in French then English index order and a `run.json` with input
hashes. Each language also has its own pair under `fr/` or `en/`, with
subdirectories for each observed unit (`word/` or `line/`). An abstention
produces an explicitly empty field. Samples with a writing direction
([ADR 0040](adr/0040-writing-direction-annotation.md)) also
enter `direction/ltr/`, `direction/rtl/`, `direction/vertical-rl/` or
`direction/vertical-lr/`, and `run.json` then counts them under
`directions`. The direction is the effective one of all strokes: the
document `direction`, or in a [profile v2](spec/inkml-profile.md#profile-v2-group-annotations)
the group value that replaces it. Samples without one enter no direction
table, since absence means unspecified, and neither do samples whose groups
have different directions. Score each pair with `inkrec score` to report
error rates by direction. Use the combined output for comparison
with Julia and the individual tables for reporting. See the
[M2.2 report](../eval/reports/m2.2-synthetic-baseline.md).

For [PluColl NLUK v1](../eval/reports/m2.4-plucoll.md), the same command
negates Y in memory and runs the English decoder on both bilingual views.
The Dutch test repetition measures out-of-domain behaviour. Only English
is present in adaptation and validation. Language resources must match the
synthetic training register embedded at build time. Keep the paired tables
private and score each view separately.

For the [M2.4b isolated-word comparison](../eval/reports/m2.4b-gap.md),
use `inkrec build-lm data/texts.toml OUT --exclude-nluk FILE`. Supply the
complete, ordered Appendix A list with LF endings. The builder checks its
SHA-256, keeps only lowercase ASCII training words outside this list and
omits lines in both languages. Check the output manifest's `filter` field
before decoding. The original M2.4 LM contains incidental prompt matches.

For [M2.4c](../eval/reports/m2.4c-full-model.md), pass
`--exclude-nluk-tokens FILE` to both `inksynth` and `inkrec build-lm`
with that same list. Both discard entire training and validation prompts
containing any Appendix A spelling among lowercased Unicode letter runs.
The synthetic test pool stays fixed. Only training prompts enter LM counts.

### Comparing decoders

Build both languages from the same checked register used for synthesis.
Use fresh output directories for each command.

```sh
inkrec build-lm data/texts.toml models/m24
inkrec batch MODEL.safetensors CORPUS valid OUT --beam 4
inkrec batch MODEL.safetensors CORPUS valid LM_OUT --beam 4 --lm models/m24 3 0.35 1.5
inkrec batch MODEL.safetensors CORPUS valid LEX_OUT --beam 4 --lexicon models/m24 1
```

The builder validates licences, hashes, counts and disjoint prompts through
the same loader as inksynth. It counts only the training words and lines,
once per prompt. It preserves Unicode scalars, spaces, case and punctuation
and resets history at each boundary. For each language it writes four
[v1 character models](architecture.md#ctc-decoding) (`fr-3.lm` through
`fr-6.lm`, likewise for `en`), a sorted set of distinct whitespace-delimited
training tokens (`fr.lex` or `en.lex`) and a shared `run.json`. Keep these
files local under ignored paths.

The LM uses interpolated Witten–Bell smoothing over the training alphabet.
Start with empirical unigram frequencies. For a history with N continuations
of T distinct types, mix the count of c with the shorter history's probability
as `(count(c) + T × P(c | suffix)) / (N + T)`. Histories with fewer than
16 continuations use the suffix unchanged. This limits file size because
v1 has no backoff weights and each retained history needs an explicit entry
for every training scalar, even unseen continuations. For M training scalars
reserve probability `1 / (M + 1)` for a single unknown class, shared as the
fallback score for out-of-alphabet inputs. Scale all known probabilities
by `M / (M + 1)` and write natural logs.

Beam width must be at least two. The LM arguments after the directory are
order, weight, bonus per word start and an optional bonus per collapsed
scalar (default zero). The lexicon takes a nonnegative
penalty per unknown word. Batch checks the training split marker, register
hash and resource digests, chooses the sample language and returns at most
one candidate. Each run records the flags and hashes in `run.json` and
per-sample native recognition time in nanoseconds in `timings.tsv`.
See the [M2.4 comparison](../eval/reports/m2.4-decoding-lm.md) for the
validation grid, frozen test procedure and latency measurements.

### Open lexicon and test-time augmentation

Two optional decoding options of `inkrec batch`, given before `--beam`.
Both are off by default, and a run without them is unchanged, `run.json`
included.

```sh
inkrec batch MODEL.safetensors CORPUS valid OUT --output-type text \
  --open-lexicon models/m24 5 --tta default --beam 4 --lm models/m24 4 0.35 1.5 1.0
```

- `--open-lexicon DIR PENALTY` adds the word list `DIR/LANG.lex` next to
  the LM: a word outside it costs `PENALTY` (nonnegative) in the beam, as
  `--lexicon` does without an LM. It needs `--output-type text` and is
  refused for every other type: on numbers, units and symbols it raises
  the error rate. It cannot be combined with `--lexicon`. `run.json`
  records `open_lexicon_penalty` and `open_lexicon_sha256`.
- `--tta default` reads each line as written and under four variants
  about the centroid of its points (horizontal stretch ×1.15 and ×0.87,
  shear +0.15 and −0.15). `--tta 5` is the same list and `--tta 3` keeps
  the two shears: they are the product presets `Tta::Five` and
  `Tta::Three` of the WebAssembly and C option `tta: {variants}`
  ([ADR 0053](adr/0053-final-reading-tta.md)). `--tta stretch:F,shear:F,...`
  gives another list. Each reading keeps `--tta-pool N` candidates (default 4). Every
  text found is scored by its mean CTC log likelihood over all readings
  plus the decoder's language terms, and the best one is returned, with
  the spans of the reading that proposed it. It reads ink only, not
  images. **Cost:** one encoding and one beam search per reading, so
  about five times the time of a plain read with `default`. `run.json`
  records `tta` and `tta_pool`.

The library call is `CtcRecognizer::recognize_augmented` with
`inkcommons_recognizer::Augment`; `recognize_tta` with `Tta` is the same
call with a preset and the default pool, and sessions finish with it. Dev results that motivated both options
are in the exploration report of 2026-12-19 (pull request #225).

### Comparing upper loops

Use `--compare-bowls` before `--beam` to compare the baseline and the
experimental upper-loop correction on the same ink. Both passes keep up
to four candidates, limited by the beam width. Use a width of at least
two and Auto or Text output. Images and test-time augmentation are
unsupported. Training and default decoding are unchanged.

The usual `hyps.tsv` and timings describe the first pass. The second pass
validates its alignments and writes `bowls.tsv` in the same order at the
output root. Budget for two recognitions per sample. The
`bowl_comparison` object in `run.json` records strict character edits,
exact matches, fixes and regressions. It also counts raw top-choice changes,
including changes between errors, and changes on references containing 9.
A g/y swap means the raw strings differ only by one lowercase g versus y.
See the [paired evaluation](../eval/reports/upper-bowl.md) for reproduction
commands. Keep both sets of hypotheses private when working with personal ink.

### Scoring a pair of files

Run from the repository root with one reference and hypothesis file per test set.

```sh
cargo run --quiet --locked -p inkcommons-eval -- score refs.tsv hyps.tsv
```

Use headerless UTF-8 lines of `id<TAB>text`. The first tab separates a
nonempty, unique ID from the text, which may be empty. Further tabs are
whitespace in the text. Blank lines are skipped. IDs match exactly, in any
order. A missing hypothesis counts as empty text and increments `missing`.
An explicitly empty hypothesis does not increment it. Hypothesis-only IDs
are ignored.

The command prints a TSV header and one row per variant: `strict`, `lenient`
and `separator`. An empty `id`
marks a corpus total. Append `--per-sample` for individual rows sorted by ID
before each total. Rates are fractions rounded to four decimal places.
The [Rust API](../crates/eval/src/metrics.rs) exposes `Variant::score` for
every variant. The functions `normalize`, `cer` and `wer` use strict rules.

## Maths metrics

Maths results are scored on symbol label graphs over strokes
([vocabulary v1](spec/math-vocabulary.md), `.lg` files). The definitions
follow the published LgEval and CROHME papers. LgEval itself is
CC BY-NC-SA, so it is neither used nor copied: the
[Rust code](../crates/eval/src/math.rs) reimplements the definitions.

- Zanibbi, Mouchère and Viard-Gaudin, "Evaluating Structural Pattern
  Recognition for Handwritten Math via Primitive Label Graphs", DRR 2013,
  §3. Primitive label graphs and Hamming distances.
- Mouchère et al., "ICFHR 2014 Competition on Recognition of On-line
  Handwritten Mathematical Expressions", §V. Symbol and relation recall and
  precision.
- Mouchère et al., "Advancing the State-of-the-Art for Handwritten Math
  Recognition: the CROHME Competitions, 2011–2014", IJDAR 2016. Expression
  rates within `k` label errors.

### Primitive label graphs

A label graph over `n` strokes has `n` node labels and `n (n − 1)` directed
edge labels:
- a node has the label of its symbol;
- an edge is `*` (merge) between two strokes of one symbol;
- an edge carries the relation (`Right`, `Sup` and so on) from every stroke
  of a parent symbol to every stroke of its child;
- other edges are `_`, no relation.

Edges are the graph's relations only. The DRR 2013 figures also draw
relations inherited along a baseline; our `.lg` files, like CROHME's, hold
layout tree relations.

Strokes in only one graph are absent (`?`) in the other. Edges from an
absent stroke are `?`, and edges to it are `_` (DRR 2013, §3.1). A
missing hypothesis is an empty graph. Hamming distances:

| Distance | Counts |
| --- | --- |
| ΔC | Node labels that differ |
| ΔS | Edges that differ where one graph says `*` (segmentation) |
| ΔR | Other edges that differ (relations) |
| ΔL = ΔS + ΔR | Edges that differ |
| ΔB = ΔC + ΔL | All labels that differ |
| ΔBn = ΔB / n² | Share of labels that differ, per expression |
| ΔE = (ΔC / n + √(ΔS / (n (n − 1))) + √(ΔL / (n (n − 1)))) / 3 | Errors averaged over classification, segmentation and relations, per expression. ΔC / n for one stroke |

### Symbols, relations and expressions

A reference symbol is segmented when the hypothesis has a symbol with
exactly the same strokes, and classified when its label also matches. A
reference relation is found when both of its symbols are segmented and the
hypothesis relates them in the same direction, and classified when the
relation also matches. Recall divides by reference counts, precision by
hypothesis counts. Counts are summed over the test set before dividing.

An expression has the right **structure** when every symbol is segmented,
every relation is found, and the hypothesis has nothing more. Its **label
errors** are then the unclassified symbols plus the unclassified relations.
The **expression rate** counts expressions with the right structure and no
label error (ΔB = 0). **Within 1** and **within 2 errors** allow one or two
label errors. An expression with the wrong structure is never within `k`
errors, as in CROHME: no relabelling can fix it.

`compare` needs strokes in both graphs. For references without strokes, see
[layout-only references](#layout-only-references).

### Scoring two directories

```sh
cargo run --quiet --locked -p inkcommons-eval -- score-math \
  eval/examples/math/references eval/examples/math/hypotheses --per-file
```

`.lg` files pair by file stem. A reference without a hypothesis counts in
`missing` and scores as an empty graph. Hypotheses without a reference are
ignored with a warning. Every symbol must own at least one stroke, and no
stroke may belong to two symbols. `--per-file` prints one row per
expression before the `metric<TAB>value` summary. Rates are fractions
rounded to four decimal places. `mean_delta_bn` and `mean_delta_e` average
the per-expression values.
The summary ends with separator-insensitive rows, `separator_expression_rate`,
`separator_within_1_error`, `separator_within_2_errors` and
`separator_delta_c`, computed after a `,` symbol between two digits (by
`Right` relations) is read as `.` in both graphs
(`inkcommons_eval::decimals::fold_graph`), the maths form of the
[separator](#separator) variant. `math-recognize --score` adds a
`model_shown_false` column next to `value` when the split's index records
`model_shown` ([math-capture.md](data/math-capture.md#scoring)).

The [example](../eval/examples/math/) has three expressions, scored by hand:

| Expression | Strokes | ΔC | ΔS | ΔR | ΔB | ΔBn | ΔE | Label errors |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| `2 + 2`, read right | 4 | 0 | 0 | 0 | 0 | 0 | 0 | 0 |
| `2 + 7` read as `2 +` with a subscript `1` | 4 | 1 | 0 | 2 | 3 | 3/16 | (1/4 + √(2/12)) / 3 ≈ 0.2194 | 2 |
| `x ^ 2` in three strokes, no hypothesis | 3 | 3 | 2 | 4 | 9 | 1 | (1 + √(2/6) + 1) / 3 ≈ 0.8591 | wrong structure |

In the second row, stroke 4 changes label, and the two edges from the `+`
strokes to it change from `Right` to `Sub`. In the third, every label is
absent: 3 nodes and 6 edges, of which the 2 between the arcs of `x` were
merges. Over the 8 reference symbols, 6 are segmented and 5 classified; over
the 5 relations, 4 are found and 3 classified. One expression is right, one
is within 2 errors, and two have the right structure.

### Layout-only references

Written prompts ([M8.14](data/math-capture.md)) have a reference layout but
no assignment of strokes to symbols. `score-math` compares a set whose
references all lack strokes **by layout**, with the symbol-level label graphs
(symLG) of CROHME 2019, which ignore segmentation. Both graphs are first
normalised (limits in their canonical placement). Each symbol is then
identified by its path of relation names from the root: in `x ^ { 2 } + 1`
the paths are `O` (x), `O/Sup` (2), `O/Right` (+) and `O/Right/Right` (1).
The definitions above then apply with one primitive per path: a symbol is
segmented when the hypothesis has a symbol at the same path, classified when
its label also matches, and so on. ΔS is always 0, so ΔL = ΔR. A relation
error moves the whole subtree below it to other paths. The summary starts
with `comparison layout` and reports `symbols` instead of `strokes`. Mixing
references with and without strokes is an error.

### Recognising a maths corpus

```sh
cargo run --quiet --locked --release -p inkcommons-eval -- math-recognize \
  models/m8.8-pairs models/m8.8-context data/generated/math-v1 test /tmp/math-test
cargo run --quiet --locked -p inkcommons-eval -- score-math \
  /tmp/math-test/references /tmp/math-test/hypotheses
```

`math-recognize` reads the pair and context models (`pairs.safetensors`
and `context.safetensors` with their alphabets) and one split of a maths
corpus, such as `inksynth math` or the Detexify conversion. It runs
`inkcommons_recognizer::math_parse::recognize` on every region. It checks
each result against the maths result v1 contract for that region's ink,
and writes `references/` and `hypotheses/` with one `<page>-<line>.lg`
file per region, both in region stroke indices. `run.json` records the
model and index hashes, the line count and the time spent recognising.

With `--candidates N`, it runs `recognize_n` and keeps up to `N` readings
per region. `hypotheses/` still holds the first one, and `run.json` adds
`top_k_exact`: for each `k` up to `N`, the share of lines whose reference
is one of the first `k` candidates, with no label error and the right
structure.

Several seeds can read together: give comma-separated directories for
both models (`r05/7/pairs,r05/8/pairs,r05/9/pairs` and the matching
context directories). By default their probabilities are averaged before
one parse. With `--fuse-nbest`, each seed reads the region alone and the
n-best lists are merged by canonical LaTeX, each reading scored by the
mean of the seeds' scores (0 for a seed that lacks it); this costs one
reading per seed. With `--structure P` (`0 ⩽ P ⩽ 1`), each candidate's
score is multiplied by `P` per structure violation
(`inkcommons_recognizer::math_structure`: a fraction part that is a lone
operator, a script on an opening bracket, an operator or punctuation,
unbalanced brackets, an operator ending a row or two in a row) before the
candidates are ranked. With `--syntax P`, the same is done afterwards with
the stricter syntax count (`math_structure::syntax_violations`, M8.12: an
operator followed by a relation, an operator before a closing group, an
opening group followed by an operator, a fraction bar with one part, an
operator ending a row, a factorial after an operator or opening group, a
function or large operator with no argument); `--syntax 0` is a syntactic
validity filter, valid readings first. The two counts are separate, so
`--structure` reads as before. `run.json` records the members, the
options, and how many references and first readings have a violation of
each count.

A region whose `truth` is `null`, such as a written prompt
([M8.14](data/math-capture.md)), takes its reference from the `latex`
field of its index row: a layout-only graph, compared by layout in
`top_k_exact` and in `score-math`. `--score` prints the `score-math`
summary of `references/` and `hypotheses/` at the end.

### Maths regions on pages

```sh
cargo run --quiet --locked --release -p inkcommons-eval -- math-regions \
  models/m8.8-pairs models/m8.8-context data/generated/math-v1 test \
  --truth-lines --out /tmp/regions.json --misses /tmp/misses.tsv
```

`math-regions` runs the page analysis on every page of one split of a
maths corpus and compares its maths regions with the truth formula lines.
Strokes outside every truth region are prose, as in the mixed and text
pages of `inksynth math` with `text_lines` (see the
[maths corpus card](datasets/inkcommons-synthetic-math.md)).

- A proposed region **matches** a truth formula when the IoU of their
  page stroke sets is at least 0.5. Both are disjoint sets, so matches
  are one to one. **Recall** is the share of formulas with a match,
  **precision** the share of regions with a match, and the **exact
  region** rate the share of formulas whose match has exactly their
  strokes.
- The **expression rate** reads each matched region with the maths model
  (one candidate) and compares the graph, with page stroke ordinals, with
  the reference. A missing or extra stroke is an error, and a formula
  without a match counts as an error. `--truth-lines` also reads the truth
  regions, for the ceiling.
- A **false region** has more prose strokes than formula strokes.
  `text_strokes_in_maths` is the share of prose strokes in any maths
  region.

`--out` writes the JSON summary with the model and index hashes.
`--misses` writes one row per formula without an exact region: page, line,
LaTeX, whether it was matched, the labels of its missing symbols, the count
of extra strokes and the missing page ordinals.

## Improvement protocol

[ADR 0041](adr/0041-improvement-protocol.md) (accepted) describes how a
change to the generator or the recogniser is judged an improvement: one
primary measure per experiment, a rule registered before training, at least
three seeds per arm, paired resampling intervals for error-rate differences,
exact sign tests for formula rates, thresholds in numbers of errors for
small categories and a single test reading. It applies to rules registered
after it; rules already under `eval/thresholds/` keep their own wording.

## Report format

Write one Markdown file per experiment under [eval/reports](../eval/reports/).
Follow the [worked example](../eval/reports/example.md).

1. **Run** — identify the model and checkpoint, decoder and parameters,
   training data versions, seeds, code revision and scorer version.
2. **Inputs** — identify each corpus, language, origin, sample unit, split
   manifest version, writer count and input paths or hashes. Record exclusions.
3. **Results** — give both variants per test set with sample and missing
   counts, character edits and reference length, CER, word edits and
   reference length, and WER. Record latency if measured, including hardware,
   runtime, batch size and timing method.
4. **Reproduction and limitations** — include exact commands, caveats and
   observations. Reference restricted artifacts by approved location.
   Keep identifying sample data out of public reports.
