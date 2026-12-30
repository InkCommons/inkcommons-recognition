# M8.14 · Volunteer maths formulas

- Task: M8.14 in [ROADMAP.md](../../ROADMAP.md)
- Protocol: [M1.5 contribution protocol](contribution-protocol.md), whose
  consent, credit, withdrawal and storage rules apply unchanged
- Register entry: `inkcommons-volunteer-math` in
  [`data/datasets.toml`](../../data/datasets.toml), pending maintainer approval

The aim is a first real maths test set that allows commercial use. Detexify
has isolated symbols only, and CROHME and MathWriting are rejected for
their licences. Writers copy formulas from a fixed list on the website's
capture page, in its maths mode. Everything stays on their device until they
export a ZIP.

## Prompt list

[`data/prompts/math-v1.toml`](../../data/prompts/math-v1.toml) holds 40
formulas in the LaTeX subset of [maths vocabulary v1](../spec/math-vocabulary.md),
under the MIT licence of this repository. They cover linear and quadratic
equations, fractions, exponents and indices, roots, sums, products,
integrals and limits, functions, Greek letters and physics with units
(`v = d/t`, `E = mc²`, `F = ma`, `g ≈ 9.81 m/s²`). Identifiers `m01` to `m40`
are never renumbered or reused: new prompts go at the end, or into a new list
version.

The reference of a written prompt is the **canonical LaTeX** of its entry.
`inkrec math-prompts` checks the list and writes the site's copy, a
JavaScript module with the canonical LaTeX and the presentation MathML of
each prompt. The page renders the MathML natively, with no maths library:

```sh
cargo run --locked -p inkcommons-eval -- math-prompts data/prompts/math-v1.toml \
  ../inkcommons.github.io/recognition/capture/math-prompts.js
cargo run --locked -p inkcommons-eval -- math-prompts data/prompts/math-v2.toml \
  ../inkcommons.github.io/recognition/capture/math-prompts-v2.js
cargo run --locked -p inkcommons-eval -- math-prompts data/prompts/math-v3.toml \
  ../inkcommons.github.io/recognition/capture/math-prompts-v3.js
cargo run --locked -p inkcommons-eval -- math-prompts data/prompts/math-v4.toml \
  ../inkcommons.github.io/recognition/capture/math-prompts-v4.js
cargo run --locked -p inkcommons-eval -- math-prompts data/prompts/math-v5.toml \
  ../inkcommons.github.io/recognition/capture/math-prompts-v5.js
cargo run --locked -p inkcommons-eval -- math-prompts data/prompts/math-v6.toml \
  ../inkcommons.github.io/recognition/capture/math-prompts-v6.js
cargo run --locked -p inkcommons-eval -- math-prompts data/prompts/math-v7.toml \
  ../inkcommons.github.io/recognition/capture/math-prompts-v7.js
```

The module records the SHA-256 of the TOML source. Regenerate and commit it
in the website whenever the list changes.

**Two lists, two splits.** [`math-v2.toml`](../../data/prompts/math-v2.toml)
holds 40 other formulas, `d01` to `d40`, over the same topics in about the
same proportions. No canonical form is shared with list 1 (checked by the
tests), and none only renumbers a list 1 formula. Sessions written from list 1
("Set 1 (test)" on the page) form the held-out **test** split. Sessions
written from list 2 ("Set 2 (dev)") form the **dev** split, named `valid`
as in the rest of this repository, for M8.11. The page offers Set 2 by
default, and `?set=1` or `?set=2` selects a set in the address.

**List 3, the M8.11b test.** [`math-v3.toml`](../../data/prompts/math-v3.toml)
holds 40 more formulas, `t01` to `t40`, over the same topics in the same
proportions as list 2, with no canonical form shared with lists 1 and 2.
List 1 was read once, as the M8.11 test, and is not read again; list 3
("Set 3 (test)") is the final test of M8.11b. Its sessions also go to the
**test** split: `inkrec math-recognize ... test OUT --list 3` reads only the
list 3 formulas of that split, and `scripts/m8.11b.sh test` reads them once.

