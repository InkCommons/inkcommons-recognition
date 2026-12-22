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
- `optical` uses beam search without language scoring or insertion bonuses. `bonuses` adds a word bonus of 1.5 and character bonus of 1. `auto` and `text` keep both bonuses and add the French LM with order 4 and weight 0.35. All four use a beam of four, four candidates and no test-time augmentation. Text excludes digits. An empty string is a blank reading. A missing candidate is null.
- `logGOverY` is the natural log CTC likelihood of exactly g minus that of exactly y, summed over alignments before language scoring. Positive favours g. `logGOverNine` compares g and 9 the same way. These contrasts still work when neither letter wins. They are not confidence percentages.
- `contact` records an exact crossing or touch between the incoming arc and the return from the bowl bottom to its tip. The segments can touch before reaching the tip, even with a nonzero tip gap.
- `tipGap` measures the distance from the returning tip to the closest point on the incoming arc, divided by the vertical distance from tip to bowl bottom. Zero means contact at the tip. It is not a binary test for intersections elsewhere.

## Two interventions on the same stroke

The probe finds a down-up-down movement in the upper half, ignoring reversals smaller than 10% of glyph height. It identifies the first bowl bottom, the top of the return and the leftmost sample before the bottom. These are zero-based landmarks on the original stroke. Strokes without a matching turn and strokes above 1,024 points are skipped to bound the segment comparison.

1. `rows` removes a progressively longer prefix, up to the left edge, in at most 32 steps. The remaining samples are untouched.
2. `squeezed` compresses the incoming arc horizontally towards the left edge in steps of 10%. This keeps point count, y coordinates, time, pressure and every sample from the left edge onwards. When the stroke already starts at the left edge there is no arc to compress.

Compare the measured gap and score at each step. Neither intervention guarantees a monotone gap. Both can change slope, path length and resampling. A change in preference supplies evidence of sensitivity to the upper shape, without isolating closure from those other cues. The lower loop is never edited.

## Optional decoder experiment

`CtcRecognizer::recognize_with_bowls(ink, options, beam)` uses the ordinary model and beam. Each mode also has a `WithBowls` reading, for example `autoWithBowls`. The usual decoder and model inputs are unchanged. No model was trained. The thresholds below are exploratory.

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

## Comparing language scoring and geometry

Use the same frozen weights for both passes. Repeat the synthetic command above
with no flag (Auto), then with `--optical`, `--bonuses` and `--text` after
the LM path. The LM file is parsed in every run. Only Auto and Text use it
for decoding. All eight sweeps use the same cases. Compare modes within a
checkpoint before comparing checkpoints.

