# Graphometry: text-to-ink alignment on synthetic ink

Date: 2026-12-24. Task M5.5 (ADR 0043). Synthetic ink only; no real
capture was read for this report.

## Question

Style profiles need a character index on every point. Filed captures
carry the prompt text but no per-character spans. How accurately does the
CTC forced alignment of the line model place the known text on the ink,
and can its confidence reject wrong alignments without guessing?

## Method

`cargo run --release -p inkcommons-graphometry --example align_eval -- MODEL_DIR OUT.tsv 600 SEED [--capture]`

- The pinned Cursive engine writes 600 samples per run: half are isolated
  words and half are lines of 2 to 4 words, drawn from 66 French and
  English words with accents. Each sample uses one of three school hands
  (Traditionnelle, Ecole, Eduscol2013A), with random slant, width, word
  spacing, speed, variation and size.
- With `--capture`, the ink is also rotated by U(−3°, 3°) and jittered by
  U(0, 0.02) engine units. Seed 1 is clean and seed 2 has capture
  degradations.
- The known text is aligned with `CtcRecognizer::force_align`. The spans
  are turned into one character index per point (`align::letters_from_spans`).
- Accuracy is the share of points whose index matches the engine's own
  letter index.
- Two controls, which a good threshold rejects:
  - a wrong text: each ink is also aligned to a different random text with
    the same number of words;
  - one wrong letter: the true text with one letter replaced by another,
    the realistic case of a mistyped or misread reference.
- Confidence (`decode::AlignmentConfidence`) has two parts:
  - `frame_margin`: the mean per-frame log probability of the forced path,
    minus that of the frame's best class;
  - the weakest character: the lowest mean probability of a non-space
    character over its frames.

## Results

All CTC alignments, before thresholds (point accuracy):

| Model | Clean, words | Clean, lines | Capture, words | Capture, lines |
| --- | --- | --- | --- | --- |
| m2.9-preview | 0.886 | 0.892 | 0.813 | 0.824 |
| m2.10-preview | 0.887 | 0.892 | 0.818 | 0.836 |

The model never failed on these texts.

With the default thresholds (`frame_margin` ≥ −0.15 and weakest character
≥ 0.05), using m2.10-preview:

| Run | Samples kept | Point accuracy of kept | Wrong texts accepted | One wrong letter accepted |
| --- | --- | --- | --- | --- |
| Clean | 90.7 % | 0.888 | 0.0 % | 0.0 % |
| Capture degradations | 37.3 % | 0.892 | 0.0 % | 0.5 % |

m2.9-preview gives the same picture: it keeps 92.2 % and 34.7 % of
samples, with accuracies of 0.888 and 0.892.

- The frame margin alone rejects wrong texts but not single wrong
  letters: at −0.1 it accepts 15 % of them on clean ink, because the
  margin is an average over the line.
- The weakest character catches single wrong letters.
- Together the two tests do better than either alone. Stricter values
  (−0.3 and 0.2, for example) keep 4 to 5 points fewer samples without
  better accuracy.
- The thresholds keep the accuracy of what is accepted at the level of
  clean ink, about 0.89. On degraded ink they reject most samples rather
  than accept worse ones.
- The remaining 11 % of point errors are expected at letter boundaries:
  the engine gives each connecting stroke to one letter, while the
  alignment splits blank frames halfway. This was not measured separately.

The stroke-gap fallback places one stroke per character when the strokes
are horizontally separate. It applied to at most 1 sample in 600 per run
(cursive ink is connected) and was exact there. It mostly serves printed digits and
letters.

## Decision

- Default thresholds: `frame_margin` ≥ −0.15 and weakest character ≥ 0.05
  (`align::Thresholds::default`).
- Default model: m2.10-preview, which matches m2.9-preview here.
- A rejected sample keeps no character index. It still counts for the
  measures that need none, never for letter shapes, joins or marks.

## Limits

- The accuracy figures come from engine ink. Real ink differs, so only the
  acceptance rate on real captures can be observed, as an aggregate count.
- The boundary convention (halfway split of connecting strokes) biases
  letter widths and join heights slightly towards the centre of joins.
