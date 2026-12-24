# 0043 · Graphometry: measure a handwriting style and regenerate it

- Status: proposed (the maintainer accepts it). Section 6, the privacy and
  data rules, and the use of the maintainer's own ink were decided by the
  maintainer on 2026-12-24. The file format of section 3 waits for the
  maintainer's approval
- Date: 2026-12-24
- Task: M5.5 graphometry (ROADMAP), first slice in
  [#283](https://github.com/InkCommons/inkcommons-recognition/pull/283)
  and its replacement

## Context

The maintainer's goal: a graphometry module that finely characterises a
writer's handwriting and regenerates texts with the same characteristics,
so that synthetic handwriting can be varied to build a better training
base and better synthetic guards.

Recognition is trained on synthetic ink from the Cursive engine plus a
small share of real ink. The sim-to-real gap is the main weakness
(ADR 0041, G2 and G3). Today `crates/synth` varies a writer with five
uniform draws (slant, size, speed, pressure, jitter of the engine's
`variation`), a few tablet probabilities and post-hoc augmentations. These
ranges were set by hand. Nothing measures what real writers actually do,
so the ranges may miss real styles or waste data on implausible ones.

The engine already exposes many style controls: a pen
(`CursiveOptions`: width, slant, variation, speed, word spacing, pressure
bounds), French styles (`FrenchStyle`: o exit, lift before rounds, mark
timing, ornate capitals), school features (`SchoolFeatures`: loops,
eyelets, forms of e r s z, lead-ins, joins, proportions), writer settings
(`Writer`, ADR 0030: handedness, hand position, crossbar, paper and pen
angles) and, on its `main` branch, an experimental Sigma-Lognormal motion
model (Cursive #45, not in the pinned revision).

The first slice (#283) added a measurement crate for stroke geometry and
per-trace timing with explicit "unavailable" results. Its review asked for
a privacy section, the removal of a real measured value copied into
synthetic InkML, this ADR for annotations and schemas, the Wasm build in
CI, a ROADMAP task and a rebase.

Graphometry is also used to identify people. This project must not build
that: the purpose here is variety of synthetic training ink, never the
imitation of a particular person.

## Decision

### 1. Two layers: measurements and style profiles

1. **Measurements** (`crates/graphometry`): pure Rust, builds for
   WebAssembly, reads ink and never rewrites it. Each measurement has a
   stable identifier, a definition version, a unit, a status (`measured`,
   `estimated`, `unavailable`) and a reason when unavailable. Geometry is
   in source units, then normalised by the measured x-height; time is used
   only when its unit is stated.
2. **Style profiles**: interpretable, versioned summaries of many
   measurements, with uncertainty, from which a generator draws engine
   parameters. A profile is either an **individual profile** (one writer,
   private, section 6) or a **population profile** (pooled, publishable,
   section 6).

A "style profile" is not the ADR 0042 "writer profile" (where and how the
writer learned to write). The two never mix: the ADR 0042 answers are not
measurements, never feed a style profile and stay a stratum only.

### 2. Measurement catalogue

Needs: **A** = text alignment (characters or words mapped to strokes:
truth spans for synthetic ink, forced alignment of `crates/gesture` or
annotations for real ink); **L** = line segmentation; **T** = time channel
with a stated unit; **P** = pressure channel; **S** = several lines or
pages of the same writer. "Engine" says whether the Cursive engine can vary
it today (section 4).

#### Page and line

| Measurement | Definition (v1) | Needs | Engine |
| --- | --- | --- | --- |
| Baseline angle | Slope of a robust line through the lowest points of body letters | A or L | no (synth realism) |
| Baseline drift | Residual of body-letter bottoms around that line, per x-height; also curvature | A | no (synth realism) |
| Line spacing | Distance between successive baselines, per x-height | L, S | no (synth pages) |
| Left margin and its drift | Start of each line relative to the page, and its trend down the page | L, S | no |
| Line length use | Ink width per line against the available width | L, S | no |
| Ruling use | Body height and baseline position against the ruling, when the paper is known | L, manifest | no |

#### Word

| Measurement | Definition (v1) | Needs | Engine |
| --- | --- | --- | --- |
| Word spacing | Gap between de-slanted bounding boxes of consecutive words, per x-height | A | yes |
| Word width | De-slanted ink width per letter, per x-height | A | yes (global width) |
| Slant distribution | Length-weighted distribution of downstroke directions (dx/dy of descending segments within 45° of vertical) | — | yes |
| Slant drift within a word | Trend of slant from the first to the last letter | A | no |
| Strokes per word | Pen-down strokes longer than 0.5 x-height | A | yes (rules) |

#### Letter

| Measurement | Definition (v1) | Needs | Engine |
| --- | --- | --- | --- |
| x-height | Median vertical extent of body letters (a c e i m n o r s u v w x z) | A | yes (size) |
| Ascender ratio | Median extent of b h k l over the x-height | A | yes (school proportions) |
| Descender ratio | (Median extent of g j p q y − x-height) over the x-height | A | yes (school proportions) |
| t and d heights | Extent of t and d over the x-height | A | yes (school proportions) |
| Letter width per letter | De-slanted advance of each letter over the x-height | A | partly (global width, seeded noise) |
| Height variability | Robust coefficient of variation of body-letter heights | A | partly (`variation`) |
| Loop sizes | Area and height of closed loops on b f h k l g j y | A | partly (loops on or off) |
| Allograph choices | Per letter, the share of each form: looped or plain ascenders and descenders, eyelets, e r s z forms, open or closed bowls, capital forms, digit forms (open or closed 4, crossed 7, descending 9, round or crossed x) | A | partly (school features, formula variants) |
| Capital height | Capital extent over the x-height | A | no (fixed per hand) |
| Mark placement | Offset of dots, accents and t bars from their letter | A | no |

#### Stroke

| Measurement | Definition (v1) | Needs | Engine |
| --- | --- | --- | --- |
| Pen lifts per word | Lifts inside words, excluding marks | A | yes (rules) |
| Connection rate | Share of word-internal letter boundaries crossed without a lift | A | yes (lift rules) |
| Lift before round letters | Share of word-internal a c d g o q x that start a stroke | A | yes |
| Mark timing | Share of dots, accents and t bars written at the letter, at the next lift or after the word | A, stroke order | yes (`MarkSchedule`) |
| Crossbar direction | Share of t bars drawn left to right | A | yes (`Writer`) |
| Curvature and turning | Turning angles per arc length; existing slice: polyline turning sums | — | partly (letter paths) |
| Tremor and jitter | Power of the trajectory above a smoothing cutoff, in x-heights | T helps | no (synth `point_jitter` only) |
| Retracing | Share of path drawn twice | — | no |

#### Kinematics

| Measurement | Definition (v1) | Needs | Engine |
| --- | --- | --- | --- |
| Mean pen-down speed | Path length over pen-down time, in x-heights per second | T | yes (speed) |
| Speed profile | Number of speed peaks per letter, peak-to-mean ratio, speed-curvature exponent | T | no (fixed heuristic) |
| Pauses | Pen-up durations within and between words; dwell before marks | T | partly (one formula scaled by speed) |
| Sigma-Lognormal parameters | Per stroke: number of primitives, t0, mu, sigma, D, angles, and fit SNR; only where a fit reaches a stated SNR | T, high sampling rate | no (experimental model, not a default layout) |
| Pressure profile | Pressure distribution per stroke, rise and fall at the ends, relation to direction | P | partly (bounds and contrast only) |

Every measurement of a writer is a distribution over the writer's words or
letters, not a single value. Definitions are versioned; changing one bumps
its version and invalidates profiles built with the old one.

### 3. Style profile file format (`inkcommons-style-profile`, version 1)

The profile is one JSON object. Its schema is
[`schema/style-profile.v1.json`](../../schema/style-profile.v1.json). The
`graphometry profile` command writes it for one writer, and the generator
consumes the same object as a style profile. *The format waits for the
maintainer's approval: neither the schema nor the command is merged before
it.*

The format is not called "writer profile". That name already means the
three schooling answers of ADR 0042 (`docs/data/writer-profile.md`, the
manifest key `writer`), and the two must never be confused or merged.

```json
{
  "format": "inkcommons-style-profile",
  "version": 1,
  "catalogue": "inkcommons-graphometry-measures/1",
  "created": "2026-12",
  "tool": { "name": "inkcommons-graphometry", "version": "0.1.0", "commit": "0ad0e1f",
            "parameters": { "bootstrap": 500, "seed": 1, "min_n": 20 } },
  "scope": "individual",
  "input": {
    "files": 12, "samples": 240, "strokes": 3100, "characters": 4800,
    "text_aligned": true, "languages": { "fr": 240 }, "scripts": { "Latn": 240 },
    "roles": { "training": 240 },
    "channels": { "time": true, "pressure": "variable", "tilt": false },
    "input_methods": { "stylus-screen": 240 }, "devices": { "tablet": 240 },
    "rulings": { "seyes": 200, "plain": 40 }, "notice_versions": { "1.1": 240 },
    "length_units": ["x_height"]
  },
  "measures": {
    "word.slant": {
      "level": "word", "kind": "continuous", "unit": "deg",
      "status": "ok", "n": 1900, "n_of": "words", "coverage": 0.98,
      "within": { "mean": 11.2, "sd": 4.1, "q05": 4.6, "q25": 8.5, "median": 11.0, "q75": 13.9, "q95": 18.0 },
      "estimate": { "mean_ci95": [10.9, 11.5], "method": "bootstrap over samples" }
    },
    "letter.allograph.k": {
      "level": "letter", "kind": "categorical", "unit": "1",
      "status": "low_n", "n": 14, "n_of": "letters", "coverage": 1.0,
      "within": { "frequencies": { "looped": 0.86, "plain": 0.14 } }
    },
    "kinematics.speed": {
      "level": "kinematics", "kind": "continuous", "unit": "x_height/s",
      "status": "unavailable", "reason": "no_time_channel", "n": 0, "n_of": "strokes", "coverage": 0
    }
  },
  "privacy": { "classification": "personal", "publishable": false }
}
```

Fields:

- `scope`: `individual` (one writer, as asserted by the user) or
  `population`. In the second case, `population` is
  `{ "writers": N, "method": "pooled" }` with N ≥ 5, and each measure adds
  `between`, which has the same shape as `within` and describes the
  distribution of per-writer values.
- `input` holds counts only. `roles` counts samples per data role
  (`training`, `dev`, `test`, `unrouted`). A generator refuses a profile
  unless every sample is `training`.
- Each key in `measures` is `<level>.<name>` from the catalogue.
  `level` repeats the prefix.
  - `kind` is `continuous`, `circular`, `categorical` or `count`.
  - `unit` is `x_height`, `mm` (only when the ink declares physical
    units), `deg`, `ms`, `x_height/s`, `mm/s`, `ratio` or `1`.
  - `status` is `ok`, `low_n` (fewer than the catalogue's `min_n`) or
    `unavailable`, with a `reason` such as `no_time_channel`,
    `no_text_alignment`, `no_pressure`, `too_few_lines` or
    `not_applicable`.
  - `n` counts observations of the unit given by `n_of` (letters, words,
    lines, strokes or samples). `coverage` is the share of samples where
    the measure could be computed.
- `within` gives the spread inside the writer:
  - continuous and count: `mean`, `sd`, `q05`, `q25`, `median`, `q75`,
    `q95`;
  - circular: `mean_direction`, `resultant_length`;
  - categorical (allographs): `frequencies`.
- `estimate` gives the uncertainty of the writer's own value, from a
  bootstrap over samples, for example `mean_ci95`. The generator uses it to
  tell a well-measured trait from a guess.
- `by_character` (optional): one entry per character, with the same shape
  plus `n`, for letter measures and allographs.

Fixed rules:

- The file contains no ink, no per-sample values, no text, prompts or
  characters' contexts, no names, file paths, e-mail, capture ids or
  capture dates, and no ADR 0042 answers. `created` is a month, not a day.
  `tool.parameters` holds no path.
- Quantiles are given only when `n ≥ 20`; below that, only `mean` and
  `sd`. A `by_character` entry is omitted when its `n < 5`. Histograms
  appear only as these summaries.
- `publishable` is true only for `scope: population` with N ≥ 5 writers.
  `classification` is then `aggregate`.
- Readers ignore unknown measures and refuse an unknown `format` or
  `version`. The catalogue document holds each measure's exact
  computation; changing a computation changes the catalogue version.
- The generator draws from `within` for an individual profile. For a
  population profile, it draws a writer from `between`, then samples from
  `within`. The mapping from measures to engine parameters (section 4) is
  separate and versioned.
- The measurement report of `crates/graphometry` (`report-v0.x`) stays a
  separate, crate-local experimental schema. Neither schema is shared with
  `inkcommons-core`, and neither is written into InkML.

### 4. Mapping to the Cursive engine

| Profile parameter | Engine control today | Status |
| --- | --- | --- |
| Slant | `CursiveOptions.slant` (shear, −0.5 to 0.5) | controllable |
| Letter width | `CursiveOptions.width` (global, 0.5 to 2) | controllable, global only |
| Size, x-height | Scale after layout (as `crates/synth` does) | controllable |
| Word spacing | `CursiveOptions.word_spacing` | controllable |
| Mean speed, pause scale | `CursiveOptions.speed` (one factor for both) | controllable, coupled |
| Height and width variability, baseline wobble | `CursiveOptions.variation` (one factor for all) | controllable, coupled |
| Ascender, descender, t and d ratios | `SchoolProportions` | controllable for school hands |
| Looped or plain ascenders and descenders, eyelets, e r s z forms, lead-ins | `SchoolFeatures` | controllable per call, not per letter |
| Lift before round letters, connection rate | `FrenchStyle.lift_before_rounds`, `SchoolFeatures.no_join_after` | controllable per call |
| Mark timing, crossbar direction, handedness | `MarkSchedule`, `Writer` (ADR 0030) | controllable |
| Pressure range and contrast | `pressure_min`, `pressure_max`, `PressureContrast` | controllable, synthetic law |
| Digit and symbol forms | `Ductus::Seeded` variants in formulas | seeded, not settable per form |
| Baseline angle and drift, line spacing, margins | `crates/synth` realism and page layout | recognition side |
| Tremor, jitter | `crates/synth` augmentation `point_jitter` | recognition side, not physiological |

Needs new engine parameters (Cursive pull requests, later, one per item):

1. Separate width, height and pause variability instead of one
   `variation`; a separate pause factor from the pen-down speed.
2. Per-letter allograph choice with probabilities (for example 80 %
   looped l), instead of one choice per call; digit forms settable in
   text layout.
3. Per-letter width and proportion offsets (narrow m, wide o).
4. Loop size control (area of upper and lower loops).
5. Capital height and mark offset.
6. Proportions for the non-school hands.
7. A speed profile model (Sigma-Lognormal in the default layout, after the
   qualification its documentation asks for), with settable sigma and mu
   distributions.
8. A per-word connection probability inside one call.

Cannot be reproduced (and should not be attempted from a profile): the
exact shape of a person's letters, signatures, corrections and crossings
out, hesitations tied to spelling, real pressure physiology, fatigue
within a page, and the device's own sampling artefacts (these belong to
augmentation, not to style).

### 5. Validation

**(a) Identifiability round trip, synthetic only.** Sample engine
parameters p from wide ranges → generate lines with the engine on random
text → measure → recover p̂ with an estimator calibrated on separate
synthetic writers → report, per parameter, the error (RMSE, RMSE over the
range, R²), and the pairs of parameters whose errors are correlated or
whose measurements move together (confounded). A parameter that this
round trip cannot recover is not put in a profile as `measured`. The first
study is in
[eval/reports/graphometry-roundtrip.md](../../eval/reports/graphometry-roundtrip.md)
(#295). On clean engine ink it recovers nine of ten parameters within 6 %
of their range. Word spacing is confounded with width, so a profile stores
it next to the letter width. Speed in x-heights per second is coupled with
size and width, and the pen-up time separates them. The lift rate is
limited by the number of lines, not by the measurement.

**(b) Fidelity, real ink, after acceptance.** For each consenting
training writer: measure their profile on one set of lines, generate ink
from it on different text, measure the generated ink, and compare the
distance between the two profiles with the distances between different
real writers. The profile is faithful for a parameter when the
writer-to-own-synthetic distance is below the median between-writer
distance. With only the maintainer's ink this step is labelled "single
writer" (ADR 0041, section 2.1) and gives no between-writer reference.

**(c) Usefulness, decided only by ADR 0041.** Style-varied synthetic data
counts as an improvement only through a registered ADR 0041 experiment
(G3, then R1 or R2): a control arm with today's hand-set ranges and an arm
drawing from a population profile, same budget, at least three seeds,
read on the real dev set. Fidelity (b) is a guard, not a decision.

### 6. Privacy and data rules

*Decided by the maintainer on 2026-12-24.*

1. **A writer's profile is personal data derived from handwriting.**
2. Per-writer profiles stay in private storage, are never published and
   are never sent off the machines allowed for private data.
3. Profiles are only built from captures whose contributor ticked
   training.
4. **Profiles of writers or captures in dev or test halves are never used
   to generate training data** (style leakage into test). The writer group
   (ADR 0041, section 2.2) is checked before a profile is built, and the
   profile records the half it comes from.
5. Synthetic data that is published or shared is generated only from
   **population-level** profiles: distributions pooled over at least
   5 writers, or hand-set ranges; never from one real writer's profile.
   A population profile stores only fitted distribution parameters, never
   the per-writer values it was fitted from.
6. The tool must not be presented or usable as a way to imitate a
   specific person's handwriting: there is no "clone a signature" path,
   and inputs that look like signatures (a capture labelled as a
   signature, a single isolated name, ink without a matching prompt) are
   refused before measurement.
7. The participant notice needs a new purpose sentence before third-party
   contributors' profiles are used. The current notice (version 1.1) says
   trained models "produce no ink"; a style profile is used to produce
   ink. The records of processing are updated with it. Until then, third-party
   contributors' ink stays excluded from graphometry.
8. The maintainer agreed (2026-12-24) that their own ink is used. For the
   next phase, real-ink measurement uses only the maintainer's own
   captures routed to training. They are read locally from the private
   store on the workstation that holds it, and never copied to another
   machine. Reports and commits carry aggregates only. Dev and test
   captures are never used. No profile, and no ink generated from one, is
   published.

Consequences for the code: the measurement crate takes ink and returns
numbers, without file system or network access; profile building runs
only in the private store, with the consent register and the writer group
as inputs; nothing that leaves the private store carries per-writer
values. The synthetic InkML of a generated sample records no measured
value (the #283 review), only the generator, its seed and the kind and
version of the profile it drew from, in the corpus manifest, as
`crates/synth` already does for its writer parameters.

### 7. Test sets

Style-varied synthetic ink is for **training** and for **synthetic
guards** only. It never replaces real held-out writers in a test set: a
test set measures how the recogniser reads real people, and ink generated
from measured styles is still the engine's ink. The "test base" of the
goal means synthetic guard sets that cover more styles, reported apart
from the real test sets.

### 8. Roll-out

| Phase | Content | Data |
| --- | --- | --- |
| 0–1 (this ADR, now) | Catalogue, measurement subset the engine can vary, synthetic round trip | synthetic only |
| 2 | Maintainer's own ink: profile file, fidelity check (b) "single writer" | maintainer's training captures, locally (rule 8) |
| 3 | Third-party contributors; first population profile once 5 writers exist | after the notice update (rule 7) |
| 4 | ADR 0041 experiment (c) | as registered |
| Engine | New Cursive parameters (section 4), one pull request each | synthetic |

## Consequences

- Hand-set `crates/synth` ranges can be replaced, parameter by parameter,
  by ranges measured on real writers, with their uncertainty, and only
  for parameters the round trip shows to be recoverable.
- Measurements that need alignment depend on `crates/gesture` forced
  alignment for real ink; its errors become measurement noise and are
  reported as such.
- A new kind of personal data (individual style profiles) to keep, to give back on
  access requests and to erase on withdrawal, like the captures.
- The engine gains a list of parameters to add; each is useful only once a
  round trip shows it can be measured.
- No InkML or result contract changes.

## Alternatives considered

- **Learned style embeddings** (a neural style encoder and a conditional
  generator): more expressive, but opaque, hard to bound for privacy,
  data-hungry and, in published systems, often trained on
  non-commercial data. Rejected for now; interpretable parameters can be
  checked one by one.
- **Copying real strokes** (exemplar synthesis from a writer's own
  letters): closest to a writer's look, but it is imitation of a person
  and moves real ink into training data. Rejected (rule 6).
- **Single values per writer**: simpler, but loses within-writer
  variation, which is itself a style trait, and hides uncertainty.
  Rejected.
