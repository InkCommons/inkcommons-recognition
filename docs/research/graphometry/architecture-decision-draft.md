<!--
SPDX-FileCopyrightText: 2026 InkCommons contributors
SPDX-License-Identifier: MIT
-->

# Draft decision: reuse Recognition's ink model for geometry

Status: proposed, not an accepted numbered ADR and not a shared contract change.

## Context

Recognition already owns Rust InkML projection, ink and experimental gesture
comparison. Cursive owns synthesis and its dynamics. Core owns the editor-facing
TypeScript InkML representation. Creating another repository or another InkML
parser at this stage would duplicate these boundaries. The Recognition projection
omits channel metadata needed to interpret units, clocks, tilt and calibration.
Its existing InkML writer also fills absent T/F with zero.

## Proposed decision

Prototype a separate pure-Rust graphometry crate in Recognition. Accept its
existing `Ink` and trace ordinals/ids, preserve the original document outside
the crate, and report only coordinate-derived metrics in explicitly unverified
source units. Leave temporal values unavailable by default; enable per-trace
elapsed time only on explicit caller attestation of clock and unit. Leave
pressure values unavailable. Maintain a distinct,
versioned, experimental measurement schema. The CLI example is native only;
the library itself does not access the filesystem or network.

Before implementing physical kinematics, design a loss-aware InkML metadata
adapter and agree on a shared contract through the normal cross-repository ADR
process. Distinguish shared clocks from per-trace time and declared from
calibrated units. Avoid changing recognition profile v1 in this prototype.
Integrate synthesis through Cursive's public API rather than copying its engine.
A browser adapter and dataset/statistical protocols require separate reviews.

## Alternatives and consequences

- A new standalone repository: clearer eventual release boundary but premature
  ownership and duplicate types today; revisit if multiple independent clients
  and a stable contract justify it.
- Put all measurements into `gesture`: reuses geometry but couples general
  analysis to task-specific alignment and school-hand feedback.
- Infer units from observed values: rejected; can mislabel synthetic or device
  data as physical measurements.
- Rewrite InkML after projection: rejected; unsupported fields and missingness
  can be lost. Keep the original file.

The first report is not a complete provenance implementation or a stable public
standard. Evaluate UCUM, QUDT and W3C PROV before choosing mappings; no such
conformance is claimed for its `source_unit` placeholder.