For real words, use the [PluColl deposit by Lambert Schomaker](https://zenodo.org/records/7894283)
([CC BY 4.0](https://creativecommons.org/licenses/by/4.0/)), converted to
NLUK v1 with seed 1729. The reader reverses the upward Y axis in memory.
Only the English validation index is read, with 245 words from seven
writers and 1,792 reference characters. There are 56 words containing
lowercase g or y and no examples of 9. Use the English LM with its
training sidecar from M2.4c. Its SHA-256 is
`2d53e7af2e08c7309b2a335cd645fda1766395a162db6f207e69aa1bbe3539d3`.
The M2.8 weights have SHA-256
`1dba15855c0857e03d73d835f5e6ba1c6c1e04087c786ee0942fd7948860fdd3`.
Both checkpoints use the alphabet and French LM above.

```sh
cargo build --release --locked -p inkcommons-eval --bin inkrec
# Use a fresh private output root for each checkpoint.
compare() {
  name=$1
  shift
  target/release/inkrec batch "$MODEL/model.safetensors" "$PLUCOLL" valid \
    "$OUT/$name" --mark-order strokes --compare-bowls "$@"
}
compare optical --beam 4
compare bonuses --beam 4 --lm "$LM" 4 0 1.5 1
compare auto --beam 4 --lm "$LM" 4 0.35 1.5 1
compare text --output-type text --beam 4 --lm "$LM" 4 0.35 1.5 1
```

The `bowl_comparison` counters in each `run.json` report the paired
outcome. Retain the output files locally. In the bonuses run the LM
weight is zero. No test split was opened.

### English validation words

| Mode | M2.8 exact | M2.8 edits | M2.10 exact | M2.10 edits |
| --- | ---: | ---: | ---: | ---: |
| Optical | 51 | 364 | 63 | 376 |
| Bonuses | 51 | 384 | 62 | 393 |
| Auto | 74 | 323 | 71 | 344 |
| Text | 77 | 320 | 73 | 336 |

The tie-break changed zero first choices across the eight runs. None
of the word errors was a single g/y swap. Other errors in the same word
can obscure such a confusion. This split cannot measure the correction
rate for isolated g/y errors or the risk to digits. Auto hypotheses were
byte-identical to ordinary batch output for each checkpoint.

### Synthetic controls across both checkpoints

The table separates the 4,674 cases without a 9 from the 801 cases containing a 9. Text excludes digits by design. The first two count columns give exact readings before and after the geometric tie-break. Swaps count errors where the only difference from the reference is a lowercase g in place of y or vice versa.

| Model | Mode | Without 9 | With 9 | Single g/y swaps | Fixes | Regressions |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| M2.8 | optical | 4189 → 4189 | 464 → 464 | 0 → 0 | 0 | 0 |
| M2.8 | bonuses | 4347 → 4347 | 523 → 523 | 1 → 1 | 0 | 0 |
| M2.8 | auto | 4171 → 4171 | 563 → 563 | 0 → 0 | 0 | 0 |
| M2.8 | text | 4252 → 4252 | 0 → 0 | 0 → 0 | 0 | 0 |
| M2.10 | optical | 4422 → 4422 | 690 → 690 | 0 → 0 | 0 | 0 |
| M2.10 | bonuses | 4484 → 4484 | 703 → 703 | 0 → 0 | 0 | 0 |
| M2.10 | auto | 4417 → 4421 | 744 → 744 | 1 → 1 | 4 | 0 |
| M2.10 | text | 4545 → 4545 | 0 → 0 | 0 → 0 | 0 | 0 |

The Auto sweep on M2.10 reproduced every baseline and adjusted reading in
the original 5,475 rows. The only corrections were the four early pen
lifts above. The single direct swap in that Auto run was `9 kg` read as
`9 ky` (Manuscript, seed 5, skew). Inspection of the four candidates shows
the correct text was absent and the k and y shared one stroke. Even a
perfect isolated-letter test could not select the missing candidate.

These checks support keeping the tie-break opt-in. The word and synthetic
results rank the checkpoints differently. Compare on a separate set of
natural, joined handwriting and true digits before making a default change.

## Can the reader flag a missing joined alternative?

`CtcRecognizer::recognize_with_joined_hint` returns the usual beam result and
an optional suggestion for review. Try it on a line ending in a lowercase
word of at least two letters ending in g or y. Only the last letter can
change. The suggestion has no confidence score and may be absent from the
beam. The reader keeps the original scores, text, spans and ink.

The recogniser reuses one optical pass. It aligns the best text and the
swapped ending separately, then maps both to the original ink. Each last
letter must occupy one range contiguous with the preceding letter on the
same pen stroke. Both ranges must reach the same stroke end. The probe
uses only their intersection. Sparse emission spans would miss part of the
gesture, while using the whole stroke could measure a loop of the k.

Starting at the deepest point, walk backwards through the return tip, the
bottom of the upper arc and its entry. Each turn must reverse by at least
10% of the suffix height. Require a descent below the upper arc at least
as deep as that arc. Then apply the isolated probe's gap, contact, winding
and recovery tests. A cut-off entry, a weak return or an ambiguous opening
does not justify a hint.

This experiment runs only in Auto or Text mode without a lexicon. It skips
lines above 4,096 frames, readings above 128 Unicode scalars and suffixes
above 1,024 points. Digit protection applies to the **decoded** word.
A misread digit could already look like a lowercase letter at this stage.

### Reproduce the joined sweep

```sh
cargo run --locked --release -p inkcommons-synth --example bowl_eval -- \
  "$MODEL/model.safetensors" "$MODEL/model.alphabet.txt" \
  "$MODEL/lm/fr-4.lm" --joined > joined.json
```

The example checks equality against a separate ordinary beam call on
every sample. The report includes input hashes, prompts, seeds and all
suggestions. The before/after counts simulate **accepting every hint**.
The paired inputs include invented contrasts such as `9 ky` to test
geometry independently of whether a unit makes sense. The control group
covers isolated characters, digits, identifiers and words with other
endings. Each prompt uses every Cursive hand, seeds 0 through 5, both
unchanged and with the same horizontal skew as the earlier sweep.

### M2.10 results on the synthetic contrasts

French Auto with the same model, alphabet, LM and beam width four as above.
The ordinary result was identical on all 2,400 inputs.

| Inputs | Exact before | Hints | Exact if accepted | Direct g/y errors before → after | Correct readings lost |
| --- | ---: | ---: | ---: | ---: | ---: |
| 1,200 paired endings | 1,141 | 4 | 1,145 | 7 → 3 | 0 |
| 1,200 controls | 1,161 | 0 | 1,161 | 0 → 0 | 0 |

All four suggestions change y to g in skewed Manuscript. Three recover
`kg` (seeds 0, 1 and 5), one recovers `9 kg` (seed 5). Only `kg` at seed 1
was in the four candidates. For `9 kg`, the shared stroke ends at point
723 (exclusive). The two final ranges start at 351 and 315. On their
intersection the upper gap is 0.257 bowl depths without contact.

These are correlated synthetic variants of one ending, including the case
that motivated the probe. They give no evidence of a benefit on independent
writers or of the accuracy of y suggestions on natural handwriting. Three
direct swaps still received no suggestion. Keep the diagnostic opt-in.

## Limits

The landmarks assume a left-to-right hand with a long descender. Joined letters, multi-stroke letters and lead-in hooks may produce incorrect landmarks. Inspect the input before interpreting a result. Do not derive a universal cutoff from one writer. Before changing the default decoder, evaluate natural g/y pairs across writers and include real digits, particularly 9, as controls. Keep the existing held-out test set out of tuning.
