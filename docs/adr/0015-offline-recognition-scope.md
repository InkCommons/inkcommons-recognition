# 0015 · Offline recognition as a separate, later track

- Status: accepted (2026-12-24, maintainer decision)
- Date: 2026-12-17

## Context

ADR 0002 made online recognition (pen trajectories) the core path. Users also have handwriting only as images: photos of notebooks, scans and PDFs. Offline recognition reads those images. It needs a different model, page and line segmentation on images, image training data, and a way to link characters to image regions instead of strokes.

## Decision

1. Offline recognition is a separate milestone, **M7**, started after the online pipeline has been validated on real handwriting (M2.4 with an approved real corpus).
2. The same principles apply: Rust inference that builds for `wasm32-unknown-unknown`, Julia training, safetensors weights, no Python, licences before data, local by default.
3. Reuse rather than duplicate: CTC decoding, lexicon and character language model (M2.3, M2.4), evaluation (M0.6), the dataset register and the WebAssembly packaging.
4. Results on images need a **result contract v2** that can link characters to image regions (for example polygons or boxes in image coordinates) as well as to strokes. v1 stays valid for ink.
5. Training data starts with **images rendered from synthetic ink** produced by the InkCommons Cursive engine (pen width, paper ruling such as Seyès, noise, blur, perspective), then approved real corpora.
6. Recovering pen trajectories from images ("image to gesture") is studied separately (M7.6) because it would let offline input reuse the online and gesture pipelines, but it is a research problem and not on the critical path.

## Consequences

- No offline code before the M7.1 survey and this ADR are reviewed.
- Model size and latency budgets for images will be larger than for ink and must be measured against the M3.3 budget.
- The ink-first principle is unchanged: when ink exists, it remains the source of truth.