**List 4, the M8.11e held-out list, dev and test in one list.**
[`math-v4.toml`](../../data/prompts/math-v4.toml) (CC0) holds 60 formulas,
`u01` to `u60`, weighted towards integrals with bounds and `dt`, named
functions (`\sin`, `\cos`, `\tan`, `\ln`, `\log`, `\exp`), Greek letters
and capitals in fractions, plus ordinary school and college formulas. Each
prompt has its own `split`: the 20 `dev` prompts (`u01` to `u20`) go to the
**dev** split (`valid`), the 40 `test` prompts (`u21` to `u60`) to **test**.
The tests check that no canonical form is shared with lists 1 to 3, the
Evaluate list, or any line the synthetic formula templates draw, so neither
synthetic training ink nor a LaTeX prior built from it contains them. The
site copy names each prompt's split. In the intake a list 4 capture counts
as test when any sample is on a test prompt (read once only, never
analysed from the page), else as dev, as multi-line captures do; each
sample is routed to the split of its prompt, and the corpus converter puts
each sample in that split. `inkrec math-recognize ... test OUT --list 4`
reads only the list 4 test formulas.

**List 5, the broad maths diagnostic list.**
[`math-v5.toml`](../../data/prompts/math-v5.toml) (CC0) holds 59 formulas,
`g01` to `g59`, written in one session ("Set 5: maths diagnostic" on the
capture page, `?set=5`). It shows where a model fails, by kind of formula;
it does not drive model selection. Each prompt carries three tags besides
its split:

| Tag | Values |
| --- | --- |
| `category` | `lookalikes` (147 + 9 = 156, z = 2, b = 6, l = 1, 9!), `exponents`, `relations`, `functions`, `physics` (step 5); `fractions-roots`, `big-operators`, `control` (about 5 %) (step 6); `logic` (quantified sentences), `vectors-sets` (step 7) |
| `step` | the step of the contributor's writing path: 5 simple formulas, 6 structured formulas, 7 mathematical sentences; fixed by the category |
| `vocabulary` | `v1` or `v2`, the [maths vocabulary](../adr/0039-math-vocabulary-v2.md) the formula needs: a v1 model cannot read a v2 formula, so reports keep them apart |

The tests check every tag (the vocabulary against the canonicaliser), the
writing order (steps 5, 6, 7), each category in both splits, and that no
canonical form is shared with lists 1 to 4 or the Evaluate list. References
are canonical in vocabulary v2. Symbols outside v2 are not written: sets are
capitals (`E`, `I`, `A`) rather than `\mathbb{R}`, a limit is `L` rather
than `\ell`, and there is no `\text`.

As in list 4, each prompt has its own split: 21 `dev` and 38 `test`
prompts, routed the same way by the intake and the corpus converter. Unlike
other test captures, a list 5 capture is analysed from the inkinbox page,
on its **dev samples only**: the readings are scored per category, step
and vocabulary (`by_category`, `by_step`, `by_vocabulary` in the
aggregates). Its test samples are never read there; they stay read once,
for a final report. Grammar 2 (M8.11e) and its LaTeX prior are left as
registered; later grammars leave the list 5 formulas out
(`diagnostic_held_out` in `crates/synth`).

**List 6, the M8.17 test list.**
[`math-v6.toml`](../../data/prompts/math-v6.toml) (CC0) holds 40 formulas,
`h01` to `h40`, written in one session ("Set 6" on the capture page,
`?set=6`). Every prompt is a `test` prompt, read once for the final report
of M8.17 ([rule](../../eval/thresholds/m8.17-z.toml)); the list has no dev
half. The formulas are general, in vocabulary v1 and tagged as in list 5;
7 of them hold the letter z in varied places (`h01` to `h07`). References
are canonical in vocabulary v1, the vocabulary of the readers it tests. The
tests check that no canonical form is shared with lists 1 to 5 or the
Evaluate list, and that no synthetic grammar writes one (the held-out
formula filter `inkcommons-held-out-formulas-2`). The intake files a list 6
capture as test data, read once only, never analysed from the page.

