# Roadmap

InkCommons Recognition turns handwriting captured as digital ink into text. It is designed for French and English first, with other languages and scripts to follow. The ink stays the source of truth. Recognised text is an annotation that can be corrected, recomputed with a better model, or discarded.

This roadmap is the shared plan for people and agents. Each task has an ID. Use it in branch names, commits, issues and pull requests. The coordinator updates task status here. Contributors report progress in issues and pull requests. See [AGENTS.md](AGENTS.md) for the working rules.

## Principles

1. **Ink first.** Never modify or drop the original InkML. Recognition writes annotations that reference strokes.
2. **Online recognition.** Use the pen trajectory: points, order, timing and pressure. Image-based (offline) recognition is a separate, later track for photos and scans: see M7 and [ADR 0015](docs/adr/0015-offline-recognition-scope.md).
3. **Rust engine, compiled to WebAssembly.** Preprocessing, inference and decoding are written in Rust and build for `wasm32-unknown-unknown` from the first commit, so the same engine runs natively and in a browser. CI checks the WebAssembly build. Training and experiments use Julia; there is no Python in this repository. See [ADR 0002](docs/adr/0002-online-recognition-rust-wasm.md).
4. **Local by default.** The default recogniser runs on the user's device. Cloud or proprietary engines are optional backends that the user enables explicitly.
5. **Open and reproducible.** Code is MIT licensed. Every model lists its training data, licences and metrics in a model card. Training and evaluation are scripted and seeded.
6. **Licences before data.** No dataset is downloaded, used or redistributed until its licence has been reviewed and recorded in [data/datasets.toml](data/datasets.toml).
7. **Synthetic data is our advantage.** The [InkCommons Cursive](https://github.com/InkCommons/inkcommons-cursive) engine produces labelled ink in many hands and scripts. We measure how far it carries a model and how much real data is still needed.

## Repositories

| Repository | Role in this project |
| --- | --- |
| `inkcommons-recognition` (this one) | Research, datasets, training, evaluation, model export and the Rust inference crate |
| `inkcommons-cursive` | Synthetic labelled ink from the handwriting engine |
| `inkcommons-core` | InkML reading and writing, recognition annotations and the recogniser interface used by editors |
| `inkcommons-plugin`, `inkcommons-obsidian` | User interface: show, correct and search recognised text |
| `inkcommons.github.io` | Public demo |

Dependencies point one way: this repository depends on `inkcommons-cursive` for data. The engine never depends on a model.

## Milestones

Status: `todo`, `in progress`, `review` (merged, waiting for a maintainer decision such as accepting an ADR or approving datasets), `done`, `blocked`.

### M0 · Foundations

Make the project workable for several contributors.

| ID | Task | Where | Depends on | Status |
| --- | --- | --- | --- | --- |
| M0.1 | Repository harness: roadmap, agent guide, CI, skeleton crates, Julia package, templates | here | | done |
| M0.2 | Literature and tools survey: online HWR architectures, open and commercial engines, browser APIs, with sources and dates | here `docs/research/` | | done |
| M0.3 | Dataset licence audit: fill every entry of `data/datasets.toml` with verified licence, access, size, languages and allowed uses | here `data/` | | review |
| M0.4 | Recognition result contract v1: JSON schema, Rust types, Julia types, examples | here `docs/spec/`, `schema/` | | review |
| M0.5 | InkML annotation profile v1: how results, candidates and character-to-stroke spans are stored in InkML | here `docs/spec/` | M0.4 | review |
| M0.6 | Evaluation protocol: metrics, text normalisation for French and English, splits, report format | here `docs/evaluation.md` | | review |
| M0.7 | Inference runtime survey: pure Rust options that build for WebAssembly (tract, candle, burn, hand-written), with size and speed measurements on a toy CTC model | here `docs/research/` | | review |

**Exit criteria:** the surveys and licence audit are reviewed, contracts v1 are accepted in an ADR, a pure Rust runtime is chosen, and evaluation can score a hypothesis file against references.

### M1 · Data

| ID | Task | Where | Depends on | Status |
| --- | --- | --- | --- | --- |
| M1.1 | Export labelled synthetic ink as InkML: text, per-character stroke spans, hand, seed, writer settings | `inkcommons-cursive` | M0.5 | done |
| M1.2 | Synthetic corpus generator: text sources with licences, hand and parameter sampling, augmentation, sharding. Rust, reusing the engine directly | here `crates/` | M1.1 | done |
| M1.3 | Loaders for approved real corpora into one internal format, with deterministic splits. Rust, through `crates/inkml` | here `crates/` | M0.3 | done |
| M1.4 | Dataset cards and publication of approved synthetic sets on the Hugging Face Hub | here `docs/`, Hub | M1.2 | todo |
| M1.5 | Contribution protocol for volunteer handwriting: consent, anonymisation, licence, withdrawal | here `docs/` | M0.3 | review |

**Exit criteria:** reproducible synthetic and real training sets with cards, and a fixed test set per language that is never used for training.

### M2 · Baseline model

| ID | Task | Where | Depends on | Status |
| --- | --- | --- | --- | --- |
| M2.1 | Preprocessing in Rust: resampling, normalisation of size, slant and baseline, features. Julia training calls the same code through a C interface (`ccall`), so training and inference cannot drift | here `crates/`, `ml/` | M0.4 | done |
| M2.2 | Baseline online recogniser: recurrent or transformer encoder with CTC, character vocabulary for French and English, trained in Julia (Lux.jl or Flux.jl) | here `ml/` | M1.2, M2.1 | done |
| M2.3 | Decoding in Rust: greedy and beam search, lexicon, small n-gram language model, confidence scores | here `crates/` | M2.2 | review |
| M2.4 | Experiments on synthetic-only, real-only and mixed training. Report CER and WER per corpus | here `eval/` | M1.3, M2.2 | in progress |
| M2.5 | Model card and first released checkpoint | here `docs/models/` | M2.4 | todo |

**Exit criteria:** a documented baseline with known error rates on the fixed test sets and a clear answer to RQ1 for this baseline.

### M3 · On-device inference

| ID | Task | Where | Depends on | Status |
| --- | --- | --- | --- | --- |
| M3.1 | Weight export from Julia as safetensors, loaded by Rust, with numerical parity tests against the Julia model | here `ml/`, `crates/` | M2.2 | done |
| M3.2 | Pure Rust runtime implementing the `Recognizer` trait. Compare tract, candle and burn, or a hand-written network for small models. No C or C++ runtime | here `crates/` | M3.1 | review |
| M3.3 | WebAssembly build, size and latency budget for a line of text on a mid-range laptop and phone | here `crates/` | M3.2 | review |
| M3.4 | Incremental recognition while the user writes | here `crates/` | M3.2 | review |

**Exit criteria:** the released model runs in a browser with results equal to the Julia reference within tolerance and within the latency budget.

### M4 · Integration

| ID | Task | Where | Depends on | Status |
| --- | --- | --- | --- | --- |
| M4.1 | Read and write the annotation profile, recogniser interface and pluggable backends | `inkcommons-core` | M0.5 | done |
| M4.2 | Show, correct and search recognised text | `inkcommons-plugin`, `inkcommons-obsidian` | M4.1, M3.3 | todo |
| M4.3 | Optional external backends with explicit consent: platform APIs, commercial SDKs, vision-language models | `inkcommons-core` | M4.1 | todo |
| M4.4 | Public demo page | `inkcommons.github.io` | M3.3 | todo |

### M5 · Quality

| ID | Task | Where | Depends on | Status |
| --- | --- | --- | --- | --- |
| M5.1 | Writer adaptation from user corrections, on device | here | M4.2 | todo |
| M5.2 | Page analysis: separate text, drawings and mathematics; segment lines and words | here | M2.4 | in progress |
| M5.3 | Recognition and synthesis loop: rewrite recognised text in the user's style and compare | here, `inkcommons-cursive` | M2.4 | in progress |
| M5.4 | Children's handwriting on school ruling, with an academic partner | here | M1.5 | todo |

### M6 · More languages and scripts

| ID | Task | Where | Depends on | Status |
| --- | --- | --- | --- | --- |
| M6.1 | Other Latin-script languages: vocabulary, lexicons, test sets | here | M2.5 | todo |
| M6.2 | Arabic, right to left, using synthetic data from the engine | here | M2.5 | todo |
| M6.3 | Devanagari and other Brahmic scripts | here | M2.5 | todo |
| M6.4 | Japanese kana and vertical writing | here | M2.5 | todo |

### M7 · Offline recognition (images)

Recognise handwriting that exists only as images: photos, scans, PDFs. See [ADR 0015](docs/adr/0015-offline-recognition-scope.md). Starts after the online pipeline is validated on real handwriting.

| ID | Task | Where | Depends on | Status |
| --- | --- | --- | --- | --- |
| M7.1 | Survey of offline handwriting recognition: line and page models, segmentation, datasets and licences, Rust and WebAssembly feasibility | here `docs/research/` | | in progress |
| M7.2 | Result contract v2: link characters to image regions as well as strokes | here `docs/spec/`, `schema/` | M7.1 | todo |
| M7.3 | Synthetic line and page images rendered from engine ink: pen width, ruling, noise, blur, perspective | here `crates/` | M7.1 | todo |
| M7.4 | Baseline offline line recogniser (convolutional encoder with CTC), trained in Julia, Rust runtime, shared decoder | here `ml/`, `crates/` | M7.2, M7.3 | todo |
| M7.5 | Page to line segmentation for images | here `crates/` | M7.4 | todo |
| M7.6 | Feasibility study: recover pen trajectories from images to reuse the online and gesture pipelines | here `docs/research/` | M7.1 | todo |

## Research questions

| ID | Question |
| --- | --- |
| RQ1 | How much real handwriting does a model pre-trained on InkCommons synthetic ink need to reach the error rate of a model trained on real data only? |
| RQ2 | Which synthetic variations matter most: hands, pen parameters, slant, speed, noise or text sources? |
| RQ3 | How quickly does on-device adaptation from a user's corrections reduce errors, and how is overfitting avoided? |
| RQ4 | Can recognition and synthesis reinforce each other, for example to explain errors or to beautify notes? |
| RQ5 | What helps recognise children's handwriting taught with French school models? |
| RQ6 | How far do images rendered from synthetic ink carry an offline recogniser, and can trajectories recovered from images reuse the online pipeline? |

## Out of scope for now

- Handwritten mathematics beyond detecting that a region is mathematical.
- Historical documents. Projects such as Kraken and eScriptorium already address them.
- Training on user data without explicit, revocable consent.
