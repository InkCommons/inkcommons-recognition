# Contributor path prompts

The website has a contributor path at `/recognition/path/`, for adult
contributors. Instead of choosing isolated capture lists, a contributor goes
through seven steps, one capture session each, and sends one ZIP per step
through the usual collection channel (e-mail, then `inkinbox`):

| Step | Content | Prompts |
| --- | --- | --- |
| 1 | Isolated letters, then joined letter groups | path-v1, step 1 |
| 2 | Digits and signs (1 4 7 9, decimal comma) | path-v1, step 2 |
| 3 | Words, then sentences | path-v1, step 3 |
| 4 | Numbers and units (3,5 km, 20 °C) | path-v1, step 4 |
| 5 | Simple formulas | math-v5, prompts with `step = 5` (look-alikes, exponents, relations, functions, physics) |
| 6 | Structured formulas (roots, Σ, ∫, lim) | math-v5, `step = 6` (fractions and roots, big operators, control engineering) |
| 7 | Mathematical sentences (quantifiers, sets, vectors) | math-v5, `step = 7` (logic, vectors and sets) |

Steps 1 to 4 are written on the Evaluate page (`?path=1` to `?path=4`):
the line model reads each prompt as the writer goes, and the export is the
usual word capture ZIP with its readings. Steps 5 to 7 are written on the Evaluate page too
(`?path=5` to `?path=7`): the prompts of the broad maths diagnostic list
(`data/prompts/math-v5.toml`, set 5) whose `step` is the step's, in list
order, read by the maths model. Their ZIP is the maths capture format of set
5 with the readings, dev and test prompts mixed, as every set-5 capture. A
test formula's reading is not shown while the writer writes: it shows with
the results, once the ink is final, and a test formula can't be redone, so
test ink is never rewritten after seeing what the current model reads. The
capture page's `?set=5&step=N` writes the same prompts without readings.
The held-out lists (line-heldout-v1, maths set 4) are never part of the
path.

## Prompt list

The prompts of steps 1 to 4 are in
[`data/prompts/path-v1.toml`](../../data/prompts/path-v1.toml), list
`inkcommons-path-prompts` version 1 (path-v1). The project wrote them (no
quotations, no brand names, no personal data) and dedicates them to the
public domain under CC0 1.0.

- 155 prompts, `p001` to `p155`, and 4 `future` prompts (`p156` to `p159`)
  with the plus-minus sign, which the preview model's alphabet lacks. The
  pages never offer future prompts.
- Each prompt has a step, a part (each step has two, written in order), a
  category of the text prompt pools (`letters`, `words`, `sentences`,
  `numbers` or `symbols`), a language (`und` for both pages, `en` or `fr`)
  and an output type (by default that of its category, as in text-v2).
- Per step and language: step 1, 36 prompts (20 letters, 16 joined groups);
  step 2, 33 (20 digits and decimals, 13 signs); step 3, 26 (16 words and
  10 sentences in the page language); step 4, 26 (18 numbers with units, 8
  numbers).
- A decimal of language `und` is shown in the page's convention, as for
  text-v2 ([text-prompts.md](text-prompts.md)). A decimal with a unit is
  written twice, a French and an English prompt (`3,5 km` and `3.5 km`).
- These prompts are for training and for the writer's own feedback. They
  are not a held-out set. None is a text of the held-out line list.

`inkrec path-prompts data/prompts/path-v1.toml out.js` checks the list and
writes the site copy (`recognition/path-prompts.js`: `pool`, `steps` with
each step's key, parts and draw category, and `prompts`). It checks:

- characters from the pinned model's alphabet (future prompts: at least one
  outside it), allowed by the prompt's output type;
- NFC, trimmed, no double spaces, at most 64 characters;
- ids `p` and three digits, unique; known steps, parts, categories,
  languages and output types; steps and parts in order;
- no text twice in a step and language, no held-out line text;
- 12 to 40 prompts per step and language, each part present.

Prompt ids are never renumbered or reused. A changed text needs a new list
version.

## Export format

A path step is one Evaluate run, written in list order: the step's prompts
offered in the run's language. Its ZIP is the word capture format
([ingest.md](ingest.md)) with the run's readings. The manifest records the
run as a draw, so `inkinbox` checks it as any drawn run:

```json
"draw": {
  "pool": "inkcommons-path-prompts", "version": 1, "sha256": "…",
  "category": "letters", "seed": 0, "count": 36, "ids": ["p001", "…"]
}
```

- `category` is the step's category when all its prompts share one (step
  1, `letters`), `mixed` otherwise.
- `seed` is 0: a path run is never shuffled.
- `ids` are the step's prompts in the run's language, in list order.
- The run summary's `set` is `path-<key>`: `path-letters`, `path-digits`,
  `path-words` or `path-units`.

Each sample has its `promptId`, `category` and `outputType`, as in a drawn
run. `inkcommons_eval::path_prompts::check_draw` checks a path manifest
against the list and returns its step. A path run kept in the Evaluate
page's session goes into a session ZIP like any other run
([session-capture.md](session-capture.md)).
