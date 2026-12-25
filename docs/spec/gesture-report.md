# Gesture report v5

[ADR 0014](../adr/0014-gesture-comparison.md) proposes this standalone
local comparison for one horizontal line. Keep the report with the input
revision and selected reading. Discard it on edits. It contains the
transcription and links to the ink and can be sensitive.

## Run locally

```sh
cargo run --locked -p inkcommons-gesture --features serde --example gesture -- \
  eval/fixtures/ecole-bonjour.inkml ecole truth
```

Put `--settings '{"writer":{"handedness":"left"}}'` first to compare with
other [settings](#settings-and-legitimate-variants).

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
use inkcommons_gesture::{compare, compare_candidate, compare_text, FrenchHand, Settings};

let hand = FrenchHand::Ecole;
let preset = Settings::default();
let report = compare_candidate(&ink, candidate, hand, 7, &preset)?;
let reference = compare(&ink, text, truth_spans, hand, 7, &preset)?;
let estimated = compare_text(&ink, text, &recognizer, hand, 7, &preset)?;
```

On a page, pass a text line or word group of `page::analyze_page` (M5.2)
with its text to `compare_text_in(&page, &group, text, ..)`. The group is
compared as one line. Source ranges, matches and finding strokes then
refer to page ordinals, ready for highlighting on the page. Word groups
let a host give feedback on a word the learner selected.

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
  "version": 5, "text": "b", "hand": "ecole", "seed": "7",
  "settings": {
    "marks": {"accents": "word", "dots": "word", "tBars": "word"},
    "writer": {"handedness": "right", "position": "below", "crossbar": "auto",
      "paperRotation": 0.0, "penAngle": 0.0}
  },
  "scale": null, "slantDelta": null,
  "characters": [{
    "index": 0, "character": "b", "status": "unaligned",
    "source": [], "model": [{"stroke": 0, "start": 0, "end": 217}],
    "heightRatio": null, "slantDelta": null, "shapeDistance": null,
    "matches": [], "findings": [], "strokeEvidence": []
  }]
}
```

- `version` is integer 5. Version 2 extended the status vocabulary with
  four reasons for abstaining on estimated links. Version 3 adds
  `settings` and accepts a reversed t bar under the automatic crossbar.
  Version 4 adds `rejectedAlignment` for text-only comparison
  ([ADR 0044](../adr/0044-gesture-line-alignment.md)).
  Version 5 adds `structureOnly` and `strokeEvidence` for strokes that
  the forced links alone cannot assign
  ([ADR 0049](../adr/0049-gesture-stroke-evidence.md)).
  The recognition result and InkML profile stay at v1. `text` is
  unchanged. `hand` is the preset name and `seed` is a decimal u64 string.
- `settings` holds the model's writer and mark settings with every field
  resolved, in the same shape as the [school replay](school-replay.md#writer-and-mark-settings).
  Replay the model with
  [Cursive d594bb4](https://github.com/InkCommons/inkcommons-cursive/tree/d594bb49aa94a91e0290432362c2fd064c145ea8),
  `layout_french_with_marks`, the preset pen, the default French style
  and these settings.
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
- `status` is the first applicable row below. Only `compared` and
  `structureOnly` entries can have findings. Their source and model array lengths give the
  observed and expected stroke counts within the letter.
- `heightRatio` is written body height divided by fitted model body
  height. Character `slantDelta` gives the local difference before
  correction. `shapeDistance` is the mean of the matched stroke distances.
- `matches` lists `sourceStroke`, `modelStroke` (original ordinals),
  `reversed` (boolean) and `distance` for each pair in source order.
- Each entry of `findings` has `kind`, `severity` (`minor` or `major`)
  and `stroke` (source ordinal for a reversal, restart or unexpected
  connection, otherwise `null`).
- `strokeEvidence` lists, in text-only comparison, the evidence beyond the
  forced links that gave the letter a stroke or found one missing:
  `earlyMark` (a mark written before the stroke under it was aligned as
  if written after it, step 0) and `lineStrokeCount` (step 2). It is empty
  otherwise, and always with supplied spans.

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
| `structureOnly` | Geometry changes under an alternative split; only stroke count, order and lift findings found under every split are kept |
| `rejectedAlignment` | The alignment of the whole line failed its confidence test; no links are kept |
| `compared` | At least stroke count was compared |

## Text-only comparison

`compare_text` applies [forced alignment](../architecture.md#forced-alignment)
once to a single line and returns an error for an impossible transcript.
The host provides the text. A forced path alone cannot confirm a reading.
The six statuses from `weakEmission` on apply only to this mode.
Withheld rows retain their original links, except under
`rejectedAlignment`, with null measurements, empty matches and no
findings.

0. For a multi-scalar transcript, first align the whole line with the
   shared `text_align::align` of the recogniser crate
   ([ADR 0043](../adr/0043-graphometry.md)). Its default thresholds are a
   mean frame margin of at least −0.15 and at least 0.05 for every
   non-space character. If a low-confidence alignment has no stroke-gap
   replacement, every scalar with model ink gets `rejectedAlignment` and
   the comparison stops. The stroke-gap fallback applies when each
   non-space scalar is one horizontally separate stroke, in writing
   order. Each stroke is then its scalar's source and the comparison runs
   like `compare`, without the steps below. An accepted CTC alignment
   continues with steps 1 to 4, with a join tolerance of two frames in
   step 3 (`CONFIDENT_JOIN_FRAMES`). `compare_text_with(.., None)` skips
   this step and keeps one frame, as in report version 3. It also skips
   the additions of version 5 below.

   Before this step, a mark written before its letter is aligned as if
   written just after the stroke under it (`marks::early_marks`, see
   [delayed marks](delayed-marks.md#marks-written-first)). Steps 0 to 3
   read this order. The comparison and the report keep the original
   capture order, so the letter still shows the order it was written in.
   Letters linked to such a stroke list `earlyMark` in `strokeEvidence`.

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
   After an accepted line alignment, a count difference can be assigned
   to a letter when the line has exactly one non-empty stroke more or
   less than the model and this is the only letter with model ink whose
   stroke count differs. A missing stroke must be one of the letter's
   model marks: page analysis finds one body and one mark fewer than the
   model. An extra stroke must be in the body: the expected marks, and two
   body parts on consecutive strokes, one ending its stroke and the next
   starting the following one. Every linked mark of the line must also be
   horizontally nearest to the body of its own letter, so a mark given to
   a neighbour cannot move the difference. The letter lists
   `lineStrokeCount` in `strokeEvidence` and stays out of line fitting.
3. Check each shared trace against the reference joins for the same
   ordered pairs of scalars. Ignore characters without model ink.
   Project each reference cut to the same fraction of travelled arc
   length in the written stroke, choosing the nearest gap between
   original points. Require adjacent ranges, non-empty sides and a cut
   between the two emission runs, within one resampled frame of the
   estimated cut (two after an accepted line alignment, step 0). Count
   frames strictly before each point offset in the index map. Withhold
   both neighbours on failure. For a letter with an extra lift assigned
   in step 2, measure the fraction along its two strokes together, since
   they stand for one model stroke.
4. Exclude these initial abstentions from line fitting. Compare again
   with all accepted projected cuts, refitting scale and shear. Withhold
   a letter if it loses eligibility or its findings change, including
   severity or stroke. For surviving positive findings, repeat this
   stability check with all movable original cuts one frame earlier,
   then one frame later. Transfer only one frame at a time without
   crossing emissions or emptying a range. After an accepted line
   alignment, a letter whose geometry changes keeps the stroke count,
   order and lift findings found under every split as `structureOnly`,
   with null measurements and empty matches, if there are any. These
   checks can suppress feedback only. The reported links and fit remain
   those of the first assessment.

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
| `strokeDirection` | Reversed match, except a t bar under the automatic crossbar | Always |
| `proportions` | Absolute deviation of height ratio from 1 above 0.20, model body at least half an x-height | Above 0.40 |
| `slant` | Absolute local shear difference above 0.20 | Above 0.40 |
| `shape` | Mean distance above 0.18 | Above 0.35 |

Other triggered findings are minor. These are experimental review cues.
Different school forms, baseline tilt and imperfect alignments can all
affect them. See the [synthetic results](../../eval/reports/m5.3-gesture-loop.md)
before interpreting a report.

## Settings and legitimate variants

[ADR 0030](../adr/0030-gesture-settings.md) adds writer and mark settings.
Pass the same settings as the school replay. Omitted fields take the
preset's defaults, documented with their sources in the
[defaults note](../research/gesture-settings-defaults.md). The model is
generated with the settings, and `settings` records the resolved values.

Some choices are legitimate for every writer, so the report never treats
them as errors:

- **Mark timing.** Each letter is compared on its own, in capture order
  within the letter. A dot, bar or accent written right after its letter,
  at the next lift or after the word gives the same letter strokes and
  no finding, whatever the model's timing. A test covers every hand,
  timing and handedness.
- **t bar direction.** With `crossbar` `auto` or omitted, a reversed
  match on the bar of a lowercase t keeps `reversed: true` in `matches`
  but raises no `strokeDirection` finding. Official guidance gives no
  direction for left-handers, so a left-hander's bar from the right is an
  accepted variant. An explicit `left-to-right` or `right-to-left`
  crossbar flags the other direction.

Position, paper rotation and pen angle change only synthetic pressure,
which plays no role in the comparison. Reversed body strokes, marks
written before their letter's body and missing or extra lifts are still
reported. These are review cues. A teacher decides whether a finding
matters for a child.
