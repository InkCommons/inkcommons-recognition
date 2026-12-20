# Multi-line capture

The website's capture page has a mode « Plusieurs lignes » / "Several
lines" at `/recognition/capture/?set=multiline`. Writers copy short texts
over two to four lines. The ink measures line segmentation
(`inkcommons_recognizer::lines::segment_lines`) and the multi-line reader
on real handwriting. The decision is
[ADR 0037](../adr/0037-multiline-capture.md).

## Prompt list

The prompts are in
[`data/prompts/multiline-v1.toml`](../../data/prompts/multiline-v1.toml),
list `inkcommons-multiline-prompts` version 1 (multiline-v1). The project
wrote the texts (no quotations, no brand names, nothing from captures) and
dedicates them to the public domain under CC0 1.0.

- 32 prompts, `p01` to `p32`: 16 French and 16 English. The page shows the
  prompts of its language.
- Each language has 8 `dev` prompts and 8 `test` prompts.
- Every language and split has prompts of 2, 3 and 4 lines and every
  feature:

| Feature | Rule checked |
| --- | --- |
| `short` | every line has at most 22 characters |
| `long` | one line has 38 characters or more |
| `unequal` | the longest line is at least 3 times the shortest |
| `close-lines` | a line with a descender (`g j p q y`) sits over a line with an ascender (`b d f h k l t`) |
| `digits` | digits and punctuation |
| `indent` | `indent` lists the lines shown indented |
| `free` | one paragraph (`text`) where the writer chooses the breaks |

A written prompt has `lines`. Its truth is the lines joined by `\n`
(U+000A), with no trailing break. An indented line has no leading space in
its truth, because the indent is layout only. A free prompt has `text`; its
truth is that text, and it is scored without breaks.

