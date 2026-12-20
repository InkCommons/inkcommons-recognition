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

## Optional decoder experiment

`CtcRecognizer::recognize_with_bowls(ink, options, beam)` uses the ordinary model and beam. The report calls it for `autoWithBowls`. The usual decoder and model inputs are unchanged. No model was trained. The thresholds below are exploratory.

- Measure the original samples in screen coordinates. `upperArea` and `lowerArea` are signed areas closed by a straight segment, divided by each part's bounding box area. Positive means clockwise. `recovery` measures how much of the descent the pen climbs back up before lifting. A nonzero area alone does not establish a closed loop.
- Require an upper area at most −0.15, a lower area at least 0.10 and recovery at least 0.35. Support g on contact or a gap at most 0.35. Support y without contact at a gap of at least 0.65. This leaves an undecided region.
- Compare the first choice to at most three alternatives, each with more than half its score. Accept only one substitution between g and y or from an isolated 9 to one of these letters. Both alignments must point to the same single stroke, shared with no other non-space character. Protect a 9 next to any non-space character. For a standalone 9 also require the optical CTC score of the whole alternative to be higher.
- Double the first supported alternative's score, move it and its alignment together and normalise the scores again. The method cannot restore a candidate missing from the beam. It abstains outside Auto and Text, above 4,096 frames or 128 characters and on strokes above 1,024 samples.

The intervention tables keep the original landmarks for measurement. The decoder independently finds landmarks on each altered stroke, so a large cut can also remove its evidence.

## Paired synthetic check

```sh
cargo run --release --locked -p inkcommons-synth --example bowl_eval -- \
  "$MODEL/model.safetensors" "$MODEL/model.alphabet.txt" \
  "$MODEL/lm/fr-4.lm" > "$PRIVATE/synthetic.json"
```

The check compares top readings and Unicode character edit counts with the same French Auto settings in both branches. It validates every adjusted result against the input. The output includes model file digests and case identifiers.

- Cursive uses all ten hands, seeds 0 through 5, fourteen strings including words and numbers, both original and skewed. For isolated g it also takes the first prefix cut leaving no contact and a gap in [0.15, 0.30], if one exists.
- The independent curve family varies the starting angle of an ellipse, width, slant and descender depth. Its 9 ends before the upward return. The seed field here is the zero-based index of the parameter combination. These constructed cases probe the heuristic and do not estimate real-world accuracy.
- The arch family gives g and y the same U-shaped turn and descender, varying only the incoming arc for a fixed width, slant, depth, rightward sweep and exit length. The 9 follows the closed g until it stops at the bottom of the stem. An automated check compares the shared coordinates exactly.
- After the first 3,045 cases produced no changes, we added an exploratory early-lift sweep. Each of the 810 paired letters also stops after 18, 16 or 14 of the 20 return segments. All three variants retain the same case index and label. They are correlated examples. Digits already stop before the return.

### M2.10 results

Weights `5c3a2c1097428c2fbae88b7da9ba7a6939bca05f2740de89235ceb3bdb46e354`, alphabet `ed1260366d9dd503af7c00ec5aea8cbc778be2aff827bd29d033bdeefc9ccc76`, French LM `34f6780021750194f4d3807ec12df0dd698030660124cb261b4f5cd8b59b6474`.

| Family | Cases | Exact before | Exact after | Top readings changed |
| --- | ---: | ---: | ---: | ---: |
| Cursive, including 54 small openings | 1,734 | 1,583 | 1,583 | 0 |
| Elliptical curves | 420 | 403 | 403 | 0 |
| Paired arches | 891 | 857 | 857 | 0 |
| Return at 90% | 810 | 794 | 794 | 0 |
| Return at 80% | 810 | 778 | 782 | 4 |
| Return at 70% | 810 | 746 | 746 | 0 |
| Total | 5,475 | 5,161 | 5,165 | 4 |

The four changes were all corrections from 9 to g at 80% return (arch indices 270, 432, 433 and 470). Character edits fell from 408 to 404. No top reading got worse on this grid. The thresholds and decoder were unchanged throughout the sweep.

All 801 cases containing 9 retained their baseline reading. This includes 57 cases that were already wrong. The paired arches had no direct g/y substitution in the baseline. All 486 g samples were read correctly, 315 of 324 y samples were read correctly and the other nine returned no text. A reranker cannot repair an empty beam.

This run demonstrates neither a general accuracy gain nor adequate coverage of real g/y errors. Keep the option experimental. Unit tests with deliberately close candidates check both directions, near closure, the undecided range, digit protection and alignment preservation.

## Limits

The landmarks assume a left-to-right hand with a long descender. Joined letters, multi-stroke letters and lead-in hooks may produce incorrect landmarks. Inspect the input before interpreting a result. Do not derive a universal cutoff from one writer. Before changing the default decoder, evaluate natural g/y pairs across writers and include real digits, particularly 9, as controls. Keep the existing held-out test set out of tuning.
