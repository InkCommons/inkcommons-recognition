# M5.3 · CTC forced alignment

[Issue #55](https://github.com/InkCommons/inkcommons-recognition/issues/55) · [ADR 0015](../../docs/adr/0015-ctc-forced-alignment.md) · 2026-12-17

**Mean character IoU rose from 0.0335 to 0.8147. Gesture coverage rose
from 0/20 to 20/20 letters.** The trained model read all three synthetic
fixtures correctly. Forcing their exact transcripts and taking the dense
first beam candidate gave identical reports. Both produced 15 spurious
findings on unchanged ink. These are development checks on three lines.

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

## Gesture comparison

Coverage counts `compared` characters among those with model ink.
Use the same preset and seed as the fixture. The engine's own truth
spans gave 20/20 compared and zero findings. The
[original sparse mode](m5.3-gesture-loop.md) abstained on 15 single
points and five partial traces. The comparator and thresholds are unchanged.

| Trained first candidate | Sparse coverage | Dense coverage | Dense findings |
| --- | ---: | ---: | --- |
| fr · été | 0/3 | 3/3 | None |
| fr · bonjour | 0/7 | 7/7 | 3 slant, 2 shape, all minor |
| en · Hello world | 0/10 | 10/10 | 4 slant, 5 shape, 1 proportions |

Twelve letters attracted findings. All four major findings were on H
(shape) and e (shape, slant and proportions). Even complete coverage
can lead to misleading feedback. Prefer engine spans when available.
How should uncertain boundaries and ambiguous delayed marks trigger
abstention before showing these cues to learners?

### Seeded control in CI

With the **supplied transcripts**, random weights still yielded 20/20
compared and 38 findings (3, 15 and 20 in fixture order). With the
**decoded text**, the untrained model emitted 118 unrelated characters.
Coverage below uses those longer readings as denominators. They cannot
be compared by scalar index against the engine transcripts.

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
- [Test control](../../crates/gesture/tests/forced_alignment.rs) generated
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
cargo test --locked --release -p inkcommons-gesture --test forced_alignment -- --ignored --nocapture
cargo run --locked --release -p inkcommons-gesture --features serde --example gesture -- \
  eval/fixtures/connected-ete.inkml connected align "$INKCOMMONS_TRAINED_DIR" été
```