**List 7, the M8.18d dev list.**
[`math-v7.toml`](../../data/prompts/math-v7.toml) (CC0) holds 300 formulas,
`i001` to `i300`, written in six parts of 50 ("Set 7" on the capture page,
`?set=7&part=1` to `?set=7&part=6`; part *k* holds `i(50k-49)` to
`i(50k)`). Every prompt is a `dev` prompt: the list is the real dev set of
M8.18d, large enough for its guard on the dev S drop (the pre-registration
is published once the list is captured, before any training), and is read
once, after training, for the selection. The formulas are general school and college formulas in
vocabulary v1, tagged as in list 5: look-alikes and arithmetic 48,
exponents 36, relations 36, functions 48, physics with units 30, fractions
and roots 48, big operators 42 and control engineering 12; each part holds
a sixth of every category, step 5 first. The tests check that no canonical
form is shared with lists 1 to 6 or the Evaluate list, and that no
synthetic grammar writes one (the held-out formula filter
`inkcommons-held-out-formulas-3`). The intake files a list 7 capture as dev
data (`valid`); it is never analysed from the page, and `inkinbox analyse`
needs `--read-test-once` for its one reading.

**Required step before adding or changing a test or dev list.** The held-out
filter seals every filed sample whose text or prompt equals a test or dev
prompt of any list, after the comparison key (NFC, whitespace runs
collapsed): the training route of that sample is left out. The tests cannot
see the private registry, so the maintainer checks it before the list is
merged. Build `inkinbox` from the branch and compare, with the live
configuration, its training routes with those of the deployed build:

```sh
cargo build --locked -p inkcommons-inbox --bin inkinbox
target/debug/inkinbox registry list --route train | sort > /tmp/train-branch
~/inkcommons-ingest/rec/target/release/inkinbox registry list --route train \
  | sort > /tmp/train-deployed
diff /tmp/train-deployed /tmp/train-branch
```

The two lists must be equal, and the branch build must not print
"training route(s) left out" for any new sample. Otherwise replace the new
prompts whose text equals a filed sample's text, in the same category and
part, and check again. Delete both files afterwards: they name private
captures.

**The Evaluate page's list, never test or dev.**
[`math-eval-v1.toml`](../../data/prompts/math-eval-v1.toml) (CC0) holds 40
short school and college formulas, `e01` to `e40`, for the **Math formulas**
set of the website's Evaluate recognition page. Writers see these prompts
while testing the reader, so the list is separate: its manifest identifier is
`inkcommons-math-eval-prompts` (version 1, short name `math-eval-v1`), no
canonical form is shared with lists 1 to 3 (checked by the tests), and its
sessions go to their own split, **`eval-extra`**. `inkrec math-recognize`
reads only `train`, `valid` and `test`, so `eval-extra` is never used for
model selection or testing. In the private intake, these sessions may be
routed to `eval-private` or, with the contributor's training consent, to
training ([registry.md](registry.md)). The Evaluate page writes the same ZIP format as
the capture page, with this list in `prompts`. Its site copy is generated as
for the other lists:

```sh
cargo run --locked -p inkcommons-eval -- math-prompts data/prompts/math-eval-v1.toml \
  ../inkcommons.github.io/recognition/evaluate/math-eval-prompts.js
```

## Consent, licence and confirmation

The maths mode uses the same consent block as the word capture: credit
(anonymous preselected, or a name or pseudonym), evaluation and training,
both unticked. It adds one more unticked box:

> I license my formulas under CC BY 4.0, which allows any use, including
> commercial, with credit.

