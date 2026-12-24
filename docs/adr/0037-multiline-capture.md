# 0037 · Multi-line capture prompts and scoring

- Status: accepted (2026-12-24, maintainer decision)
- Date: 2026-12-19
- Task: Multi-line capture (maintainer's request: "capture multi-lignes")

## Context

The recognizer segments a page of ink into lines (`lines::segment_lines`)
and reads them one by one. Until now, the only real ink for measuring this
has been single words and single formulas. The capture page therefore
needs a mode where writers copy texts over several lines. Its ink must
measure two things: whether the segmentation finds the right lines, and
how well the lines read.

## Decision

- **A fixed prompt list**, `data/prompts/multiline-v1.toml`.
  - 32 original texts, French and English, under CC0.
  - 2 to 4 lines, with features chosen to stress segmentation: short and
    long lines, unequal lines, descenders over ascenders, digits and
    punctuation, indented lines, and one free paragraph per language and
    split where the writer chooses the breaks.
  - `inkrec multiline-prompts` checks the list and writes the site copy.
- **Truth keeps the line breaks.** The truth of a written prompt is its
  lines joined by `\n`.
  - The manifest and the InkML `truth` annotation hold real line breaks.
  - `refs.tsv` and hypothesis files escape them (`\n`, `\t`, `\\`).
  - A free prompt has no expected breaks and is compared without them.
- **A new capture kind**, `"kind": "multiline"`, in the word and maths ZIP
  dialect. Its samples carry:
  - `text` (the truth);
  - `lines` (the count shown, or null for a free prompt);
  - `lang`;
  - `guides` with the paper, by default writing lines;
  - optional `strokeLines`.
- **Evaluation only.** Half the prompts of each language are `dev`, which
  becomes the `valid` corpus split; the other half are `test`. Test samples
  are read once, on the maintainer's signal, as for maths. No multi-line
  capture goes to training.
- **Scoring**, in `inkcommons_eval::multiline_score` and
  `inkrec score-lines`:
  - lines found against lines expected;
  - per-line CER after an order-preserving alignment of read lines to
    expected lines;
  - full-text CER with and without breaks;
  - line assignment accuracy when stroke-to-line truth exists.

## Consequences

- Real captures have no stroke-to-line truth unless the page later asks for
  `strokeLines`. Assignment accuracy is measured on synthetic ink until
  then.
- A sample whose lines merge into one read line scores well without breaks
  and badly per line. This is the intended signal for segmentation errors.
- Future lists add versions. Prompt ids are never reused.
- Follow-up work (separate pull requests):
  - `inkcorpus convert --format multiline-capture`;
  - `inkinbox` validation and routing, with line boxes in the viewer;
  - the site's capture mode and Evaluate report.
