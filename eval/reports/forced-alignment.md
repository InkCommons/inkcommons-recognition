# M5.3 · CTC forced alignment

[Issue #55](https://github.com/InkCommons/inkcommons-recognition/issues/55) · [ADR 0016](../../docs/adr/0016-ctc-forced-alignment.md) · 2026-12-17

**Text-only comparison now reports zero findings on the unchanged
fixtures. It compares 8/20 letters and abstains on 12/20.** Treating
every dense link as trustworthy produced 15 false findings. The trained
model read all three lines correctly. Directly supplied text and the
first decoded transcript gave identical results through `compare_text`.
Mean point IoU remains 0.8147 for dense links and 0.0335 for sparse links.

## Character boundaries

For each scalar with engine ink, form the set of original (stroke, point)
pairs across its ranges. Divide the intersection size by the union size
for the estimated and engine sets. Average these IoUs with equal weight
per letter. Include all delayed marks. The space in “Hello world” has a
CTC emission and a source link but no engine ink. Exclude it from both
IoU and coverage. Indices below are zero-based Unicode scalar offsets.

| Fixture | Index | Scalar | Trained IoU | Random IoU |
| --- | ---: | --- | ---: | ---: |
| fr · connected | 0 | é | 0.8788 | 0.0259 |
| | 1 | t | 0.8854 | 0.4404 |
| | 2 | é | 0.9574 | 0.0296 |
| fr · ecole | 0 | b | 1.0000 | 0.0461 |
| | 1 | o | 0.8381 | 0.0000 |
| | 2 | n | 0.7955 | 0.0000 |
| | 3 | j | 0.9441 | 0.0000 |
| | 4 | o | 0.8889 | 0.0000 |
| | 5 | u | 0.8640 | 0.1462 |
| | 6 | r | 0.9333 | 0.0000 |
| en · everyday | 0 | H | 0.5238 | 0.1556 |
| | 1 | e | 0.3275 | 0.0000 |
| | 2 | l | 0.7919 | 0.0000 |
| | 3 | l | 0.9091 | 0.0000 |
| | 4 | o | 0.8993 | 0.0000 |
| | 5 | space | — | — |
| | 6 | w | 0.9069 | 0.0000 |
| | 7 | o | 0.6803 | 0.0000 |
| | 8 | r | 0.5455 | 0.0000 |
| | 9 | l | 0.7703 | 0.0000 |
| | 10 | d | 0.9532 | 0.1604 |
| **Mean** | | | **0.8147** | **0.0502** |

The trained path placed the capital H emission at point zero. Splitting
the gap to e put their boundary at point 165 of trace 0. The engine
started e at 315. This explains the poor overlap despite correct text.
Horizontal proximity linked the two accents and crossbar in “été” and
the delayed dot in “bonjour” to the right letters.

## Gesture comparison before and after abstention

Coverage counts `compared` characters among those with model ink.
Use the same preset and seed as the fixture. The engine's own truth
spans gave 20/20 compared and zero findings. The
[original sparse mode](m5.3-gesture-loop.md) abstained on 15 single
points and five partial traces. For the before column pass the estimated
spans directly to `compare`. For the after column use
[`compare_text`](../../docs/spec/gesture-report.md#text-only-comparison).
Both use the same measurement thresholds.

| Trained checkpoint | Compared before | Findings before | Compared after | Abstained after | Findings after |
| --- | ---: | ---: | ---: | ---: | ---: |
| fr · été | 3/3 | 0 | 3/3 | 0 | 0 |
| fr · bonjour | 7/7 | 5 | 2/7 | 5 | 0 |
| en · Hello world | 10/10 | 10 | 3/10 | 7 | 0 |
| **Total** | **20/20** | **15** | **8/20** | **12** | **0** |

Every letter had an emission above 0.5. M5.2 attached all four delayed
strokes to the expected words. The remaining uncertainty came from joins.
Six letters in “Hello world” failed the boundary check, including H and
e, which accounted for all four major findings. The five withheld letters
in “bonjour” and one in “Hello world” changed assessment under the
alternative split. The retained letters were all of “été”, b and j in
“bonjour”, and the second l of “Hello”, w and d.

### Deliberate edits and a broader check

The [controlled tests](../../crates/gesture/tests/gesture.rs) still detect
all eight original edits with trusted spans. Five isolated edits also
produce the same findings through text alone with seeded CI weights.
These reverse the t bar, write the i dot first, split l, omit the i dot
or connect the t bar. Moving a detached t bar out of reach of M5.2 gives
`unconfirmedMark` and no findings.

With the checkpoint, halving l in “al” still triggers proportions, slant
and shape on l. **Two multi-letter edits were missed** through text alone.
For sheared “lit”, mark ownership and joins were uncertain. For a distorted
loop in “lee”, weak emissions and an uncertain join prevented feedback.

The optional test also generates ten prompts in all ten Cursive presets
in memory, with source seed 7. It compares each line with its own hand.
There were zero findings on 188/570 assessed letters with reference seed
7 and on 184/570 with seed 42. The one-frame sensitivity check removed
two minor findings seen with seed 42 during development.

These are synthetic development checks. The same engine supplies the
ink and reference, and its relative arc lengths help test the splits.
This favours the comparator, especially with identical seeds. M5.2 can
confirm a word without confirming an individual mark's letter. How much
coverage and precision survive on consented handwriting remains open.

### Seeded control in CI

With the **supplied transcripts**, raw random-weight links yielded 20/20
compared and 38 findings (3, 15 and 20 in fixture order). All 20 letters
now abstain for weak emissions, with zero findings. With the
**decoded text**, the untrained model emitted 118 unrelated characters.
Coverage below uses those longer readings as denominators. They cannot
be compared by scalar index against the engine transcripts. The table
shows the raw links. With `compare_text` all 118 abstained, with zero findings.

| Fixture | Sparse coverage | Sparse findings | Dense coverage | Dense findings |
| --- | ---: | ---: | ---: | ---: |
| fr · été | 0/25 | 0 | 25/25 | 46 |
| fr · bonjour | 1/26 | 1 | 26/26 | 44 |
| en · Hello world | 0/67 | 0 | 67/67 | 122 |

## Inputs and reproduction

- Three [InkML fixtures](../fixtures/) from MIT Cursive `9bc97a1`, seed
  7, with the original profile truth spans. No real ink or downloads.
- [Local M2.2 checkpoint](../../docs/models/m2.2-expanded-prompts.md)
  `100cd23a501f-20`, SHA-256
  `de33929c32362ad3f152961169c1202289bb1a3348927861ff7e32a57234eef4`.
  The loader checks the alphabet digest. Keep the weights local pending
  licence review.
- [Test control](../../crates/gesture/tests/support/mod.rs) generated
  in memory, xorshift32 seed 7, one bidirectional layer with four units
  per direction and 15 classes. Both use v1 features, step 0.15, zero
  slopes, default Rust beam 16, five candidates, no sidecars. Rust 1.98.1.
- The [mapping rules](../../docs/architecture.md#forced-alignment) use
  only ink, the target and the model. The test checks source coverage
  and snapshot validation, then verifies that only the first candidate's
  links can change.

From the repository root, run the ordinary control and the optional
checkpoint test with a local model directory.

```sh
cargo test --locked -p inkcommons-gesture --test forced_alignment -- --nocapture
export INKCOMMONS_TRAINED_DIR="$PWD/models/m22-expanded"
cargo test --locked --release -p inkcommons-gesture --features serde --tests -- --include-ignored --nocapture --test-threads=1
cargo run --locked --release -p inkcommons-gesture --features serde --example gesture -- \
  eval/fixtures/connected-ete.inkml connected align "$INKCOMMONS_TRAINED_DIR" été
```
