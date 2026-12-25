<!--
SPDX-FileCopyrightText: 2026 InkCommons contributors
SPDX-License-Identifier: MIT
-->

# InkCommons graphometry: first experimental slice

This Rust library measures each explicit input polyline without changing it.
It reports bounding-box width and height, arc length and endpoint straightness
in uncalibrated source coordinates, plus estimated signed and unsigned sums of
turning angles for the unsmoothed polyline. By default, duration and mean velocity are
unavailable because the current Recognition InkML projection does not preserve
all metadata needed to interpret units or clocks. If the caller explicitly
attests that each trace has the stated unit and a consistent clock, duration
and a polyline-based mean speed can be reported; pressure remains unavailable.

```sh
cargo run --offline -p inkcommons-graphometry --example measure -- example.inkml sample-id
# Only after inspecting source metadata and validating time-unit assumptions:
cargo run --offline -p inkcommons-graphometry --example measure -- example.inkml sample-id --assume-ms
```

The example emits one versioned JSON object to stdout; the document ID is
supplied by the caller. It reads the existing Recognition InkML subset; it does
not rewrite InkML. The source XML and its metadata remain authoritative. Do not
interpret source units as physical units. A stroke trace reference is its
original ordinal and, when present, its `xml:id`. This is not a full InkML
validator, a population model, a handwriting quality score, a measurement of
writer identity or evidence of recognition improvement. See
`docs/research/graphometry/` for the audit, scope and protocol.

## Timing interpretation

`--assume-ms` and `--assume-seconds` are caller assertions, not automatic
metadata verification. The existing parser projects T as `f32` and does not
preserve InkML unit, precision or clock semantics. Confirm these externally
before making the assertion. Timestamps must be finite and strictly increasing
within each trace; missing, incomplete, duplicate, decreasing, non-finite or
insufficient samples produce an unavailable result with a reason. Long absolute
clocks may lose resolution in `f32` and appear duplicated. Each trace uses its
own clock; this API cannot estimate pen-up time or inter-trace pauses.

Duration is elapsed sample time expressed in seconds; mean speed is the
observed polyline length divided by duration, marked `estimated` in
`source_unit/s`. It is not instantaneous speed and is not in mm/s without
separately verified coordinate calibration. Neither result distinguishes captured
from synthetic time. No smoothing or uncertainty estimate is applied.

## Local WebAssembly measurement adapter

The optional `graphometry` example builds a standalone Wasm module. Its
JavaScript adapter accepts InkML and a caller-supplied document identifier;
there are no model downloads, network requests or persistent storage in the
adapter. The parser accepts the same limited InkML subset as Recognition and
the adapter limits requests to 4 MiB, 4,096 strokes and 50,000 points. Supplying
`timeUnit: 'milliseconds'` or `'seconds'` is an explicit caller assertion about
the per-trace T channel; the adapter cannot verify units or timestamps against
original device metadata. Pressure remains unavailable.

```sh
cargo build --offline --locked -p inkcommons-wasm --example graphometry --target wasm32-unknown-unknown
cargo build --offline --locked -p inkcommons-graphometry --example measure
node crates/graphometry/js/wasm-parity.mjs \
  target/wasm32-unknown-unknown/debug/examples/graphometry.wasm \
  target/debug/examples/measure
```

A browser host supplies the Wasm bytes to `createGraphometry` from
`js/graphometry.mjs` and calls `measure({ inkml, documentId, timeUnit })`.
The adjacent `js/graphometry.d.mts` provides TypeScript declarations; the
measurement call is synchronous after the asynchronous instantiation. To
check a TypeScript client, run `just graphometry-types` with TypeScript on
your PATH; the type-check fixture is compile-only and must not be executed.
The returned report is separate from the input. The supplied synthetic parity
test has passed in Node; the Chromium smoke test remains unverified because its
first run was stopped by the memory guard. This is a measurement adapter, not
the requested full browser demonstrator or a stable public API.

## Polyline turning angles

For consecutive nonzero segment vectors `u` and `v`, the turn is
`atan2(u.x * v.y - u.y * v.x, u.x * v.x + u.y * v.y)`. The report sums
these angles and their absolute values separately in radians. A source-frame
reflection changes the signed result; because the input coordinate system is
unverified, no clockwise/counterclockwise physical interpretation is asserted.

Zero-length segments are skipped. A stroke with fewer than two nonzero
segments has unavailable turns; an exact 180-degree reversal has an unavailable
signed sum because its direction is ambiguous, while its unsigned contribution
is pi. These are estimates of unsmoothed polyline geometry, sensitive to
sampling density, noise and direction. They are not continuous curvature,
physiological features or a substitute for a validated smoothing protocol.

## Privacy and consent

