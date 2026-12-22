<!--
SPDX-FileCopyrightText: 2026 InkCommons contributors
SPDX-License-Identifier: MIT
-->

# Reproducible validation protocol (draft)

1. Record approved dataset, rights, contributor consent, acquisition and
   available channel metadata. Reject unauthorized or ambiguous use.
2. Freeze writer-disjoint train/development/test partitions where identities
   are authorized and sufficient; otherwise explicitly report the limitation.
   Inspect exact and near-duplicate leakage, including shared sources.
3. Fit preprocessing and the model on training writers only. Fix prompt sets,
   seeds, training sizes, compute budget, preprocessing and software versions.
4. Compare real-only, existing synthetic, graphometry-informed synthetic,
   real plus existing and real plus graphometry-informed using independent
   real test writers. No real data are required for initial unit tests.
5. Report CER/WER and math expression/structure accuracy as applicable,
   stratified by acquisition and writing characteristics; report uncertainty
   with a writer-level bootstrap. Record costs and missing strata.
6. Compare univariate distributions and joint dependencies with suitable
   distances, coverage and duplicate/memorization checks. Report calibration
   sensitivity, preprocessing and failure rates; do not equate visual quality
   with statistical fidelity.
7. Pre-register geometry/topology/kinematics/pressure ablations and exclusions.
   Treat an inconclusive or negative result as a valid result. The first slice
   does not run this experiment and provides no claim of benefit.

## Synthetic integration control

The `synthetic_cycle` example is a software integration check: it fits two
related, explicitly synthetic `bonjour` examples, generates with a fixed seed,
exports synthetic InkML and can remeasure it. The two examples are neither
independent writers nor real handwriting. The test says nothing about
population fidelity, generalization, calibration or HTR performance.
