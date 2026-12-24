# Held-out line capture

The website's capture page has a held-out line mode at
`/recognition/capture/?set=line-heldout` (dev prompts) and
`?set=line-heldout&split=test` (test prompts). The writer copies one short
line per sample: letters, words, sentences, numbers or symbols. The ink
evaluates the line model (M2.10) on texts it never trained on.

Word and Evaluate captures draw their prompts from the text prompt pools
(`data/prompts/text-v2`, [text-prompts.md](text-prompts.md)). A model
fine-tuned on such captures has seen those texts. The M8.11d diagnostic
showed that maths readings gained much more on prompts seen in training
than on new ones ([report](../../eval/reports/m8.11d-real.md)). Line dev and
test sets therefore use their own prompts, which are in no pool.

## Prompt list

The prompts are in
[`data/prompts/line-heldout-v1.toml`](../../data/prompts/line-heldout-v1.toml),
list `inkcommons-line-heldout` version 1 (line-heldout-v1), in French. The
project wrote the texts (no quotations, no brand names, nothing from
captures) and dedicates them to the public domain under CC0 1.0.

- 80 prompts, `h01` to `h80`, 16 per category: `letters`, `words`,
  `sentences`, `numbers` and `symbols`.
- Each category has 8 `dev` prompts and 8 `test` prompts.
- The category fixes the output type the reading uses:

  | Category | Output type |
  | --- | --- |
  | `letters` | `text` |
  | `words` | `text` |
  | `sentences` | `text` |
  | `numbers` | `number` |
  | `symbols` | `inline-math` |

- Numbers of more than four digits are grouped by three with a plain space
  (U+0020), because the model's alphabet has no narrow space. Phone-like
  numbers are grouped by two. Each split has at least three numbers of nine
  digits or more, so the "final digit missing" rate can be measured.

`inkrec line-prompts data/prompts/line-heldout-v1.toml out.js` checks the
list and writes the site copy (`export const list` with the SHA-256 of the
list file, and `export const prompts` with each prompt's `id`, `category`,
`split`, `outputType` and `text`). It checks:

- characters from the pinned model's alphabet;
- characters allowed by the category's output type;
- NFC, trimmed, no double spaces, at most 64 characters;
- no text of the text-v2 pools (offered or future);
- no text twice;
- equal dev and test sizes, at least 8 each per category;
- at least three long grouped numbers per split.

Prompt ids are never renumbered or reused. A changed text needs a new list
version.

## Export format

The page writes one store-only ZIP, `inkcommons-line-heldout-capture.zip`,
in the dialect of the multi-line capture
([multiline-capture.md](multiline-capture.md#export-format)):

| File | Content |
| --- | --- |
| `manifest.json` | Session manifest, below |
| `refs.tsv` | One line per sample: `line-0001<TAB>h01<TAB>b d` |
| `line-0001.inkml` … | One InkML document per confirmed sample |

```json
{
  "version": 1,
  "kind": "line",
  "prompts": { "list": "inkcommons-line-heldout", "version": 1, "sha256": "…" },
  "split": "dev",
  "language": "fr",
  "device": "unspecified | phone | tablet | computer",
  "input": { "method": "stylus-screen", "guessed": "stylus-screen" },
  "units": { "X": "CSS px", "Y": "CSS px", "T": "ms from first point of sample", "F": "PointerEvent.pressure" },
  "contributor": { "version": 1, "credit": "anonymous", "uses": { "evaluation": true, "training": false } },
  "licence": { "id": "CC-BY-4.0", "url": "https://creativecommons.org/licenses/by/4.0/legalcode.en", "accepted": true },
  "publishable": true,
  "confirmation": "sample",
  "samples": [
    { "id": "line-0001", "file": "line-0001.inkml", "prompt": "h01",
      "text": "b d", "category": "letters", "outputType": "text", "lang": "fr",
      "startedAt": "2026-12-19T17:03:23.758Z", "endedAt": "2026-12-19T17:03:31.204Z",
      "confirmed": true, "pointerTypes": ["pen"],
      "guides": { "xHeight": 30, "lineHeight": 115.4, "baselineY": 80.8, "unit": "CSS px",
                  "paper": "lines", "paperSize": 115.4, "ruling": "…" } }
  ]
}
```

- The optional `writer` profile ([writer-profile.md](writer-profile.md))
  has the same form and rules as in the other captures.
- `split` is `dev` or `test`: the page shows the prompts of that split only,
  in list order, and every sample's prompt has that split.
- `language` is `fr`, and every sample's `lang` equals it.
- `text`, `category` and `outputType` equal the prompt's in the list named
  by `prompts`.
- `guides` has the form of the maths and multi-line captures' `guides`,
  including `paper`, `paperSize`, `margin` and `ruling`. The default paper
  is `"lines"`, and the page records the paper the writer chose.
- `input`, `contributor`, `licence`, `publishable`, `pressure`,
  `pointerTypes`, `startedAt` and `endedAt` have the same form and rules as
  in the multi-line capture. There is no `reading`: the page does not read
  the ink, and intake refuses any other field.

For each sample the writer ticks "I wrote this text as shown" before
confirming. The writer can also clear and rewrite, or skip.

### InkML

Each document uses the capture profile (X, Y, T, F channels and the
`inkcommons-profile` annotation). It has these annotations:

- `truth`: the text;
- `source`: `inkcommons-line-heldout-capture`;
- `language`: `fr`;
- `prompt`: the prompt id.

Traces are kept exactly as captured.

## Splits and routing

| Prompt split | Registry split | Use |
| --- | --- | --- |
| `dev` | `dev` | model selection and reports |
| `test` | `test` | read once, on the maintainer's signal |

Held-out line captures never go to training, whatever the contributor's
`uses`: the list is an evaluation list. `inkinbox` refuses the train route
for them ([registry.md](registry.md)), treats a test capture like a maths
test list (never analysed from the page without the one-time flag) and
does not feed them to any public dataset. They stay private
(`~/inkcommons-private`); for M2.10 they never leave the maintainer's
machine.

## Held-out texts in training pools

No held-out prompt text may be drawn as synthetic training ink. The one
list is `inkcommons_eval::heldout` (crates/eval/src/heldout.rs): every
test and dev prompt of this list, of the multi-line list and of the maths
lists 1 to 5 (canonical and written LaTeX), compared after NFC and with
runs of whitespace collapsed. The same list seals captures in `inkinbox`
([registry.md](registry.md)).

- `inksynth` removes these texts from the train split of every text
  register when it draws prompts, after loading and checking the lists.
  The registered files, their SHA-256, their line counts and the valid
  and test splits stay byte-identical. The corpus manifest records the
  number removed as `held_out_removed`.
- `inkrec held-out-texts` prints the list, one text per line, for Julia.
  `ml/scripts/campaign.jl` (`just train`) requires a corpus with
  `held_out_removed` and leaves out any training sample whose truth is on
  the list, as well as the synthetic validation texts.
- The synthetic formula grammars 2 and 3 already leave held-out formulas
  out ([math-capture.md](math-capture.md)).
- A test (`no_held_out_prompt_text_is_drawn_for_training` in
  crates/synth) fails if any held-out text is left in a training pool as
  drawn, for the embedded register and every `data/texts*.toml`.

Before 2026-12-24, five single-word prompts of this list (two test, three
dev) were in the train split of the French word pool and could be drawn
as synthetic training ink. Corpora generated before then keep them.