Handwriting is personal data even without a name, and measurements derived
from it can be too. The design and its data rules are in
[ADR 0043](../../docs/adr/0043-graphometry.md). In short:

- This crate only takes ink in memory and returns numbers. It has no file
  system or network access, writes no InkML and adds no annotation to the
  ink it reads.
- Tests, examples and fixtures use synthetic ink only. Never commit,
  publish or paste a measurement report of a real person's ink.
- Measuring real ink, and any profile built from it, happens only in the
  private store, only for captures whose contributor ticked training, and
  never for writers or captures in dev or test halves.
- Published or shared synthetic ink is generated only from population-level
  profiles (pooled over at least 5 writers) or hand-set ranges, never from
  one writer's measurements, and generated InkML never carries a measured
  value.
- This is not a tool to imitate or identify a person: no signature input,
  no "write like this person" path.
- A report's `document_id` is chosen by the caller: use an opaque
  identifier, never a name, e-mail address or private path.

## Style measurements and the synthetic round trip

`style::measure_line` measures one line whose points carry a character
index: x-height, slant, ascender and descender ratios, letter width, word
gap, height variability, baseline scatter, connection rate, lifts before
round letters, strokes per word, looped ascenders, and, with a time channel,
speed and pauses. These are the version 1 definitions of the ADR 0043
catalogue. Lengths are in x-heights. Synthetic ink provides exact indices;
real ink needs a forced alignment, after ADR 0043 is accepted.

The `roundtrip` example draws synthetic writers, writes them with the
pinned Cursive engine and measures them. `ml/scripts/graphometry_roundtrip.jl`
then checks which engine parameters can be recovered. See
[the report](../../eval/reports/graphometry-roundtrip.md).

The Wasm adapter above is a feasibility test only. Graphometry is backend
only (ADR 0043): the public site computes, exports and generates nothing
with it. `scripts/build-wasm.sh` does not package it, and `check.sh` fails
if a graphometry file appears in the site package.

## Page and line layout

`style::measure_line` also gives the line-scale shape of a line: the bow of
its baseline (a parabola through the body-letter bottoms, as the height of
its middle above its chord at the ends of the ink, positive for an arch),
the spread of word baselines around the fitted baseline, and the slope of
body-letter height along the line, all in x-heights.

`page::split_lines` cuts a multi-line aligned sample at its `\n`
characters, and `page::measure_page` measures the page: line spacing
(baseline to baseline), left margin of each line from the leftmost start and
its drift per line, line length, right edge from the rightmost end, and the
x-height drift per line, in the page's median x-height. Starts and ends are
de-slanted. Synthetic pages with a known layout come back within a tenth of
an x-height (`tests/page.rs`).

`text_align::align` aligns a multi-line text line by line: it segments the
ink into lines, requires as many as there are non-empty text lines, and maps
each line's alignment back into the whole text.

`layout::write_page` does the reverse: engine lines laid out as a page with
a `layout::LayoutStyle`, from a profile (`from_profile`) or drawn per page
from a population (`draw`, from the between-writer distribution). Values
the profile does not measure keep neutral defaults (four x-heights between
flat lines) and are listed in `defaults`. Engine lines carry their own
baseline jitter, so `write_page` applies a measured value net of what the
lines already have (`layout::net_of`): the word baseline spread in
quadrature, the bow and the size change along the line as a difference. A layout written and measured
again comes back within 0.1 x-height for spacing and bow, 0.06 for margin
drift and 0.008 per line for size drift (`tests/layout.rs`).

## Style profiles

`profile::build` turns the samples of one writer into an
`inkcommons-style-profile` v1 object (`schema/style-profile.v1.json`, ADR 0043
section 3): summary measures with quantiles from 20 observations and a
bootstrap interval of the mean, and, when each point carries a character
index, letter shapes per allograph (32 points by arc length, mean and
principal modes, a 2-means split kept only above a silhouette of 0.25),
marks, joins per pair with a class fallback, and pauses. Elements with too
few observations carry their status and fallback only. The profile holds no
ink, no text, no per-sample value and no identifier. `report::render` writes
an offline HTML page (French or English) of the same object.

Letter shapes are robust to the alignment's boundary noise:

- each boundary between two letters of a stroke moves to the join, a tenth
  of an x-height up the exit from the join valley, which is searched between
  the middles of the two aligned runs (not after a high exit: b o v w). A
  join valley lies between 0.3 x-height below the baseline and 0.45 above:
  the bottom of a descender is not a join;
- a letter with an ascender (b d h k l) or a descender (g j p q y) that has
  no point beyond 1.4 x-heights up or 0.5 down takes back the stem or loop
  the alignment gave to a neighbour, in the same stroke up to the next
  join, or as a whole stroke (a d whose stem is a second stroke). Instances
  that still lack it are left out;