`inkrec multiline-prompts data/prompts/multiline-v1.toml out.js` checks the
list and writes the site copy (`export const list`, `export const prompts`
with each prompt's `truth`, and the SHA-256 of the list file). The checks
are:

- characters from the pinned model's alphabet;
- NFC, trimmed lines, no double spaces;
- at most 56 characters a line, or 160 for a free text;
- the feature rules above;
- coverage per language and split;
- equal dev and test sizes.

`scripts/check.sh` runs the same checks.

Prompt ids are never renumbered or reused. A changed text needs a new list
version.

## Export format

The page writes one store-only ZIP, `inkcommons-multiline-capture.zip`, in
the dialect of the word capture (ADR 0019) and the maths capture
([math-capture.md](math-capture.md#export-format)):

| File | Content |
| --- | --- |
| `manifest.json` | Session manifest, below |
| `refs.tsv` | One line per sample: `lines-0001<TAB>p01<TAB>Le jardin dort.\nLa pluie tombe.` |
| `lines-0001.inkml` … | One InkML document per confirmed sample |

```json
{
  "version": 1,
  "kind": "multiline",
  "prompts": { "list": "inkcommons-multiline-prompts", "version": 1, "sha256": "…" },
  "language": "fr",
  "device": "unspecified | phone | tablet | computer",
  "input": { "method": "stylus-screen", "guessed": "stylus-screen" },
  "units": { "X": "CSS px", "Y": "CSS px", "T": "ms from first point of sample", "F": "PointerEvent.pressure" },
  "contributor": { "version": 1, "credit": "anonymous", "uses": { "evaluation": true, "training": false } },
  "licence": { "id": "CC-BY-4.0", "url": "https://creativecommons.org/licenses/by/4.0/legalcode.en", "accepted": true },
  "publishable": true,
  "confirmation": "sample",
  "samples": [
    { "id": "lines-0001", "file": "lines-0001.inkml", "prompt": "p01",
      "text": "Le jardin dort.\nLa pluie tombe.", "lines": 2, "lang": "fr",
      "startedAt": "2026-12-19T17:03:23.758Z", "endedAt": "2026-12-19T17:03:31.204Z",
      "confirmed": true, "pointerTypes": ["pen"],
      "guides": { "xHeight": 30, "lineHeight": 115.4, "baselineY": 80.8, "unit": "CSS px",
                  "paper": "lines", "paperSize": 115.4, "ruling": "…" } }
  ]
}
```

- `language` is the session language, `fr` or `en`. Every sample's `lang`
  equals it, and its prompt has that language.
- `text` is the prompt's truth with real line breaks (a JSON `\n`). It must
  equal the truth of `prompt` in the list named by `prompts`.
- `lines` is the number of lines shown: the length of the prompt's `lines`,
  or `null` for a free prompt.
- `guides` has the form of the maths capture's `guides`, including `paper`,
  `paperSize`, `margin` and `ruling`. The default paper is `"lines"`
  (writing lines), and the page records the paper the writer chose.
- `strokeLines` (optional): for each line of the truth, the indices of the
  strokes the writer says belong to it. The page does not write it yet (see
  [scoring](#scoring)). When present, it has one entry per truth line (one
  for a free prompt, whose truth is one paragraph) and covers every stroke
  exactly once.
- `input`, `contributor`, `licence`, `publishable`, the optional `writer`
  profile ([writer-profile.md](writer-profile.md)), `pressure` and
  `pointerTypes` have the same form and rules as in the maths capture.
  `reading` (written only by the site's Evaluate page) holds `text`, the
  best reading with `\n` between the lines read, plus `model` and
  `decoding` (an object). The scores of the reading are recomputed on
  intake from its `text`; any score the page wrote is not copied.
- `startedAt` and `endedAt` (optional, right after `lang`): when the sample
  was written, the first pen-down and the last pen-up, ISO 8601 UTC with
  milliseconds and `Z`, both or neither, `startedAt <= endedAt`. With
  `startedAt`, the InkML context ends with
  `<timestamp xml:id="start" timeString="…"/>` holding the same time. Same
  form and rules as in the word and maths captures
  ([writing times](contribution-protocol.md#input-method-and-readings),
  [InkML profile](../spec/inkml-profile.md#capture-context-and-start-time));
  files keep UTC, pages show local time. The check is
  `inkcommons_eval::capture_times`, used by the converter and `inkinbox`
  intake of this kind.

For each sample the writer ticks "I wrote this text as shown" before
confirming. For a free prompt the label is "I wrote this text, with my own
line breaks". The writer can also clear and rewrite, or skip.

### refs.tsv escaping

`refs.tsv` keeps one line per sample, so the truth is escaped: `\` becomes
`\\`, a line break `\n` and a tab `\t`. Any other backslash sequence is an
error. The rule is `inkcommons_eval::multiline_prompts::{escape, unescape}`.
Hypothesis files for `inkrec score-lines` use the same escaping.

### InkML

Each document uses the capture profile (X, Y, T, F channels and the
`inkcommons-profile` annotation). It has these annotations:

- `truth`: the text with real line breaks (XML keeps them);
- `source`: `inkcommons-multiline-capture`;
- `language`: `fr` or `en`;
- `prompt`: the prompt id.

Traces are kept exactly as captured.

## Splits and routing

The prompt's `split` decides the split of a sample:

| Prompt split | Corpus split | Use |
| --- | --- | --- |
| `dev` | `valid` | tuning and reports |
| `test` | `test` | read once, on the maintainer's signal (as for maths) |

Multi-line captures never go to training. This holds whatever the
contributor's `uses`, because the prompt lists are evaluation lists. The
converter ([below](#loading)) and `inkinbox` routing
([ingest.md](ingest.md), [registry.md](registry.md)) apply this rule.
A session may mix dev and test prompts: each sample takes the split of its
prompt. `inkinbox` treats a capture with any test-prompt sample as a test
capture (never analysed from the page without the one-time flag) and
routes each sample only to the split of its prompt.

## Loading

`inkcorpus convert --format multiline-capture` reads a directory of capture
ZIPs, or of extracted ZIPs (a directory with `manifest.json`). The register
entry `inkcommons-volunteer-multiline` in `data/datasets.toml` was approved
by the maintainer on 2026-12-19 for evaluation only; an unapproved id is
refused.
It checks every field above:

- the prompt list name, version and SHA-256 against this repository's list;
- each sample's `text` against its prompt's truth, and `refs.tsv` (escaped)
  against it;
- `lines` against the prompt's line count, or null for a free prompt;
- `lang` against the session `language`, and the prompt's language;
- `guides`, `input`, `pressure`, the licence and the uses, with the maths
  capture's rules (`publishable` is recomputed);
- `strokeLines`, when present;
- `startedAt` and `endedAt`, when present, and the InkML start timestamp;
- the InkML annotations `truth` (with real line breaks), `source`
  (`inkcommons-multiline-capture`), `language` and `prompt`.

It drops sessions that are not publishable (licence or evaluation
unticked) and samples not confirmed by the writer, and writes:

```text
manifest.json      dataset approval, prompt list hash, split rule, counts,
                   exclusions, papers, input and index hashes
LICENSE            CC BY 4.0 notice
valid/index.jsonl  id, path, split (from the prompt list), prompt, truth
                   (real line breaks), lines (the count expected, null
                   for a free prompt), lang, paper, strokes, session,
                   input, and guides, strokeLines, startedAt, endedAt
                   and reading (with recomputed scores) when recorded
valid/refs.tsv     id<TAB>prompt<TAB>truth (escaped), for inkrec score-lines
valid/<id>.inkml   the ink as captured, with truth, source
                   inkcommons-volunteer-multiline, language and prompt
test/…             the same for test prompts
```

**Split.** Rule `by-prompt-split-v1`: the prompt's `split` decides, `dev`
to `valid/` and `test` to `test/`. There is never a `train/`. The same
session given twice is an error. Samples are numbered after sorting by
split, session (a hash of the session manifest) and sample identifier, so
the same inputs give the same bytes in any order. Credit names and the
`detail` of input method `other` are never copied.

`inksynth multiline-capture` writes a synthetic session in this format
from the engine's ink, each prompt line below the previous one on writing
lines, for tests only (`crates/corpora/tests/data/multiline-capture`):

```sh
cargo run -p inkcommons-synth -- multiline-capture --out DIR --prompts p01,p09,p08 \
  --seed 3 --hand ecole --input stylus-screen --stroke-lines
```

## Reading a corpus

`inkrec multiline-recognize` segments each sample of a converted split with
`lines::segment_lines` and, with `--model`, reads each line with the text
recognizer (`lines::recognize_lines`, the session language, greedy or
`--beam WIDTH`, with an optional order-4 character LM per language,
`--lm LANG FILE WEIGHT WORD_BONUS CHAR_BONUS`):

```sh
cargo run --release -p inkcommons-eval -- multiline-recognize \
  data/generated/inkcommons-volunteer-multiline data/generated/multiline-read \
  --model models/model.safetensors --score
```

- The split is `valid` by default. `--split test` also needs
  `--allow-test`: the test split is read once, on the maintainer's signal.
- It writes `refs.tsv`, `hyps.tsv` (with a model: the lines' best readings
  joined by `\n`, escaped), `lines.tsv` (lines expected and found, and
  strokes on the right line), `segmentation.jsonl` (strokes, box and slope
  of each line found) and `run.json`.
- `--score` prints the `score-lines` summary, or without a model the line
  counts only, and `line_assignment` (strokes on the right line) when any
  written sample has `strokeLines`. Free prompts have no assignment.
- `inkrec score-lines out/refs.tsv out/hyps.tsv --per-sample` gives the
  per-sample scores.
- `--tta default` (or `--tta stretch:F,shear:F,...`, with `--tta-pool N`)
  reads each line with test-time augmentation, as `inkrec batch --tta`
  ([evaluation](../evaluation.md#open-lexicon-and-test-time-augmentation)):
  about five times slower. `run.json` then records `tta` and `tta_pool`.

## Scoring

`inkrec score-lines refs.tsv hypotheses.tsv [--per-sample]`:

- `refs.tsv` is `id<TAB>prompt<TAB>truth`, as in the ZIP. Each truth is
  checked against the list.
- `hypotheses.tsv` is `id<TAB>reading`, escaped the same way. A missing
  hypothesis counts as an empty reading.
- The library is `inkcommons_eval::multiline_score`.

Lines are compared after the CER normalisation of each line (NFC, collapsed
spaces); empty read lines are dropped. The command prints:

| Metric | Meaning |
| --- | --- |
| `line_count_exact` | samples whose number of lines read equals the number expected (written prompts only) |
| `lines_found` | lines read against lines expected (written prompts only) |
| `line_cer` | per-line CER: read lines are aligned in order to expected lines, by dynamic programming. A pair costs its edit distance. A missed line costs its length, and an extra read line costs its length. |
| `cer_breaks` | CER of the full text, lines joined by `\n`, so a wrong break costs one edit |
| `cer_no_breaks` | CER of the full text, lines joined by a space |

Free prompts count only in `cer_breaks` and `cer_no_breaks`, and for them
the two are the same.

**Line assignment accuracy**: the share of strokes that the segmentation
puts in the right line. The library has it (`assignment`, a one-to-one
matching of found lines to truth lines by shared strokes), but it needs
stroke-to-line truth. Synthetic ink has that truth. Real captures have it
only with the optional `strokeLines`, which the page does not write yet. On
real captures the report therefore gives lines found and the CERs, and
assignment accuracy on synthetic ink.

The Evaluate page reports the same metrics, computed in the browser by the
same rules.
