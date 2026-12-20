# Does an open upper bowl change a g into a y?

Use this local probe for a horizontal line of isolated lowercase letters, **one letter per pen stroke**. It compares the optical evidence for g, y and 9 with the actual decoder output. It does not label samples, train a model or change recognition in an editor.

## Reproduce

Supply a line model, its alphabet, a French four-gram language model and a local InkML file. Use the same files as the reader under test. For the M2.10 bundle see the [model card](../../docs/models/m2.10-preview.md). Use a private output directory outside this repository. Reports contain recognised text. Do not commit reports on personal ink.

```sh
cargo run --locked -p inkcommons-eval --example upper_bowl -- \
  "$MODEL/model.safetensors" "$MODEL/model.alphabet.txt" \
  "$MODEL/lm/fr-4.lm" "$INK" > "$PRIVATE/report.json"
```

The report records SHA-256 digests of the three model files. The experiment is deterministic. The original file is read once and never written.

## Reading the report

- `line` gives the complete unmodified line. `strokes` follows pen order. For each measured stroke, `rows[0]` is the unmodified letter in isolation. Context, spacing and normalisation can all change the result.
- `optical` uses beam search without language scoring or insertion bonuses. `auto` and `text` use the French LM with order 4, weight 0.35, word bonus 1.5 and character bonus 1. All three use a beam of four, four candidates and no test-time augmentation. Text excludes digits. An empty string is a blank reading. A missing candidate is null.
- `logGOverY` is the natural log CTC likelihood of exactly g minus that of exactly y, summed over alignments before language scoring. Positive favours g. `logGOverNine` compares g and 9 the same way. These contrasts still work when neither letter wins. They are not confidence percentages.
- `contact` records an exact crossing or touch between the incoming arc and the return from the bowl bottom to its tip. The segments can touch before reaching the tip, even with a nonzero tip gap.
- `tipGap` measures the distance from the returning tip to the closest point on the incoming arc, divided by the vertical distance from tip to bowl bottom. Zero means contact at the tip. It is not a binary test for intersections elsewhere.

## Two interventions on the same stroke

The probe finds a down-up-down movement in the upper half, ignoring reversals smaller than 10% of glyph height. It identifies the first bowl bottom, the top of the return and the leftmost sample before the bottom. These are zero-based landmarks on the original stroke. Strokes without a matching turn and strokes above 1,024 points are skipped to bound the segment comparison.

1. `rows` removes a progressively longer prefix, up to the left edge, in at most 32 steps. The remaining samples are untouched.
2. `squeezed` compresses the incoming arc horizontally towards the left edge in steps of 10%. This keeps point count, y coordinates, time, pressure and every sample from the left edge onwards. When the stroke already starts at the left edge there is no arc to compress.

Compare the measured gap and score at each step. Neither intervention guarantees a monotone gap. Both can change slope, path length and resampling. A change in preference supplies evidence of sensitivity to the upper shape, without isolating closure from those other cues. The lower loop is never edited.

## Limits

The landmarks assume a left-to-right hand with a long descender. Joined letters, multi-stroke letters and lead-in hooks may produce incorrect landmarks. Inspect the input before interpreting a result. Do not derive a universal cutoff from one writer. Before changing the decoder, evaluate natural g/y pairs across writers and include real digits, particularly 9, as controls. Keep the existing held-out test set out of tuning.