- each sample is scaled so that the median top of its body letters (a c e
  m n o u v w x), once cut, is one x-height;
- the instances are warped onto their DTW barycentre (DBA) before the mean
  and the modes, so arches, cusps and turns line up instead of averaging
  out. At the barycentre's tops and bottoms each instance gives its extreme
  matched point, not their mean, so a cusp (the top of an i) keeps its
  height. Only tops and bottoms that stand 0.1 x-height above (below) the
  path on both sides count: at a small wobble of the barycentre, extreme
  points would deepen the wobble at each iteration, and a writer's tremor
  or capture noise would come out as a zigzag mean.

The engine's shape models (`engine::shape_model`) smooth the mean and the
mode vectors (Savitzky-Golay, five points, quadratic, ends kept) and cap
each mode at 0.15 x-height of standard deviation per point
(`engine::MAX_MODE_SD`): a wider mode is mostly alignment noise, and at the
engine's 2.5 sigma clamp it would throw a stroke (an accent, a returned
stem) far from its place.

`stroke.tremor` (`style::tremor`) measures micro-tremor: per stroke at least
one x-height long, its path length over the length of the same path
smoothed with a Gaussian of 0.08 x-height of arc length, minus one, after
resampling every 0.02 x-height; the median over a line's strokes. The
preview shows it for the generated ink against the profile's, with the
generated connection rate against the profile's, overall and for the most
frequent bigrams of the text (`coherence.tremor`, `coherence.connection`).

On synthetic writers (`tests/regenerate.rs`): a hand tremor of 0.04 body
heights adds 2 tops or bottoms over 17 letter means (23 before the
prominence rule); a school writer regenerated from its profile keeps its
tremor (0.0455 against 0.0426); a writer who joins 0.88 of the boundaries,
with a d whose stem is a second stroke, is regenerated at 0.90 and joins
after 0.97 of its d (0.61 and none with the engine before it joined from a
returned stem); accents from 1.8 to 2.5 body heights come back from 1.82
to 2.48, 0.70 long (0.73 written), at their place within 0.03.

On synthetic cursive with boundaries moved by up to 0.9 x-height of arc
length, the mean n, m, u and e stay within 0.035 x-height (DTW) of the clean
mean and keep their 2 (n) or 3 (m) arches at the x-height; i and u peak
within 0.1 of the x-height after any letter; p, g, q and j keep their loop
depth and bowl height; a d stem given to the next letter and an l stem
given to the previous one come back (`tests/letter_shapes.rs`).

The line measures take the x-height from a c e m n o u v w x (all body
letters when a line has none): the points of r and s and the tail of a
cursive z reach past it.

The fit draws the school glyph instead of a template that is within 0.05
x-height (DTW) of the school letter written by the same pen and profiled
the same way (`engine::NEAR_SCHOOL`): when the writer writes the school
letter, the engine's glyph is the cleaner drawing of it.

`coherence::measure` checks a line of ink on its own:

- the overlap of consecutive letters, on a grid of 0.05 x-height (marks and
  the neighbourhood of a join left out);
- the CV of body-letter heights;
- the ascender and descender ratios;
- the arches of every m (3) and n (2).

The sampler in `crates/synth` has its own corpus checks.

The command that reads private captures is in `inkinbox`:

```sh
inkinbox graphometry profile --own --out PROFILE.json --report PROFILE.html --lang fr
```

It reads only samples routed to training (never dev, test or private
evaluation samples, never restricted captures, never held-out prompt
texts), writes mode 600 files, refuses a path inside a Git working tree
without `--force`, and prints counts only.

Filed captures carry their text but no per-character spans. `align::align`
(defined in `inkcommons_recognizer::text_align`, shared with the gesture
comparison, ADR 0044) places the known text on the ink with the CTC line model's forced
alignment (default m2.10-preview, `--model TAG|DIR`). It keeps an alignment
only when the model supports it: a frame margin of at least −0.15 and at
least 0.05 for the weakest character. Otherwise it falls back to one stroke
per character, only when the strokes are horizontally separate, or it
rejects the sample. A rejected sample is never guessed: it counts only for
the measures that need no character. `--no-align` skips the alignment. See
[the alignment report](../../eval/reports/graphometry-alignment.md); the
`align_eval` example reproduces it on synthetic ink.

The inkinbox page **Style profiles** computes, shows and downloads a
writer's profile, and previews a text in that style (in memory only; names and signatures
refused only for writers measured under notice 1.2). `engine::fit` turns a profile into Cursive settings: letter
templates and joins per pair from the profile, and global parameters fitted
to its measures. See `docs/data/ingest.md`.
