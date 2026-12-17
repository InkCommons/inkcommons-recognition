# Gesture report v2

[ADR 0014](../adr/0014-gesture-comparison.md) proposes this standalone
local comparison for one horizontal line. Keep the report with the input
revision and selected reading. Discard it on edits. It contains the
transcription and links to the ink and can be sensitive.

## Run locally

```sh
cargo run --locked -p inkcommons-gesture --features serde --example gesture -- \
  eval/fixtures/ecole-bonjour.inkml ecole truth
```

The example writes one JSON object to stdout. Choose a case-sensitive
Cursive hand name such as `ecole`, `traditionnelle`, `anglaise-1900`,
`eduscol-2013-a` or `eduscol-2013-b`. The last argument selects the input.

- `truth` reads a v1 InkML profile's exact truth and truth spans.
- `best` selects its first final recognition candidate. Both profile modes
  use the stored seed, defaulting to 7.
- `recognize MODEL_DIR` reads plain or annotated InkML as ink, runs the
  local default line recogniser with `model.safetensors` and
  `model.alphabet.txt` from that directory and compares its first
  candidate using seed 7. It ignores stored readings and truth.
- `dense MODEL_DIR` takes the same winner and seed, then runs
  `compare_text` to check the estimated alignment. This example encodes
  the line twice.
- `align MODEL_DIR "Hello world"` aligns the supplied text directly to the
  line with the local model, ignoring stored readings and truth. It uses
  seed 7 for the reference. Pass a single line in capture order.

Rust hosts can call the functions directly. The `serde` feature adds
serialization. The library does no file or network I/O.

```rust
use inkcommons_gesture::{compare, compare_candidate, compare_text, FrenchHand};

let hand = FrenchHand::Ecole;
let report = compare_candidate(&ink, candidate, hand, 7)?;
let reference = compare(&ink, text, truth_spans, hand, 7)?;
let estimated = compare_text(&ink, text, &recognizer, hand, 7)?;
```

Prefer existing truth spans when available. `compare` and
`compare_candidate` trust the supplied alignment after the structural
checks below. A v1 recognition snapshot cannot say how the links were
estimated. For feedback based on an estimated reading, verify the text
and pass it with the original line to `compare_text`. Passing dense CTC
links directly to `compare_candidate` bypasses the uncertainty checks.

