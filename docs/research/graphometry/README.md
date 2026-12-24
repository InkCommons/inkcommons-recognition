<!--
SPDX-FileCopyrightText: 2026 InkCommons contributors
SPDX-License-Identifier: MIT
-->

# Graphometry research: discovery and first slice

Status: preliminary research, not a validation of a synthetic population model.
Inspected on 2026-12-22. No human ink, new dataset, or model weights were used.
All repositories below were already cloned; no new repository is proposed.

## Inventory and gap analysis

| Repository and inspected revision | Reusable | Gaps and cautions |
| --- | --- | --- |
| Cursive local checkout `a3950e0`; remote `main` `9fd5830` ([#45](https://github.com/InkCommons/inkcommons-cursive/pull/45)) | Seeded text layout, `src/handwriting.rs::dynamics`, and the merged experimental `sigma_lognormal` forward sampler and text adapter. | `dynamics` uses hand-tuned curvature, taper and nib-direction heuristics. The merged Sigma-Lognormal adapter approximates synthetic chords; both produce **synthetic** timing/pressure. Neither fits human trajectories. The graphometry review branch pins the older Cursive `70245e9b`, so using the merged API requires a separately reviewed dependency update. |
| Recognition `826c3ff` | `crates/inkml` parses an explicit subset, retains `xml:id`, and projects X/Y/T/F; `crates/gesture` aligns annotated characters with seeded Cursive, resamples paths and applies DTW; `crates/recognizer/src/preprocess.rs` normalizes/resamples and derives recognition features; `crates/synth` and `fixtures` generate test data. `crates/math` handles label graphs. | Gesture comparisons are task-specific and depend on aligned text; do not treat their scores as general writer traits. The InkML projection discards units and other channels; its writer emits zero for missing T/F. Do not infer units or preserve missingness by an InkML rewrite through that writer. |
| Recognition, M7.6b `crates/trace` | Skeleton-based image-to-ink hypothesis and explicit XY-only InkML export. | Experimental path order inferred from pixels; time, pressure and true order cannot be recovered uniquely. Never relabel this hypothesis as recorded ink. |
| Core `937159a` | TypeScript InkML parsing/writing for drawings, pressure, time, tilt and brushes. | Its editor-oriented data model is not a Rust/Wasm scientific measurement API; compare supported InkML profiles rather than assuming identical parsing. |
| Generators `349ec8c` | Seeded prompt/reference generation, coverage strategies, SymLG export, Rust CLI and Wasm; can annotate an existing InkML reference. | Produces prompts and intended structure rather than a calibrated population of pen trajectories; retain prompt provenance when connecting Cursive. |
| Inputs `cc9ae83` | Interactive local capture, selection, editing and InkML export in native and web clients. | UI and sampled inputs are not a corpus governance layer; supplied user handwriting must not become a fixture. The existing checkout had uncommitted changes and was not modified. |
| Website `e57ed7f` | Existing browser recognition and evaluation integration. | A graphometry demonstrator and reproducible static asset contract remain to be designed and tested. |

## Immediate conclusions

A small crate in the existing Recognition workspace can reuse its Ink and InkML
adapters without creating a repository. The first slice measures geometry in *source coordinate units* ; an
earlier same-text aspect-ratio control was removed (ADR 0043, section 6). It does not claim that projected time
is milliseconds, pressure is calibrated, or samples are human. Original XML
remains the source of truth. Include trace identifiers and explicit unknown
status; never invoke the current zero-filling InkML writer as a lossless export.
The new experimental Rust `read_with_source` and `measure_inkml` entry points
retain the original XML and byte ranges of its elements and attributes alongside
the existing projection. They enable callers to inspect the exact metadata but
do not resolve channel contexts, transformations, units or clocks; the JSON and
JavaScript report interfaces do not expose this index. The existing projection
also stores timestamps as `f32`, which may lose precision. A validated metadata
interpreter and adequate timestamp precision remain prerequisites for physical
kinematics.

The `data/datasets.toml` registry is authoritative: IAM-OnDB, BRUSH, DeepWriting
and UNIPEN are under review; MathWriting and CROHME are rejected for the stated
project scope. Do not download or use them unless the maintainer approves the
specific use and terms. Writer and derivative restrictions need separate review.
No claim about natural handwriting fidelity or HTR improvement follows from
synthetic-only tests.

The measurement catalogue, style profiles, engine mapping, validation and
privacy rules are in ADR 0043 (proposed, [#293](https://github.com/InkCommons/inkcommons-recognition/pull/293)),
which replaces the draft catalogue, specification, protocol and decision of
the first slice. See also the [methods](methods.md) and
[interoperability notes](interoperability.md). This is an initial,
incomplete review; software licenses, numerical comparisons and external
reproductions remain open.
