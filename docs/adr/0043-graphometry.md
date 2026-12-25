# 0043 · Graphometry: measure a handwriting style and regenerate it

- Status: accepted (2026-12-24, maintainer decision). The maintainer
  decided on 2026-12-24: the privacy and data rules of section 6, the use
  of their own ink, the file format of section 3, and the conditions for
  generating in one writer's style (rule 6)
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
| x-height | Median vertical extent of the body letters that end at it (a c e m n o u v w x; all body letters a c e m n o r s u v w x z when a line has none of them: r, s and a cursive z reach past it; definitions version 3) | A | yes (size) |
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

*Format approved by the maintainer on 2026-12-24, including the changes
from the first draft (name, month-only date, estimates, coverage, roles,
minimum counts).*

One JSON object, stored as `PROFILE.json` or `PROFILE.json.gz`, with schema
[`schema/style-profile.v1.json`](../../schema/style-profile.v1.json). The
generator reads the same object it is written as. The format is not called
"writer profile": that name already means the three schooling answers of
ADR 0042, and the two are never mixed.

An individual profile describes one writer in depth and is private
personal data (section 6). A population profile has the same structure,
with an extra between-writer layer.

#### 3.1 Envelope

```json
{
  "format": "inkcommons-style-profile", "version": 1,
  "catalogue": "inkcommons-graphometry-measures/1",
  "created": "2026-12",
  "tool": { "name": "inkcommons-graphometry", "version": "0.2.0", "commit": "0ad0e1f",
            "parameters": { "points_per_stroke": 32, "modes": 4, "min_n_shape": 5, "bootstrap": 500, "seed": 1 } },
  "scope": "individual",
  "input": { "files": 12, "samples": 240, "strokes": 3100, "characters": 4800,
             "text_aligned": true, "alignment": "truth-spans",
             "languages": { "fr": 240 }, "scripts": { "Latn": 240 },
             "roles": { "training": 240 }, "excluded": { "dev": 40, "test": 40 },
             "channels": { "time": true, "pressure": "variable", "tilt": false },
             "input_methods": { "stylus-screen": 240 }, "devices": { "tablet": 240 },
             "rulings": { "seyes": 200, "plain": 40 }, "notice_versions": { "1.1": 240 },
             "length_units": ["x_height"] },
  "frame": { "length": "x_height", "origin": "letter baseline-left", "y": "up", "deslanted": true },
  "measures": { },
  "letters": { }, "marks": { }, "joins": { }, "layout": { },
  "kinematics": { }, "pressure": { }, "tilt": { }, "math": { },
  "privacy": { "classification": "personal", "publishable": false }
}
```

- `input` holds counts only. `roles` counts the samples used, which must
  all be `training`. `excluded` counts what was left out and why.
- `frame`: all geometry is in x-heights. The origin is the letter's left
  baseline point and y points up. Shapes are de-slanted by the writer's
  slant, which is stored once, so a generator re-applies it.

#### 3.2 Shared building blocks

Every element below (a summary, a shape, a join, a mark) carries:

- `n`, the number of observations, and `n_of`, their unit;
- `status`: `ok`, `low_n` (below the element's minimum) or `unavailable`.
  A `reason` is required for the last two, for example
  `no_time_channel`, `no_text_alignment`, `no_pressure`, `too_few`,
  `not_applicable`;
- `fallback`, when the element is not measured well enough: `{ "from":
  "class:round_lowercase" | "allograph:<id>" | "population:<profile id>" |
  "hand:<engine hand>", "reason": "too_few" }`. A generator then uses the
  parent and says so. A fallback is declared in the file, never implied.

**Summary** (`within`, and `between` in population profiles):

| Kind | Content |
| --- | --- |
| continuous or count | `mean`, `sd`, and `q05`, `q25`, `median`, `q75`, `q95` when n ≥ 20 |
| circular | `mean_direction` (degrees), `resultant_length` |
| categorical | `frequencies` |

An `estimate` gives the uncertainty of the writer's own value, for
example `mean_ci95` from a bootstrap over samples.

**Shape model**, one per stroke of a letter form, a mark or a ligature
curve. It is a point distribution model:

```json
{ "points": 32, "parameterisation": "arc_length",
  "mean": [[0.00, 0.02], [0.03, 0.11], "…32 points…"],
  "modes": [ { "variance": 0.0041, "vector": [[0.01, -0.02], "…32 points…"] } ],
  "residual_sd": 0.012, "n": 41, "status": "ok" }
```

- `mean` is the stroke resampled to `points` points, equally spaced along
  its arc length, in the profile frame.
- `modes` are the first principal components of the resampled instances,
  at most `tool.parameters.modes`. Each mode gives its variance and a unit
  vector of the same size as `mean`. A new instance is drawn as
  `mean + Σ zₖ √varianceₖ · vectorₖ`, with standard normal zₖ.
  `residual_sd` covers the rest.
- A shape model needs n ≥ `min_n_shape` (5 by default) instances; its modes
  need n ≥ 10. Below these counts the element has no shape and falls back,
  so that a mean of one or two instances, which would be a copy of real
  ink, is never stored.

#### 3.3 Summary measures (`measures`)

This is the top layer, kept for quick reading and for engine parameters
that are global today. There is one entry per catalogue measure (section
2), keyed `<level>.<name>`, for example `word.slant`, `letter.x_height`,
`letter.ascender_ratio`, `word.gap`, `line.baseline_drift`,
`line.spacing`, `stroke.lifts_per_word`, `stroke.connection_rate`,
`stroke.tremor`,
`kinematics.speed`, `kinematics.word_pause` or `pressure.level`. Each
entry has `level`, `kind`, `unit`, a summary and `coverage`, the share of
samples where the measure could be computed.

#### 3.4 Letters (`letters`)

The key is the character: lowercase and capital letters, digits,
punctuation and maths symbols, each written as its canonical label.

```json
"k": {
  "n": 52, "status": "ok",
  "allographs": {
    "looped": { "frequency": 0.81, "n": 42, "assignment": "catalogue", "…": "…" },
    "plain":  { "frequency": 0.19, "n": 10 }
  }
}
```

Each allograph holds:

- `frequency` and how it was assigned (`assignment`):
  - `catalogue`: a named form of the catalogue, such as looped, plain,
    open, closed, crossed or descending;
  - `cluster`: a k-medoids cluster on the resampled shapes, with
    `cluster_method` recorded. Its id is `c1`, `c2`, and so on.
- `strokes`: the distribution of the number of pen-down strokes. For the
  most frequent stroke structure, each stroke has its shape model, the
  order frequencies, and summaries of its start point, end point and
  initial and final direction.
- `geometry`: summaries of height, width (advance), slant offset from the
  writer's slant, and baseline offset.
- `loops`: per loop of the form, its presence frequency, width and height,
  and closure (the gap at the crossing).
- `timing`: summaries of the duration and of the number of speed peaks.
  When fitted, `sigma_lognormal` gives per primitive `t0`, `mu`, `sigma`,
  `D` and the start and end angles, each as a summary, with the fit
  signal-to-noise ratio.
- `pressure` and `tilt` (when present): the mean curve along the
  normalised arc length (16 points) and its standard deviation.

A character's distribution over allographs is the allograph frequencies.
Letters with few instances fall back to their class (for example
`class:round_lowercase` for o when there are 3 instances), to a population
profile or to the engine hand.

#### 3.5 Marks (`marks`)

The keys are `i_dot`, `j_dot`, `t_bar`, `acute`, `grave`, `circumflex`,
`diaeresis`, `cedilla`, `ring`, `tilde`, and the bars of 4, 5, 7 and f.
Each holds:

- a shape model;
- `position`: offset relative to the letter's body, in x-heights, as
  summaries of dx and dy, plus length and angle;
- `timing`: the frequencies of `letter` (immediate), `lift` (at the next
  break) and `word` (after the word), with the pause before the mark;
- for `t_bar`, the frequencies of its direction.

#### 3.6 Joins (`joins`)

The key is a bigram (`"on"`). When a bigram has few instances, a key for
its exit and entry classes (`"exit:high>entry:arch"`) is used instead, and
the bigram falls back to it. Each join holds:

- `p_connect`: the probability of a connection rather than a lift, with
  its interval;
- summaries of `exit_height` and `entry_height` (x-heights) and of the
  horizontal `gap` when lifted;
- `curve`: a shape model of the ligature between the exit and the entry
  point, for connected instances.

#### 3.7 Layout (`layout`)

- `letter_spacing`, per context class pair (for example
  `round>round`): summaries of the de-slanted gap between letters.
- `word_gap`, as a summary.
- `line`: summaries of line spacing, baseline angle, baseline drift,
  baseline curvature, left margin and its drift down the page, right edge
  use, and alignment (`left` or `ragged` frequencies).
- `line_start`: summaries of the first letter's size and of the indent.
- `size_drift`: the slope of x-height along a line and down a page.

These require line segmentation and several lines, otherwise they are
`unavailable`.

Version 1 measures (amended 2026-12): `word_gap`; `line.spacing` (baseline
to baseline, per pair of lines), `line.left_margin` (from the page's
leftmost start), `line.margin_drift` (per line, per page), `line.length`,
`line.right_edge` (from the page's rightmost end), `line.baseline_bow`
(middle of a parabola through the body-letter bottoms above its chord at
the ends of the ink, positive for an arch) and `line.word_offset_sd` (word
baselines around the fitted baseline); `size_drift.along_line` (x-heights
per x-height of advance) and `size_drift.down_page` (per line). Lengths are
in x-heights, page measures in the page's median x-height. Page measures
come from multi-line aligned samples, aligned line by line, and are
`unavailable` with reason `no_multiline_sample` without one; the line-scale
measures come from every aligned line. Baseline angle and scatter stay in
`measures` (`line.baseline_angle`, `line.baseline_sd`). Letter spacing per
class pair, alignment and `line_start` are not measured yet.

These are measure definitions version 6. A profile records its definitions
version (`tool.parameters.style_definitions`); a profile of another version
is recomputed before it is pooled or compared, and a population never mixes
versions. Version 4 changes stored profiles: multi-line samples were
measured as one line before, and the layout section is new. Version 5
measures word baseline offsets around the bowed baseline (from four body
letters), so that a bow is not counted as word offsets. Version 6 keeps
only prominent tops and bottoms (0.1 x-height on both sides) as landmarks
of the letter shapes' DTW barycentre, so that a writer's tremor or capture
noise no longer comes out as a zigzag mean, and adds `stroke.tremor`: per
stroke at least one x-height long, its length over the length of the same
stroke smoothed with a Gaussian of 0.08 x-height of arc length, minus one,
the median over a line.

#### 3.8 Kinematics (`kinematics`)

- `speed`: summaries of mean pen-down speed, peak-to-mean ratio, the
  speed-curvature exponent, and acceleration and deceleration times.
- `pauses`: summaries within words (lifts), between words, before delayed
  marks, and at line ends.
- `order`: frequencies of writing-order habits: delayed strokes,
  left-to-right versus return order, and in formulas the order of fraction
  parts, exponents and late bars.
- Per-letter durations and Sigma-Lognormal parameters live in `letters`.

#### 3.9 Pressure and tilt (`pressure`, `tilt`)

Present only when the channel varies. Each holds summaries of level and
range, the mean profile along the normalised arc length per stroke class
(first stroke, inner stroke, mark), the rise and fall at stroke ends, and
the relation to stroke direction. With a constant channel (a device
without pressure), the status is `unavailable` with reason
`constant_channel`.

#### 3.10 Maths habits (`math`)

Present only when formula ink exists:

- the forms of digits and operators, in `letters` under their labels;
- `fraction_bar`: overhang beyond the numerator and the denominator, gap,
  and drawing order;
- `scripts`: exponent and index offset and scale relative to the base;
- `relations_spacing`: spacing around relations and operators;
- `delimiters`: height relative to the content.

#### 3.11 Population profiles

`scope: population` requires `population: { "writers": N ≥ 5, "method":
"pooled" }`. Every summary has `within` (the pooled within-writer spread)
and `between` (the distribution of the per-writer values). Every shape
model has a between-writer model of the per-writer means, with its own
`mean` and `modes`, next to the pooled within-writer modes. A generator
draws a writer from `between`, then instances from `within`. No per-writer
value is stored.

#### 3.12 Size and encoding

With 32 points per stroke, 4 modes and 4 decimal places, a full
individual profile is about 0.5–2 MB of JSON and about 150–500 kB
gzipped. Writers may use `PROFILE.json.gz`, and readers accept both.

#### 3.13 Fixed rules

- No ink, no per-sample values, no text, prompts or word lists, no names,
  file paths, e-mail, capture ids or capture dates, and no ADR 0042
  answers. `created` is a month. `tool.parameters` contains no path.
- Quantiles appear only when n ≥ 20. A shape needs n ≥ 5 and its modes
  n ≥ 10. A per-character or per-bigram entry below its minimum carries
  only its status and fallback.
- `publishable` is true only for `scope: population` with N ≥ 5 writers.
  An individual profile is `personal` and not publishable.
- Readers ignore unknown keys inside `measures`, `letters`, `marks`,
  `joins` and `layout`, and refuse an unknown `format` or `version`. The
  catalogue document holds each element's exact computation; changing one
  bumps `catalogue`.
- The measurement report of `crates/graphometry` (`report-v0.x`) stays a
  separate, crate-local, experimental schema. Neither schema is shared
  with `inkcommons-core`, and neither is written into InkML.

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

Needs engine support. Planned as a series of `inkcommons-cursive` pull
requests, one per step, each started only after the format is approved,
each with its own tests and a synthetic round trip:

1. **Global style parameters.** Separate width, height and baseline
   variability instead of one `variation`. A pause factor separate from
   the pen-down speed. Proportions (ascender, descender, t and d) for every
   hand, not only the school hands. Capital height. A per-word connection
   probability inside one call.
2. **Allograph choice per character.** A seeded draw among the engine's
   forms of a character with given probabilities (for example 80 %
   looped l), and digit and operator forms settable in text layout.
3. **Mark placement and timing per mark kind.** Offset, angle, length, and
   a timing distribution (letter, lift, word).
4. **Letter templates.** A `StyleTemplates` input that replaces a
   character's engine path with a shape model drawn from the profile
   (mean plus modes, in x-heights, de-slanted), keeping entry and exit
   anchors so joins still work. Unknown characters keep the engine form.
5. **Join curves per bigram or class.** A ligature drawn from the
   profile's join shape model between the exit and entry anchors,
   connection probability per bigram, exit and entry heights.
6. **Timing from the profile.** Per-letter durations and, once the
   Sigma-Lognormal layout is qualified, primitives drawn from the
   profile's parameters.
7. **Layout.** Letter spacing per context, line spacing, baseline drift
   and curvature, margins and size drift, for multi-line pages (today in
   `crates/synth`). Done in `inkcommons-recognition` without an engine
   change (2026-12): `graphometry::layout` lays engine lines out as a page
   from a profile's `layout` (line spacing and its spread, margin drift
   and spread, size drift down the page, baseline bow, word baseline
   offsets, size change along the line). A page drawn from a population
   takes each value from the between-writer distribution, not the mean
   writer. Values not measured are neutral defaults, named as such.
   Measured line-scale values are applied net of the engine lines' own
   jitter (spreads in quadrature, levels as a difference). The
   inkinbox preview uses it; in `crates/synth` it is opt-in
   (`inksynth images --page-layout POPULATION.json`) until a
   pre-registered M2.x evaluation adopts it. Letter spacing per context and
   wrapping to the writer's line length are not generated yet.

Templates (steps 4 and 5) produce ink close to a writer's own shapes. They
are therefore used only inside the private backend (section 9) for an
individual profile, or with a population profile.

Cannot be reproduced (and should not be attempted from a profile):
signatures, corrections and crossings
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
   refused before measurement. *Decided on 2026-12-24:* generating ink
   in one writer's style (the writer page's test generation, section 9,
   and private training data) is allowed only (a) inside the
   private backend, (b) for the writer's own training-routed captures,
   with a register entry that allows training, (c) as an in-memory
   preview or as private training data, never exported or published, and
   (d) with signatures refused: the text is refused when it matches a
   name, the contributor's credit name or a signature-like line. There is
   no limit on the length of the text. *Amended on 2026-12-24:* the maintainer
   removed the text restriction of (d). The maintainer's own ink and
   writers measured under a notice after 1.2 have none. Captures recorded
   under notice 1.2 keep the promise that notice made ("signatures and
   names are never generated"): for those writers only, explicit
   signature wording and any word of their own names are refused. The
   generic refusal of short capitalised name-like texts is gone.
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
| 2 | After the format is approved: profile command, inkinbox writer page, fidelity check (b) "single writer" | maintainer's training captures, locally (rule 8) |
| 2b | Engine series (section 4): global parameters, then allographs, marks, templates, joins, timing, layout; test generation on the writer page | synthetic tests; maintainer's profile privately |
| 3 | Third-party contributors; first population profile once 5 writers exist | after the notice update (rule 7) |
| 4 | ADR 0041 experiment (c) | as registered |
| Engine | New Cursive parameters (section 4), one pull request each | synthetic |

### 9. Backend only: no graphometry on the public site

- The public site exposes no graphometry: no profile computation, no
  export and no style generation. The graphometry Wasm module and
  TypeScript interface of `crates/graphometry` stay a test of Wasm
  feasibility. They are left out of `scripts/build-wasm.sh` and of every
  site build, and a check fails if a graphometry file appears in the
  packaged Wasm folder.
- The backend is `inkinbox` (`crates/inbox`): the private LAN page that is
  already authenticated (docs/data/ingest.md). It gains a **writer page**
  per contributor key of the consent register; the maintainer is one
  writer.
  - **Profile.** Compute or refresh the profile from this writer's
    training-routed captures only (registry route `train`). Dev, test and
    unrouted samples are never used; the page shows the counts used and
    excluded.
  - **Summary.** Summary charts, a letter-shape gallery (the mean shape and
    ±2 standard deviations along each mode, per allograph), the join table
    and the list of unavailable elements with their reasons.
  - **Download.** The profile file is downloaded from the backend only and
    stored with mode 600 under the private root.
  - **Test generation.** Type a text, choose a seed, generate ink with this
    writer's profile through the engine, and show it as an animated
    preview next to a real sample of the same writer (ink that inkinbox
    already displays). Previews stay in memory or in the private store and
    are never published.
  - The page refuses, with a clear message, any writer whose register entry
    does not allow training, and any writer whose consent is restricted or
    withdrawn.
- A command-line `graphometry profile` writes the same file locally. It
  writes with mode 600, refuses (unless `--force`) to write inside a Git
  working tree, and prints a reminder that the file must not be committed
  or shared.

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