Validate the snapshot for the original ink, check the revision and select
the desired reading on the host. A page candidate references the full
page. Only its linked ranges enter the fit. All spans, including words,
must pass [v1 bounds checks](recognition-result.md#spans-and-source-ink).
Reject invalid spans, non-finite linked X/Y, more than one million
character-linked samples counting overlaps, blank lines, unsupported
characters and lines longer than 128 Unicode scalars.

## JSON fields

All keys are present. Reject unknown versions. This illustrative report
shows an unaligned letter, for which an empty findings list says nothing
about the quality of the handwriting.

```json
{
  "version": 2, "text": "b", "hand": "ecole", "seed": "7",
  "scale": null, "slantDelta": null,
  "characters": [{
    "index": 0, "character": "b", "status": "unaligned",
    "source": [], "model": [{"stroke": 0, "start": 0, "end": 217}],
    "heightRatio": null, "slantDelta": null, "shapeDistance": null,
    "matches": [], "findings": []
  }]
}
```

- `version` is integer 2. Version 2 extends the status vocabulary with
  four reasons for abstaining on estimated links. The recognition
  result and InkML profile stay at v1. `text` is unchanged. `hand` is the preset
  name and `seed` is a decimal u64 string. Replay with
  [Cursive 9bc97a1](https://github.com/InkCommons/inkcommons-cursive/tree/9bc97a189994a275aac14e375d14781eeaebfa84),
  `layout_french_hand`, the preset pen and default French style.
- `scale` is source units per model unit. `slantDelta` is additional
  rightward shear relative to the preset, in x units per unit upward.
  Both are line medians. Unavailable measurements are `null`.
- `characters` has one entry per scalar in text order. `index` counts from
  zero and `character` contains that scalar. `source` and `model` use
  zero-based, half-open v1 ink ranges in their respective capture orders.
  Model strokes start at each `pen_down == 0` sample. Group runs by
  `letter`, retaining later marks under the original scalar. Union
  adjacent or overlapping source ranges for the same scalar and stroke.
  Only character spans contribute. A word span cannot fill missing points.
- `status` is the first applicable row below. Only `compared` entries
  can have findings. Their source and model array lengths give the
  observed and expected stroke counts within the letter.
- `heightRatio` is written body height divided by fitted model body
  height. Character `slantDelta` gives the local difference before
  correction. `shapeDistance` is the mean of the matched stroke distances.
- `matches` lists `sourceStroke`, `modelStroke` (original ordinals),
  `reversed` (boolean) and `distance` for each pair in source order.
- Each entry of `findings` has `kind`, `severity` (`minor` or `major`)
  and `stroke` (source ordinal for a reversal, restart or unexpected
  connection, otherwise `null`).

| Status | Meaning |
| --- | --- |
| `noModelInk` | Space or combining mark drawn under its base scalar |
| `unaligned` | No source character ranges |
| `fragmented` | Disjoint ranges for this scalar within one stroke |
| `insufficientInk` | No moving source stroke, or no usable line scale |
| `partialTrace` | Character spans together leave gaps on a referenced trace |
| `weakEmission` | No frame in the forced run gives the scalar a majority of class probability |
| `unconfirmedMark` | Stroke ownership or mark count lacks support from page analysis |
| `uncertainBoundary` | A join is missing, overlaps, crosses an emission or disagrees by more than one frame |
| `boundarySensitive` | The assessment changes under a plausible alternative split |
| `compared` | At least stroke count was compared |

## Text-only comparison

`compare_text` applies [forced alignment](../architecture.md#forced-alignment)
once to a single line and returns an error for an impossible transcript.
The host provides the text. A forced path alone cannot confirm a reading.
The four new statuses apply only to this mode. Withheld rows retain
their original links, with null measurements, empty matches and no findings.

1. For a multi-scalar transcript, require at least one frame in each
   scalar's Viterbi run with encoder probability above 0.5 for that
   scalar. The competition includes blank. This checks local emission
   support. It gives no probability that a join is correct. A single
   supplied scalar owns the entire line regardless of emission timing.
2. Check multi-stroke letters with M5.2 page analysis on the line, with
   ruling off. Require a single body and the expected number of marks.
   Each mark must be unresolved with attachment disabled and assigned
   to the body's word with attachment enabled. Abstain on search
   overflow. Word membership cannot prove which letter owns a mark.
   On a single-scalar line, a single written stroke can still reveal a
   missing dot or lift. Multiple body strokes in one word with no marks
   can reveal an extra lift on a single-stroke reference.
3. Check each shared trace against the reference joins for the same
   ordered pairs of scalars. Ignore characters without model ink.
   Project each reference cut to the same fraction of travelled arc
   length in the written stroke, choosing the nearest gap between
   original points. Require adjacent ranges, non-empty sides and a cut
   between the two emission runs, within one resampled frame of the
   estimated cut. Count frames strictly before each point offset in the
   index map. Withhold both neighbours on failure.
4. Exclude these initial abstentions from line fitting. Compare again
   with all accepted projected cuts, refitting scale and shear. Withhold
   a letter if it loses eligibility or its findings change, including
   severity or stroke. For surviving positive findings, repeat this
   stability check with all movable original cuts one frame earlier,
   then one frame later. Transfer only one frame at a time without
   crossing emissions or emptying a range. These checks can suppress
   feedback only. The reported links and fit remain those of the first
   assessment.

The [fixture study](../../eval/reports/forced-alignment.md) gives
coverage and missed edits. Treat abstention as unavailable evidence.

## Measurements and findings

Use the tallest continuous stroke for body height, breaking ties by
width. Estimate scale from written/model height ratios of equal-count
x-height letters (`aceimnorsuvwxàâäéèêëîïôöùûüæœ`). Fall back to the
median across available characters, using whole-letter heights when
counts differ and width for flat or short marks. A single ascender alone
cannot establish an independent x-height.

For equal counts with model body height at least half the nominal
x-height (0.42 Cursive units per x-height), measure local shear if written
height is positive and width is at most four times height. Regress x
on upward displacement along the body, weighting by absolute vertical
travel. Subtract the model slope. Fit the model using the median difference
or zero if unavailable. With y increasing down, transform model points to
`scale × (x − slantDelta × y, y)`. Centre each side by the letter bounding
box, keeping marks in place relative to the body. Distances below use
fitted x-heights. Time and pressure play no role.

For unequal counts, report `strokeCount` and check for a single split or
merge. In capture order compare two consecutive strokes with the one
continuous stroke at the same position on the other side. Require the
outer endpoints to match and consecutive continuous samples to match
the two sides of the break, each within 0.20. Take the first match.
Leave other metrics null and matches empty when counts differ.

For equal counts up to eight, resample each stroke at 32 equal arc-length
positions including its ends. Repeat stationary points. Dynamic time
warping (DTW) sums Euclidean distances along the cheapest path using
horizontal, vertical and diagonal steps from first to last pair. Divide
by 32. Reverse the model stroke if that improves DTW by more than 0.05
and lowers the summed endpoint distances by more than 0.10. For model
endpoints closer than 0.10, a DTW improvement above 0.15 also suffices.
Find the minimum total distance one-to-one assignment by subset search.
Above eight strokes skip matching. The fixed sample count and assignment
limit bound comparison work independently of device sampling frequency.

| Kind | Trigger | Major when |
| --- | --- | --- |
| `strokeCount` | Different counts | Always |
| `extraLift` | Written pair matches a continuous model stroke | Always |
| `missingLift` | Written stroke matches two model strokes | Always |
| `strokeOrder` | Matched model ordinals out of order | Always |
| `strokeDirection` | Reversed match | Always |
| `proportions` | Absolute deviation of height ratio from 1 above 0.20, model body at least half an x-height | Above 0.40 |
| `slant` | Absolute local shear difference above 0.20 | Above 0.40 |
| `shape` | Mean distance above 0.18 | Above 0.35 |

Other triggered findings are minor. These are experimental review cues.
Different school forms, legitimate handedness choices, baseline tilt and
imperfect alignments can all affect them. See the [synthetic results](../../eval/reports/m5.3-gesture-loop.md)
before interpreting a report.
