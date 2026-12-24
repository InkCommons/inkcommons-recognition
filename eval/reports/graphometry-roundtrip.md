# Graphometry: identifiability round trip on synthetic ink

- Date: 2026-12-24
- Task: M5.5, ADR 0043 section 5 (a)
  ([#293](https://github.com/InkCommons/inkcommons-recognition/pull/293), proposed)
- Data: **synthetic only**. The pinned Cursive engine generated every line. No real ink was read.

## Question

Can the first style measurements recover the engine parameters that
produced the ink? If a parameter cannot be recovered from the engine's own
clean ink, it must not enter a style profile as `measured`. This is an
upper bound for real ink: these lines have exact character alignment, no
device noise, a single base hand, and a generator whose rules the
measurements match.

## Method

1. **Writers.** We drew 600 synthetic writers with seed 43. Each writer has
   ten parameters, drawn uniformly over the ranges in the table (engine
   units). `size` scales the coordinates after layout. `lift_rate` is the
   per-line probability of `lift_before_rounds`. `upper_loops` is drawn as
   Bernoulli(0.5). The base hand is the `traditionnelle` school features,
   with proportions, loops and lifts overridden. Pressure is not studied.
2. **Text.** Each writer writes two independent sets (a, b) of 8 lines. A
   line has 5 words drawn from a 163-entry French word list written for this
   study, so every line has a different text.
3. **Measure.** Each line goes through `inkcommons_graphometry::style::measure_line`
   (definitions version 1, ADR 0043 catalogue), using the engine's
   per-point character indices as the alignment. A writer's profile for one
   set is the median over its 8 lines; rates use the mean.
4. **Recover.** We used set a only. Writers were split into 420
   calibration writers and 180 held-out writers (seed 2026). For each
   parameter we fitted ridge regressions on the calibration writers, with
   λ chosen by 5-fold cross-validation:
   - from its designed measurement alone;
   - from all 14 measurements (linear);
   - from all measurements and their second-order terms (quadratic).

   Errors are reported on the held-out writers.
5. **Confounding.** We report two things. First, the correlation of the
   held-out recovery errors between parameters. Second, the standardised
   coefficients obtained when each designed measurement is regressed on
   all ten parameters, which show which parameters move which measurement.
6. **Different text.** Each held-out writer's set a profile is compared
   with its own set b profile and with other writers' set b profiles, in
   standardised measurement space.

Reproduce (about 1 s for generation and 30 s for the analysis, one thread):

```sh
cargo run --release -p inkcommons-graphometry --example roundtrip -- data/generated/graphometry-roundtrip 600 43
julia --startup-file=no ml/scripts/graphometry_roundtrip.jl \
  data/generated/graphometry-roundtrip/lines.tsv data/generated/graphometry-roundtrip/table.md 2026
```

Run details: 9,600 lines and no layout failure. `lines.tsv` SHA-256 starts
with `de4cc4a257218816`. Cursive revision `70245e9b`, Julia 1.13.3. Each
output directory holds a `manifest.json` and a `table.json`.

## Results

| Parameter | Range | Designed measurement | R² designed only | R² linear, all | R² quadratic, all | RMSE | RMSE / range |
| --- | --- | --- | --- | --- | --- | --- | --- |
| slant | −0.10–0.45 | slant | 0.998 | 0.999 | 0.999 | 0.005 | 0.010 |
| width | 0.75–1.34 | letter_width | 0.972 | 0.980 | 0.979 | 0.024 | 0.040 |
| size | 0.60–1.80 | x_height | 0.976 | 0.979 | 0.998 | 0.014 | 0.012 |
| word_spacing | 0.30–1.10 | word_gap | 0.817 | 0.966 | 0.990 | 0.025 | 0.031 |
| speed | 0.60–1.80 | speed | 0.945 | 0.993 | 0.998 | 0.015 | 0.012 |
| variation | 0.00–1.40 | height_cv | 0.932 | 0.978 | 0.976 | 0.063 | 0.045 |
| upper_height | 2.00–3.20 | ascender_ratio | 0.973 | 0.980 | 0.977 | 0.051 | 0.043 |
| lower_depth | 1.01–2.20 | descender_ratio | 0.953 | 0.956 | 0.953 | 0.070 | 0.059 |
| lift_rate | 0.00–1.00 | lift_before_round | 0.781 | 0.782 | 0.772 | 0.140 | 0.140 |
| upper_loops | 0 or 1 | looped_ascenders | 1.000 | 1.000 | 1.000 (accuracy 1.000) | 0.000 | 0.000 |

RMSE and RMSE / range come from the quadratic estimator.

**Confounded pairs** (correlation of recovery errors, |r| ≥ 0.3):

- width × word_spacing: −0.52
- size × speed: −0.51
- word_spacing × speed: 0.41
- width × speed: −0.36
- size × upper_height: −0.32

**Sensitivity**: standardised coefficients with |b| ≥ 0.15. Every designed
measurement responds mainly to its own parameter (b from 0.89 to 1.00). Two
also respond to another parameter:

- `word_gap`: word_spacing 0.91, **width 0.46**;
- `speed` (x-heights per second): speed 0.97, **width 0.17**.

**Same writer, different text** (180 held-out writers): every writer's two
profiles are closer to each other than the median distance between writers.
For 90 % of writers, the nearest set b profile is their own. The median
within-writer distance is 1.13; the median between-writer distance is 5.19.

## Reading

- **Recovered well** (RMSE ≤ 6 % of the range): slant, size, width, word
  spacing, speed, variation, ascender and descender ratios, and looped or
  plain ascenders. On this ink they can enter a profile as `measured`.
- **Word spacing is confounded with width.** The engine multiplies the space
  advance by the horizontal scale, so the gap measured in x-heights grows
  with both. The designed measurement alone explains only 82 % of the
  variance. Knowing the letter width fixes this (R² 0.99 with all
  measurements). A profile must therefore store word spacing together with
  width, or as a ratio to the letter width.
- **Speed is coupled with width and size.** Speed is measured in
  x-heights per second, so it depends on the path length (width) and on the
  x-height estimate (size), hence the correlated errors. Pen-up time
  (`pause_ms`) does not depend on width or size: it depends on the speed
  factor and on the pen travel before scaling, which breaks the tie. In the engine, one factor sets both the writing speed and the pauses
  (ADR 0043, section 4).
- **Variation is one engine knob for several traits.** It jointly scales
  the noise on letter height, width, baseline and lean. It is recovered as a
  scalar (R² 0.98). Real writers vary these traits separately, so the
  engine needs separate parameters (ADR 0043, new parameter 1).
- **The lift rate is limited by sampling, not by measurement.** Per line,
  `lift_before_round` is exact: 0 on every unlifted line, 1 on every lifted
  one. With 8 lines per writer, the binomial error alone is
  sqrt(E[p(1−p)]/8) ≈ 0.144, and the observed RMSE is 0.140. More lines, or
  a per-word lift probability in the engine (new parameter 8), would
  tighten it.
- **Loop detection.** A first test (self-crossing of the letter path)
  failed: lead-ins cross the stem in both forms, giving R² 0 and accuracy
  0.52. The current definition measures the width of the letter above 1.4
  x-heights, which separates loops from retraced stems exactly on this hand.
  It must be checked on other hands and on real loops, which can be narrow.

## Limits

- Exact alignment from the engine. On real ink, the forced alignment of
  `crates/gesture` adds errors that these numbers do not include.
- No device noise, resampling, rotation or jitter. A next run should apply
  the `crates/synth` augmentations before measuring, to see which
  measurements are robust.
- One base hand. Allographs other than upper loops (e, r, s, z forms,
  eyelets, digit forms), mark timing, pressure, baseline drift and the
  speed profile are not in this study.
- The estimator is calibrated on the same engine. It recovers engine
  parameters, not physiological traits. Fidelity on real ink is ADR 0043
  section 5 (b). Usefulness for recognition is decided only by an ADR 0041
  experiment.

## Run 2: capture degradations and several hands (definitions version 2)

Version 2 of the definitions adds `baseline_angle`. Slant and word boxes
are now measured in the frame of the fitted baseline, so a rotated line is
not read as slanted. Same 600 writers, same seeds. Four variants:

- `base`: as above;
- `--capture`: each line is rotated by U(−3°, 3°), resampled at a fixed
  step of U(4, 12) ms, and given Gaussian jitter of up to 0.02 layout units
  (about 4 % of an x-height);
- `--hands`: each writer starts from one of three school hands
  (traditionnelle, école, 2013 model A) before the overrides;
- `both`: capture degradations and several hands together.

R² of the quadratic estimator on the held-out writers, with RMSE / range
in brackets:

| Parameter | base | capture | hands | both |
| --- | --- | --- | --- | --- |
| slant | 0.999 (0.010) | 0.971 (0.048) | 0.999 (0.011) | 0.970 (0.051) |
| width | 0.979 (0.040) | 0.972 (0.047) | 0.939 (0.074) | 0.916 (0.086) |
| size | 0.998 (0.013) | 0.997 (0.015) | 0.998 (0.011) | 0.996 (0.018) |
| word_spacing | 0.990 (0.031) | 0.984 (0.036) | 0.976 (0.043) | 0.972 (0.049) |
| speed | 0.998 (0.012) | 0.993 (0.024) | 0.995 (0.020) | 0.989 (0.032) |
| variation | 0.976 (0.045) | 0.920 (0.081) | 0.969 (0.051) | 0.923 (0.084) |
| upper_height | 0.977 (0.042) | 0.961 (0.054) | 0.976 (0.043) | 0.969 (0.051) |
| lower_depth | 0.951 (0.060) | 0.956 (0.060) | 0.957 (0.061) | 0.961 (0.056) |
| lift_rate | 0.767 (0.142) | 0.814 (0.131) | 0.782 (0.141) | 0.778 (0.136) |
| upper_loops (accuracy) | 1.000 | 0.972 | 1.000 | 0.978 |

On different text, the nearest second profile is the writer's own for 86 %
of writers (base), 77 % (capture), 88 % (hands) and 79 % (both). Every
writer stays closer to their own second profile than the median distance
between writers.

Reading:

- **Rotation and jitter hurt slant and variation the most.** Without the
  baseline frame, slant reached R² 0.963 under capture degradations; with
  it, 0.971. The residual error comes from the per-line baseline estimate,
  which uses about 20 body letters. Height variability absorbs the jitter:
  the noise of the device inflates the measured variability of the writer.
  On real ink, the variability must therefore be corrected for the
  device's noise, or reported per device.
- **The base hand is a nuisance for width.** Letter widths differ between
  hands, so a single width parameter explains less (R² 0.94). The
  confounding of word spacing with width strengthens to −0.70. A profile
  stores widths per character (format section 3.4), which removes this
  nuisance. A single global width cannot.
- **Loops** stay well detected (accuracy ≥ 0.97). The errors come from
  jitter near the 0.15 x-height width threshold.
- Size, speed, ascender and descender ratios are robust to both
  degradations.

Reproduce: add `--capture` and/or `--hands` after the seed in the
`roundtrip` command; the analysis is unchanged. The base writers, texts
and ink are those of run 1. Only the measurements change (version 2), so
the base column differs slightly from the run 1 table.
