# Dataset card for InkCommons synthetic maths ink v1

The local generator `inksynth math` (task M8.5b) writes handwritten maths
pages as online ink. Each line of a page has its reference symbol label
graph. The corpus feeds the isolated symbol classifier (M8.7) and the
structural recogniser (M8.8 and M8.9). It is the `inkcommons-synthetic`
entry of the [dataset register](../../data/datasets.toml), generated with
the maths layout of the engine. For text lines, see the
[text card](inkcommons-synthetic.md).

## Reproduce a run

From the repository root, choose a new directory under `data/generated/`.

```sh
cargo run --locked --release -p inkcommons-synth -- math \
  --config data/synth/math.toml --seed 42 --out data/generated/math-demo --limit 20
```

Omit `--limit` for all 10,000 pages. A limit takes a prefix. The binary
embeds the [default config](../../data/synth/math.toml), so `--config` is
optional. `--seed` overrides the generation seed. The same seed, config and
engine revision give the same bytes. No network service, real ink, personal
data or human participants are involved.

## Sources and permissions

- [InkCommons Cursive](https://github.com/InkCommons/inkcommons-cursive/tree/d594bb49aa94a91e0290432362c2fd064c145ea8)
  supplies symbol paths, stroke orders and the two-dimensional layout
  (`layout_formula`) under
  [MIT](https://github.com/InkCommons/inkcommons-cursive/blob/d594bb49aa94a91e0290432362c2fd064c145ea8/LICENSE).
- Pages come from the seeded templates `inksynth-math-1` in
  [`crates/synth/src/formula.rs`](../../crates/synth/src/formula.rs), part
  of this project under [MIT](../../LICENSE). No external formula, text or
  ink source is used, so commercial use needs no further clearance.

[Project policy](../data-policy.md) specifies MIT for synthetic ink. Retain
the output `LICENSE`.

## Content

A page is a short piece of coherent mathematics, as a student writes it.
Each of the 20 templates draws its numbers, letters and names, and computes
every value, so each line is true. For example:
- a linear equation solved step by step;
- a quadratic equation with its discriminant and integer roots;
- fractions added, multiplied or divided, then reduced;
- a polynomial, its derivatives and a value;
- a definite integral with its antiderivative and exact value;
- sums, factorials and binomial coefficients;
- known limits and expansions, then computed limits;
- trigonometric and logarithm rules with values;
- inequalities solved as intervals, approximations of constants;
- powers, roots and remarkable identities;
- a physics formula, then Ohm's law with numbers and units;
- a mean, points with their distance and midpoint, a right triangle;
- a differential equation and its solution.

Lines are layout trees over [maths vocabulary v1](../spec/math-vocabulary.md).
Every vocabulary symbol is sampled. Each line has at most `max_symbols`
symbols, counting fraction bars and root signs, and at most `max_depth`
nested levels.

The engine chooses a stroke-order or shape variant per symbol, for example:
- a two-arc or crossed `x`;
- an open or closed `4`;
- a horizontal or slanted bar under `≤`;
- a fraction bar drawn before or after its numerator.

Capitals are plain, as maths and physics mostly write them. A share
`ornate_capitals` of maths pages uses the ornate school capitals instead;
physics pages never do.

A writer keeps one form per symbol on a page. Each line has its own layout
seed. The generator draws line seeds, up to 256 per line, until the line's
variants agree with the lines above, or keeps the seed with the fewest
disagreements. Fewer than 1 page in 300 keeps a disagreement.

The engine also varies script size, offsets, spacing and baseline with the
writer's `jitter`. The generator draws one augmentation per page and
applies it to each line:
- rotation (baseline drift of the line);
- shear, scale and point jitter;
- time warp, resampling and dropped points.

Lines are then written one under the other, with a gap of `line_gap`
writer sizes, a left indent of up to `indent` writer sizes, and a pause of
`pause_ms` before each new line. A unit follows its value after a
non-breaking space, `~` in the template LaTeX: the symbols from the unit on
move right by `unit_space` writer sizes. The space is layout only, so it is
not in the label graph or the canonical LaTeX.

## Splits

A page's split comes from a hash of the canonical LaTeX of its lines and
`split_seed`: 80% train, 10% validation and 10% test. A page therefore
never appears in two splits. Lines that many pages share, such as
`U = R I`, can appear in several splits. Each split is written by its own
hands: the same 8, 1 and 1 hands as the text corpus. Writers are drawn
within a hand as for text.

## Layout of a run

```text
manifest.json        engine commit, grammar, config and hash, counts, hands,
                     split algorithm, symbol counts, sources
LICENSE
<split>/index.jsonl  path, id, hand, writer, template, latex (one per line),
                     lines, symbols, strokes
<split>/<shard>/<id>.inkml
```

Each InkML file has X, Y, T and F channels (three decimals, time in
milliseconds with one decimal). It holds a `source` annotation with the
provenance: template, hand, writer, script scale, ornate capitals,
augmentation, and per
line its LaTeX, layout seed and symbol variants. It also holds one
[`inkcommons-math` annotation](../spec/math-result.md#inkml-annotation)
with one region per line, in writing order. Together the regions cover
every trace once. A region's `truth` is the reference label graph of its
line: symbols in reading order, each owning whole strokes, relations, and
canonical LaTeX. Its ink ranges number strokes within the region.
`inkcommons_inkml::math::read` reads and validates it. Every symbol starts
with a pen lift, so no stroke is shared between symbols.

## Mixed and text pages

`text_lines` in `[page]` (default 0) replaces each template line by a line
of prose with that probability. The prose is a line prompt of the page's
split from the embedded text register
([`data/texts.toml`](../../data/texts.toml): the curated InkCommons lists
under MIT and public domain book lines), in one language per page, written
by the page's writer with `layout_french_hand`, augmented and placed like a
formula line. Prose lines belong to no maths region, so the regions no
longer cover every trace. The `source` annotation gives their text and
language, and the index row their count as `text_lines`. At 0 nothing is
drawn, so `math.toml` runs are unchanged.

Two configs evaluate page analysis (M5.2 follow-up,
[#145](https://github.com/InkCommons/inkcommons-recognition/issues/145)):

```sh
cargo run --locked --release -p inkcommons-synth -- math \
  --config data/synth/math-mixed.toml --out data/generated/math-mixed-v1
cargo run --locked --release -p inkcommons-synth -- math \
  --config data/synth/math-text.toml --out data/generated/math-text-v1
```

`math-mixed.toml` (seed 145, 4,000 pages) writes half the lines as prose.
`math-text.toml` (seed 146, 4,000 pages) writes prose only, with the same
hands, layout and augmentation as the maths pages.

## Realism variations (M8.11)

The engine draws every symbol of a hand the same way, at the same place.
The M8.8 models trained on it split the two-stroke symbols of a real writer
and let the baseline drift into scripts
([M8.14 report](../../eval/reports/m8.14-first-real-formulas.md)). An
optional `[realism]` section varies each formula line after layout and
before the page augmentation (`crates/synth/src/realism.rs`). Lengths are
in median symbol sizes (longer box side) of the line:

- **Shapes.** Each stroke, then each symbol, gets a small random affine map
  about its centre (scale per axis, shear, rotation) and a smooth
  displacement field (`stroke_scale`, `stroke_rotation_deg`,
  `symbol_scale`, `symbol_shear`, `symbol_rotation_deg`, `elastic`).
- **Gaps inside a symbol.** A later stroke that does not touch the earlier
  strokes of its symbol moves away from them by `stroke_gap`, in sizes of
  the symbol when it is smaller than the median: the bars of `=` part, the
  head of `\to` leaves its shaft, the letters of `\lim` spread. Every later
  stroke also shifts by up to `stroke_shift`, half as much when it touches
  an earlier one, so that letters stay whole.
- **Scripts and limits.** Each superscript, subscript and limit, with
  everything under it, scales by `script_scale` about its side facing the
  base and moves by up to `script_shift` towards or away from it.
- **Placement.** Each symbol moves by up to `symbol_shift`, and the line
  follows a baseline with a slope and a bow (`baseline_slope`,
  `baseline_curve`).

A share `probability` of lines gets these variations; the others keep the
engine's layout. Labels, strokes and relations do not change. The draws use
their own random stream, so a config with `[realism]` writes the same pages,
hands and writers as without it. The `source` annotation lists which lines
were varied (`realism_lines`).

Two configs serve M8.11:

```sh
cargo run --locked --release -p inkcommons-synth -- math \
  --config data/synth/math-realism.toml --out data/generated/math-realism-v1
cargo run --locked --release -p inkcommons-synth -- math \
  --config data/synth/math-realism-valid.toml --out data/generated/math-realism-valid-v1
```

`math-realism.toml` is `math.toml` (seed 42, same pages) with realism on 80%
of the lines and `script_scale` widened to [0.55, 0.9]: a training corpus.
`math-realism-valid.toml` (seed 811) has realism on every line, with wider
bounds; only its valid split (hand `anglaise`) is used, for selection.

## Targeted variations (M8.11b)

Two optional settings aim at the errors left by M8.11
([M8.11 report](../../eval/reports/m8.11-real-gap.md)). Both default to
nothing, so earlier configs write the same pages and ink, byte for byte:

- **`[formula] template_weights`** draws templates in proportion to the
  given weights (unlisted templates weigh 1) instead of uniformly, for
  example `{ integral = 3.0, sums = 3.0, limits = 3.0 }` for more large
  operators. Unknown template names and non-positive sums are refused.
  Weighted configs write other pages, still split by content as above.
- **`[realism] baseline_wander`** adds a vertical random walk of the
  baseline from one symbol to the next, in writing order, with steps up to
  that many median symbol sizes: each symbol moves as a whole with its
  scripts, so long lines wander up and down as a real line does.

The arms of M8.11b ([rules](../../eval/thresholds/m8.11b-targeted.toml)) each
change `math-realism.toml` in one way: `math-m811b-o.toml` (operator and
function templates three times as often), `math-m811b-s.toml` (wider gaps
inside two-stroke symbols, `stroke_gap` [0, 0.6]), `math-m811b-d.toml`
(`baseline_wander` 0.08) and `math-m811b-osd.toml` (all three).
`math-m811b-valid.toml` (seed 812) weights the same templates and draws wider
gaps and a stronger wander than any arm; only its valid split is used, for
selection. The M8.11b remote run (`scripts/m811b/`) writes them.

## Grammar 2 and function names letter by letter (M8.11e)

`[formula] grammar = "inksynth-math-2"` adds five templates to the 20 of
`inksynth-math-1`: definite integrals with bounds and their differential,
named functions (`\sin`, `\cos`, `\tan`, `\log`, `\ln`, `\exp`), Greek
quantities, capitals in fractions and conditions. Any line equal to a
formula of the held-out lists 1 to 4 (`data/prompts/`) is dropped, and the
page is drawn again if no line is left. Without the key, the grammar is
`inksynth-math-1` and earlier configs write the same pages and ink.

`[formula] function_letters` (default 0) is the share of pages whose
function names are written as separate letters, with the gaps between
letters closed to 5 to 25 % of the name height. The truth keeps one
symbol per name. The M8.11e config is `math-m811e.toml` (arm A realism,
seed 8115, `function_letters` 0.5, the five new templates weighted 3),
pinned to the cursive commit of [its rule](../../eval/thresholds/m8.11e.toml).

## Isolated symbols

`inkrec math-symbols` turns a run into isolated symbol samples for the
symbol classifier (M8.7):

```sh
cargo run --locked --release -p inkcommons-eval -- math-symbols \
  data/generated/math-demo data/generated/math-demo-symbols
```

Each reference symbol of each line becomes one row of fixed-size features
(`inkcommons_recognizer::symbol`, version 1: 32 points resampled over the
symbol's strokes, normalised to its bounding box, with stroke starts, then
its height share and stroke count). The recogniser computes the same
features at run time. Per split, `<split>.f32` holds little-endian rows and
`<split>.tsv` holds `label<TAB>page<TAB>line<TAB>symbol`. The manifest
records the feature version, class order and counts per class and split,
and the hashes of the corpus manifest, indexes and outputs.

The 10,000-page default run gives 301,912 training, 44,341 validation and
43,984 test symbols. Classes are very unbalanced: digits, `=` and
parentheses are common, while `\tau` and `\rho` have about 20 training
samples each.

## Stroke pairs and symbols in context

`inkrec math-pairs` turns a run into samples for the stroke model (M8.8):

```sh
cargo run --locked --release -p inkcommons-eval -- math-pairs \
  data/generated/math-demo data/generated/math-demo-pairs
```

It uses `inkcommons_recognizer::stroke_graph`, version 1, which the
recogniser also uses at run time. Lengths are in units of the region scale,
the median of the longer box side of the line's strokes, and clamped to
±8.

- **Candidate pairs.** Each stroke is paired with the next two strokes in
  writing order and with its four nearest strokes by bounding box gap. A
  pair `(a, b)`, `a` written first, gets 68 values: both boxes, their
  offsets and overlaps, the smallest gap between sampled points, how far
  apart the strokes were written, and 12 points of each stroke in their
  common box. Its label is `merge` when both strokes belong to one symbol,
  `R` when the symbol of `a` is the parent of the symbol of `b` by relation
  `R`, `-R` when it is the child (a numerator written before its bar gives
  `-Above`), and `none` otherwise.
- **Symbols in context.** Each reference symbol gets 112 values: the 98
  isolated symbol features, its width and height in scale units, and, for
  the stroke written just before it and the one just after it (outside the
  symbol), a presence flag, centre offsets, top and bottom offsets and
  height. Its label is the symbol class.

Per split, `<split>.pairs.f32` and `<split>.pairs.tsv`
(`label<TAB>page<TAB>line<TAB>a<TAB>b`, region stroke indices) hold the
pairs. `<split>.context.f32` and `<split>.context.tsv`
(`label<TAB>page<TAB>line<TAB>symbol`) hold the symbols. The manifest
records the version, sizes, label order, counts per label and split, and
the coverage of the reference by the candidate graph, with missed relations
by name.

The 10,000-page default run gives 1,053,496 training, 159,564 validation
and 155,440 test pairs (550 MB in all). The candidate graph connects the strokes
of every multi-stroke symbol, and joins the parent and child of 99.57% of
the test relations (39,648 of 39,819). The manifest counts the misses by
relation: 166 `Right` and 5 `Below` in test. A relation it misses cannot be
recovered by parsing.
