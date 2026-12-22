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

## Experimental synthetic cycle

`cargo run --offline -p inkcommons-graphometry --example synthetic_cycle -- 42`
fits a two-point empirical distribution of whole-word aspect ratios from an
existing Cursive synthetic fixture and a stretched synthetic copy. It samples a
ratio deterministically and applies a bounded global horizontal scale to a new
Cursive Ecole-hand layout of the **same text**. The resulting InkML is written
to stdout with explicit synthetic generation, timing and pressure annotations.
It can be passed back to the `measure` example.

This is a deterministic integration control, not a population model or an
assessment of statistical fidelity. It fits no kinematic or pressure model;
the horizontal transformation changes the velocity profile implied by the
synthetic point times and is not physiologically calibrated. Source examples
must have a verified isotropic coordinate frame and caller-confirmed identical
transcription. The fitting API cannot check consent or attest those conditions.
A profile stores exact sample ratios and transcript and may therefore be
sensitive or identifying. Do not publish profiles or generated samples without
reviewing source consent, leakage and rights.

The Cursive dependency is the Recognition workspace's pinned `d594bb49`, which
predates the merged Sigma-Lognormal implementation. This cycle does not use or
fit Sigma-Lognormal. A separately reviewed dependency upgrade and evaluation are
needed before that model can be used here.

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