[CC BY 4.0](https://creativecommons.org/licenses/by/4.0/legalcode.en) is the
licence that M1.5 proposes for the writer's own contribution. A session is
**publishable** only when this box and evaluation are both ticked. Otherwise
the ZIP is a personal export: the page says so, and the loader drops it.
Publishable only means "may be published later": publication of any ink needs
the maintainer's explicit go and the review steps of M1.5.

For each formula the writer ticks **"I wrote this formula as shown"** before
confirming it, and can clear and rewrite it, or skip it. This confirmation is
per formula. M8.14 asks for per-symbol confirmation; it is deliberately light
for now: the writer does not say which strokes form which symbol. As a
consequence, references are layout-only label graphs and segmentation is not
measured (see [scoring](#scoring)). Per-symbol confirmation, for example by
tapping strokes symbol by symbol, is left for a later version.

## Export format

The capture page writes one store-only ZIP, `inkcommons-math-capture.zip`,
in the dialect of the word capture (ADR 0019):

| File | Content |
| --- | --- |
| `manifest.json` | Session manifest, below |
| `refs.tsv` | One line per formula: `formula-0001<TAB>m04<TAB>x ^ { 2 } - 5 x + 6 = 0` |
| `formula-0001.inkml` … | One InkML document per confirmed formula |

```json
{
  "version": 1,
  "kind": "math",
  "prompts": { "list": "inkcommons-math-prompts", "version": 1, "sha256": "…" },
  "language": "und",
  "device": "unspecified | phone | tablet | computer",
  "input": { "method": "stylus-screen", "guessed": "stylus-screen" },
  "units": { "X": "CSS px", "Y": "CSS px", "T": "ms from first point of sample", "F": "PointerEvent.pressure" },
  "contributor": { "version": 1, "credit": "anonymous", "uses": { "evaluation": true, "training": false } },
  "licence": { "id": "CC-BY-4.0", "url": "https://creativecommons.org/licenses/by/4.0/legalcode.en", "accepted": true },
  "publishable": true,
  "confirmation": "formula",
  "samples": [
    { "id": "formula-0001", "file": "formula-0001.inkml", "prompt": "m04",
      "latex": "x ^ { 2 } - 5 x + 6 = 0", "confirmed": true, "pointerTypes": ["pen"],
      "pressure": { "min": 0.12, "max": 0.71 },
      "guides": { "xHeight": 40, "lineHeight": 153.85, "baselineY": 107.7, "unit": "CSS px" },
      "lang": "fr", "model_shown": false,
      "startedAt": "2026-12-19T17:17:15.851Z", "endedAt": "2026-12-19T17:17:16.402Z" }
  ]
}
```

`pressure` (optional) is the lowest and highest pressure of the sample's
ink while writing: points with pressure 0 (lift points, such as the pen-up
point at the end of each stroke) are left out, and a sample with only such
points gives 0 to 0. The loader checks it against the InkML when present, with
the same rule (`Ink::pressure_range`), and also accepts the earlier
definition that included lift points.
`guides` (optional) is the geometry of the pad's writing guides when the
formula was written, in exactly the frame of the ink's X and Y (CSS px):
`xHeight` the lowercase height the paper rules, `lineHeight` one writing
line of the pad and `baselineY` the baseline's Y, as defined (with the
correction for older exports) in the contribution protocol. The writer can change the guide
size on the page; ink is never rescaled, so the field only records where the
guides were. The loader checks its form and copies it to the corpus index;
captures without it read as before.
It may also record the paper shown behind the pad: `paper` (`"none"`,
`"baseline"`, `"lines"`, `"grid"` or `"seyes"`), `paperSize` (spacing of the
drawn ruling in CSS px, 0.001 to 10000, only with a paper other than
`"none"`) and `margin` (Seyès margin in main squares from the left edge,
integer 0 to 3, only with `"seyes"`), and `ruling`, a catalogue ruling id
from [`schema/ruling-ids.json`](../../schema/ruling-ids.json), only with a
paper other than `"none"` (the closest of the five). All four are optional;
the loader checks them and copies them with the rest of `guides`.
`reading` (optional) is what the maths model read, written by the site's
Evaluate page (list `inkcommons-math-eval-prompts`) and never by the capture
page. It mirrors the word manifest's `reading`
([input method and readings](contribution-protocol.md#input-method-and-readings)),
with LaTeX tokens instead of text:

```json
"reading": {
  "latex": "x ^ { 3 } + 1", "errors": 1, "ter": 0.142857, "exact": false,
  "model": { "id": "InkCommons/inkcommons-recognition-preview", "revision": "965393b16ddd5ee1591a12df9d3378c16bbe3893" },
  "outputType": "formula",
  "decoding": { "maxCandidates": 5, "latexPrior": false, "priorWeight": null }
}
```

`latex` is the best reading as canonical LaTeX tokens (NFC, one space
between tokens, empty when nothing was read). `errors` is the token edit
distance to the sample's `latex`, `ter` that distance over the number of
truth tokens and `exact` whether it is 0; intake and the loader recompute
all three. `model` is the Hub repository and commit of the maths model, or
`local`. `decoding` follows the word rule (at most 16 identifier keys, each
null, a boolean, a number, a short string or a short list) and must hold
`latexPrior`, whether the LaTeX prior (M8.11c) rescored the reading; the page
adds `priorWeight` when it is on. The rule is `inkcommons_eval::math_reading`.
Manifests without it, the version 1 format so far, stay valid.
`input` is the input method the writer confirmed before export, with the
page's guess, as in the word capture
([input method and readings](contribution-protocol.md#input-method-and-readings)):
`method` and `guessed` are one of `finger`, `stylus-screen`, `pen-tablet`,
`mouse`, `trackpad` and `other`, and `detail` (only with `other`) is a short
free text without personal or brand information. A manifest without
`input` reads as method `unknown`.
`licence` and `publishable` have the same form and rule as in the word
capture (ADR 0025), which writes `licence` only when it is accepted.
`contributor` is the object of the word capture (ADR 0025); a named credit
adds `name`, which intake moves to the consent register. The optional
`writer` profile ([writer-profile.md](writer-profile.md), ADR 0042) is
allowed with its own closed lists and stays out of the corpus. Each InkML document
uses the capture profile (X, Y, T, F channels, `inkcommons-profile`
annotation) with these annotations: `truth` holds the canonical LaTeX,
`source` is `inkcommons-math-capture`, `language` is `und` and `prompt` holds
the prompt identifier. Traces are kept exactly as captured.

### Page language, decimals and the handwritten model

Two optional per-sample keys, added on 2026-12-19
([contribution protocol](contribution-protocol.md#input-method-and-readings)):

- `lang`: `"fr"` or `"en"`, the language of the page the formula was shown
  on. It sets the decimal separator shown: a decimal comma in French, a
  decimal point in English.
- `model_shown`: `true` if the writer opened the handwritten version of the
  formula ("show handwritten version") before or during writing, `false`
  if not.

The prompt lists keep one canonical form, with decimal points. The page
shows, and exports in `latex`, `refs.tsv` and the InkML `truth`, exactly
the form it displayed. The **French form** of a prompt is its canonical
LaTeX with every `.` token that sits between two digit tokens replaced by
`,`, which is the canonical form of the LaTeX decimal comma: the LaTeX
subset reads `0{,}001` as `0 , 0 0 1` (braces are not kept). For example,
t17 `10^{-3} = 0.001`:

| Form | `latex` |
| --- | --- |
| prompt (English) | `1 0 ^ { - 3 } = 0 . 0 0 1` |
| French | `1 0 ^ { - 3 } = 0 , 0 0 1` |

A sample with `lang` `"en"` must have the prompt form, one with `"fr"` the
French form, and one without `lang` either form (older ZIPs stay valid).
For a prompt without decimals the two forms are the same. Any other
spelling, such as `0 { , } 0 0 1`, is not canonical and is refused. The
rule is `inkcommons_eval::decimals::check_math_latex`; the website must
produce the same string (`decimals::french_latex`). The prompts it applies
to today: math-v1 m18 (`\sqrt{2} \approx 1.414`) and m40
(`g \approx 9.81~m/s^2`), math-v3 t17 (`10^{-3} = 0.001`) and math-eval-v1
e13 (`4^{-1} = 0.25`) and e36 (`\pi \approx 3.14`). The lists themselves
are unchanged. `inkinbox`, the converter and the readers check `lang` and
`model_shown` and never rewrite `latex`. `reading` is scored against the
sample's own `latex`.

### Writing times

Two optional per-sample keys, added on 2026-12-19, after `lang` and
`model_shown` in the page's manifest:

- `startedAt`: when the formula was started, the first pen-down;
- `endedAt`: when it was finished, the last pen-up (the last point of the
  last stroke).

Both are ISO 8601 UTC with milliseconds and `Z`, exactly
`^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}\.\d{3}Z$` (for example
`2026-12-19T17:17:15.851Z`), and a real date that reads back unchanged.
A sample has both or neither, and `startedAt <= endedAt`. When the sample
has `startedAt`, its InkML context ends with
`<timestamp xml:id="start" timeString="…"/>` holding the same time, the
origin of the T channel ([InkML profile](../spec/inkml-profile.md#capture-context-and-start-time));
without it, the InkML has no timestamp. `endedAt` is not in the InkML.
Files keep UTC; pages, including `inkinbox`, show the times in the
reader's local time. ZIPs without them stay valid. `inkinbox`, the
converter and the site's reader check them and never rewrite them; the
rule is `inkcommons_eval::capture_times`.

## Loading

`inkcorpus convert --format math-capture` reads a directory of capture ZIPs,
or of extracted ZIPs (a directory with `manifest.json`). It refuses to run
until the register entry is approved. It checks every field above, recomputes
`publishable`, checks each formula against the current prompt list (an
unknown prompt or a changed canonical form is an error) and the InkML
annotations against the manifest, and drops:

- sessions that are not publishable (licence or evaluation unticked);
- formulas not confirmed by the writer.

It writes a [maths corpus](../datasets/inkcommons-synthetic-math.md#layout-of-a-run)
with a `test` split for lists 1 and 3, a `valid` (dev) split for list 2 and
an `eval-extra` split for the Evaluate page's list, laid out the same way:

```text
manifest.json     dataset approval, prompt list hash, split rule, counts,
                  exclusions, input and index hashes
LICENSE           CC BY 4.0 notice
test/index.jsonl  id, path, reference, prompt, latex (one per region, as
                  written), strokes, session, training, input, and
                  guides, reading, lang, model_shown, startedAt and
                  endedAt (when recorded)
test/<id>.inkml   ink with an inkcommons-math annotation: one region over
                  every stroke, truth null
test/<id>.lg      layout-only reference label graph of the canonical LaTeX
```

**Split.** Rule `by-prompt-list-v1`: the `prompts.version` field of each
session manifest decides, never file names or order. List 1 and 3 sessions go
to `test/`, list 2 sessions to `valid/` (dev) and `math-eval-v1` sessions
(`prompts.list` = `inkcommons-math-eval-prompts`) to `eval-extra/`, each with
its own `index.jsonl`.
Nothing is trained or tuned on the test split, whatever the training box
says. Supplying the very same manifest twice remains an error.

A standalone ZIP and a session export can carry the same run with different
input declarations. After validation, the converter counts the run once if
all InkML files and `refs.tsv` match byte for byte with the same names, and
the parsed manifests agree apart from `device` and `input`. Conflicting
metadata on otherwise identical eligible runs stops conversion. This
includes a difference in training permission. The retained session uses
the smaller session identifier. If input methods disagree the corpus
records `unknown`. The private register keeps any writer corrections.
When copies are present the output manifest reports
`excluded.duplicate_sessions` and `excluded.duplicate_formulas`. This
whole-run check leaves raw archives intact. It does not merge partially
overlapping runs or drawings that merely share a prompt.

Formulas are numbered after
sorting by split, session (a hash of the session manifest) and sample
identifier, so the same inputs give
the same bytes in any order. A later rule that sends some writers to train
must keep a writer once in test in test, as M1.5 requires.

The `input` column of each index row is the session's input method, or
`unknown` for a session without one, and the output manifest counts formulas
per method in `input_methods`. `lang` and `model_shown` are copied as
written when the sample has them, and the manifest counts formulas by each
(`langs` and `model_shown`, with `absent` for samples without the key).
`startedAt` and `endedAt` are copied unchanged (UTC) to the index rows
when the sample has them.
The `detail` text of method `other` is never copied to the output.

Credit names are never copied to the output.

## Scoring

`inkrec math-recognize` runs the M8.9 recogniser on the test split. A region
with no truth takes its reference from the index LaTeX. `--score` prints the
M8.4 metrics at the end:

```sh
cargo run --locked --release -p inkcommons-eval -- math-recognize \
  models/m8.8-pairs models/m8.8-context data/generated/inkcommons-volunteer-math \
  test data/generated/inkcommons-volunteer-math-scores --candidates 5 --score
```

References without strokes are compared **by layout**, with the symbol-level
label graphs (symLG) of CROHME 2019: each symbol is identified by its path of
relations from the root, symbols with the same path are matched, and the
usual metrics are computed over those paths
([evaluation](../evaluation.md#layout-only-references)). The summary starts
with `comparison layout`, reports `symbols` instead of `strokes`, and
`delta_s` is always 0. Expression rate, within one and two errors, structure
rate and symbol and relation recall and precision keep their meaning.

The summary ends with separator-insensitive rows, `separator_expression_rate`,
`separator_within_1_error`, `separator_within_2_errors` and
`separator_delta_c`: there a `,` between two digits reads as `.` in both
the reference and the reading, so a French `0 , 2 5` read as `0 . 2 5`
shows as a separator mismatch rather than a wrong formula. When any index
row of the split records `model_shown`, `--score` adds a column
`model_shown_false` next to `value`, with the same metrics over the
formulas written without the handwritten model, and `run.json` counts the
lines by `model_shown` (`true`, `false`, `absent`).

## Training on real formulas

Captured formulas reach the stroke model only as features of a second
directory of `ml/scripts/stroke_model.jl`: `--mix`, `--replay` or
`--extra-train` (M8.11d, [`scripts/m811d/`](../../scripts/m811d/README.md)).
The chain is `inkrec math-align` (a split of this corpus), `inkrec
math-augment` and `inkrec math-pairs`. Each manifest along it records
`dataset_sources`: per split, the registered datasets behind its ink, as
the id and split of the registered corpus the ink was taken from.

```json
"dataset_sources": {"train": [{"id": "inkcommons-volunteer-math", "split": "eval-extra"}]}
```

- `math-pairs` writes one entry per split it reads. From this corpus it
  takes `dataset.id` and the split itself, from an `inkcorpus` corpus
  (Detexify) its `sources`, from an aligned or augmented corpus its own
  `dataset_sources`. An inksynth corpus gives `[]`: synthetic ink only,
  its sources are prompt sources, not datasets. Bundled converter fixtures
  are marked `"synthetic": true`. Any other corpus gives `null`.
- `math-align` records the entries of the split it aligned as those of its
  `train` split, so the source split follows the ink. `math-augment` keeps
  them.
- `math-align` aligns only the rows whose writer allowed training: on this
  corpus, index rows with `training: true` (from `contributor.uses.training`
  of the capture). It leaves the others out and counts them as
  `without_training_consent` in `alignment` of its manifest. The training
  check below reads the manifests, not the rows, so this filter is what
  keeps samples without training consent out of training.

Before it reads any data, `stroke_model.jl` checks `dataset_sources.train`
of every `--mix`, `--replay` and `--extra-train` directory:

- every dataset there passes the dataset register (`require_training` in
  `ml/scripts/corpus.jl`, the mirror of `manifest::training_refusal`);
- no entry comes from a `valid` or `test` split (held out, for any dataset).
  The Evaluate page's `eval-extra` split is the only split of this corpus
  the check lets through. It does not check consent itself: it relies on
  `math-align` having kept only rows with training consent
  ([registry.md](registry.md) routes the others to `eval-private`);
- a manifest without `dataset_sources`, or with `null` for `train`, is
  refused (fail closed).

Features made before this field existed are refused, synthetic ones
included. Rebuild them with the current `inkrec`: `math-pairs` on the
synthetic corpus, and for real ink the whole chain from this corpus,
because an older aligned manifest has no field either:

```sh
inkrec math-align PAIRS CONTEXT PRIVATE/corpus eval-extra PRIVATE/aligned
inkrec math-augment PRIVATE/aligned PRIVATE/augmented 50 811
inkrec math-pairs PRIVATE/augmented PRIVATE/features
```

A rebuilt manifest has a new hash. Pipelines that pin the hash of a
feature manifest therefore stop working either way: the old directory is
refused by the check and a rebuilt one by the pin. This is the case of
[`scripts/m812/stage.sh`](../../scripts/m812/stage.sh), which pins the
M8.11d replay features (`9c5867ad...`) that `scripts/m812/run.sh` passes
as `--replay`. Its pin must be updated to the rebuilt manifest before the
M8.12 runs can be repeated.

While `uses.training` of `inkcommons-volunteer-math` is `"prohibited"` in
`data/datasets.toml`, the check refuses every real maths feature
directory.

## Maintainer steps

1. Approve `inkcommons-volunteer-math` in `data/datasets.toml` (reviewer,
   `status = "approved"`) once the legal points of M1.5 that apply are settled.
2. On the website, open `/recognition/capture/`, choose **Maths formulas**,
   write, then tick CC BY 4.0 and evaluation and export.
3. Add each ZIP and rebuild the corpus in one command. The script copies the
   ZIP, named by its hash, to `data/raw/inkcommons-volunteer-math/`
   (ignored by Git), skips a ZIP already there, and converts every session
   again into `data/generated/inkcommons-volunteer-math`:

   ```sh
   scripts/add-math-capture.sh ~/Downloads/inkcommons-math-capture-set2-dev.zip
   ```

   `inkinbox ingest` or its upload page runs the same steps after filing
   the ZIP in the private store ([ingest.md](ingest.md)).

4. Or put the ZIPs, unchanged, in `data/raw/inkcommons-volunteer-math/`,
   then convert and score (split `test` or `valid`):

   ```sh
   cargo run --locked -p inkcommons-corpora -- convert --format math-capture \
     --dataset inkcommons-volunteer-math --input data/raw/inkcommons-volunteer-math \
     --out data/generated/inkcommons-volunteer-math
   ```

5. Report aggregate metrics only. Keep inputs, outputs and per-formula results
   private.

## Fixtures

[`crates/corpora/tests/data/math-capture`](../../crates/corpora/tests/data/math-capture)
holds two extracted sessions written by the engine, not by a person: one
licensed with prompts `m04`, `m24` and `m36`, one without the licence. They
are regenerated with

```sh
cargo run --locked -p inkcommons-synth -- math-capture \
  --out crates/corpora/tests/data/math-capture/licensed --prompts m04,m24,m36 --seed 7
cargo run --locked -p inkcommons-synth -- math-capture \
  --out crates/corpora/tests/data/math-capture/unlicensed --prompts m35 --seed 11 \
  --hand everyday --no-licence
```

The `dev` session that `scripts/check.sh` regenerates is written with
`--times`: synthetic writing times (formula *i* from 09:00 + *i* minutes UTC
on 2026-12-19) and the matching InkML timestamp, so readers are tested with
and without them.
