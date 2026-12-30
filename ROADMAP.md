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

Status: `todo`, `in progress`, `review` (merged, waiting for a maintainer decision such as accepting an ADR or approving datasets), `done`, `blocked`, `deferred` (postponed by the maintainer, not planned for now).

Shipped models (2026-12-30). Hub repository [InkCommons/inkcommons-recognition-preview](https://huggingface.co/InkCommons/inkcommons-recognition-preview).

| Where | Model | Hub tag, commit | Card |
| --- | --- | --- | --- |
| Website demo, Auto, Text and Number ([site #137](https://github.com/InkCommons/inkcommons.github.io/pull/137)) | M2.12 research preview, a dual-view reader over the M2.11 research preview trajectory model, published on the Hub on 2026-12-21; not the M2.11 and M2.12 tasks below | `m2.12-preview`, `b15ff6c` | Hub README only |
| Website Evaluate page, inline maths and the demo's alphabet and LMs | M2.10 preview | `m2.10-preview`, `c864e49` | [m2.10-preview](docs/models/m2.10-preview.md) |
| Obsidian plugin, `main` ([obsidian #27](https://github.com/InkCommons/inkcommons-obsidian/pull/27); release 0.8.1 still pins M2.8) | M2.9 preview | `m2.9-preview`, `de5948a` | [m2.9-preview](docs/models/m2.9-preview.md) |
| Website Formula demo ([site #174](https://github.com/InkCommons/inkcommons.github.io/pull/174)) and `inkinbox` default maths model ([#422](https://github.com/InkCommons/inkcommons-recognition/pull/422)) | M8.17b maths preview | `m8.17b-math-preview`, `5680451` | [m8.17b-math-preview](docs/models/m8.17b-math-preview.md) |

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
| M1.4 | Dataset cards and publication of approved synthetic sets on the Hugging Face Hub. Published: [InkCommons/synthetic-documents](https://huggingface.co/datasets/InkCommons/synthetic-documents) (`documents-v1`, CC BY 4.0, card and datasheet, [ADR 0054](docs/adr/0054-synthetic-documents-corpus.md), [#397](https://github.com/InkCommons/inkcommons-recognition/pull/397), [#407](https://github.com/InkCommons/inkcommons-recognition/pull/407), [#410](https://github.com/InkCommons/inkcommons-recognition/pull/410), [issue #388](https://github.com/InkCommons/inkcommons-recognition/issues/388)). The other synthetic sets are not published | here `docs/`, Hub | M1.2 | in progress |
| M1.5 | Contribution protocol for volunteer handwriting: consent, anonymisation, licence, withdrawal | here `docs/` | M0.3 | review |

**Exit criteria:** reproducible synthetic and real training sets with cards, and a fixed test set per language that is never used for training.

### M2 · Baseline model

| ID | Task | Where | Depends on | Status |
| --- | --- | --- | --- | --- |
| M2.1 | Preprocessing in Rust: resampling, normalisation of size, slant and baseline, features. Julia training calls the same code through a C interface (`ccall`), so training and inference cannot drift | here `crates/`, `ml/` | M0.4 | done |
| M2.2 | Baseline online recogniser: recurrent or transformer encoder with CTC, character vocabulary for French and English, trained in Julia (Lux.jl or Flux.jl) | here `ml/` | M1.2, M2.1 | done |
| M2.3 | Decoding in Rust: greedy and beam search, lexicon, small n-gram language model, confidence scores | here `crates/` | M2.2 | review |
| M2.4 | Experiments on synthetic-only, real-only and mixed training. Report CER and WER per corpus | here `eval/` | M1.3, M2.2 | done |
| M2.5 | Model card and first released checkpoint | here `docs/models/` | M2.4 | done |
| M2.6 | [Delayed marks](docs/spec/delayed-marks.md): read accents, i dots and t bars written after the word next to their letter, in shared Rust preprocessing, with spans on the original strokes. [Evaluation without retraining](eval/reports/m2.6-delayed-marks.md) | here `crates/`, `eval/` | M2.1, M2.4 | review |
| M2.6b | Retrain the shared model with marks in three orders (after the letter, after the word, native) from truth spans, read in the `strokes` order at training and inference, and with generic synthetic words with capitals, accented capitals, œ/æ and ç ([issue #126](https://github.com/InkCommons/inkcommons-recognition/issues/126)). [Report](eval/reports/m2.6b-retrain.md) | here `crates/`, `ml/`, `data/`, `eval/` | M2.6, M5.1h | review |
| M2.7 | Digits, numbers and inline symbols: [output types](docs/adr/0026-output-types.md) (ADR), CTC class mask in Rust and WebAssembly, numeric and mixed training texts and [training share](ml/recipes/m2.7b.toml), [evaluation](eval/reports/m2.7-digits-baseline.md) | here `crates/`, `data/`, `eval/` | M2.4, M2.5 | in progress |
| M2.7b | Retrain with the numeric share and the extended alphabet (`* < = > ^ × °`), warm start by scalar from the current checkpoint, gates of the M2.7b recipe. [Report](eval/reports/m2.7b-retrain.md) | here `ml/`, `eval/` | M2.7, M2.6b run finished | review |
| M2.7r | Publish the M2.7b checkpoint (arm (b), seed 27) as the public preview: [model card](docs/models/m2.7b-preview.md), [mark order in model metadata](docs/adr/0027-mark-order-metadata.md) (ADR), [writer adapters up to 256 classes](docs/adr/0028-writer-adapter-classes.md) (ADR), Hugging Face tags `m2.5-preview` and `m2.7b-preview`, website demo with output types | here `docs/`, `ml/`, Hub, `inkcommons.github.io` | M2.7b, maintainer approval | review |
| M2.7c | Record the output type in stored results: next result contract revision, batched with other contract changes | here `docs/spec/`, `schema/`, `inkcommons-core` | M2.7 | todo |
| M2.7d | Engine paths for `² ³ ± ÷ ≤ ≥ µ`, then move the pending numeric prompts into training | `inkcommons-cursive`, here `data/` | M2.7 | todo |
| M2.8 | Robustness to everyday ink: seeded synthetic augmentations (pen lifts inside words, print-like letters, mouse-like capture, capital first letter) with valid truth spans, broken, print and mouse evaluation sets, and a control and an augmented arm trained from M2.7b on GEEKR9 with a [frozen rule](ml/recipes/m2.8.toml). The augmented arm passes; (b) seed 27 is published as the [M2.8 preview](docs/models/m2.8-preview.md), Hugging Face tag `m2.8-preview`, and becomes the model of the website demo and the Obsidian plugin. [Report](eval/reports/m2.8-robustness.md) | here `crates/synth`, `ml/`, `data/synth/`, `eval/`, `docs/`, Hub, `inkcommons.github.io`, `inkcommons-obsidian` | M2.7b, maintainer approval | review |
| M2.9 | Real handwriting: delayed marks and shapes. Delayed strokes in synthesis (accents, cedilla, diaeresis, dots, t bars, the 4, 5 and 7 bars, the second stroke of x; moved, rotated, resized; mark orders extended to digits), school letter forms, line features version 2 for the dropped leading character ([ADR 0035](docs/adr/0035-start-offset-features.md), rejected: no gain over the delayed data), and a control and two candidate arms from M2.8 (b) with a [rule frozen before training](ml/recipes/m2.9.toml). Trained on WULFENIX with the maintainer's go: the delayed arm (seed 27) passes the rule and is published as the [M2.9 preview](docs/models/m2.9-preview.md), Hugging Face tag `m2.9-preview` ([#187](https://github.com/InkCommons/inkcommons-recognition/pull/187)). It was the website demo model until M2.10 (2026-12-20), is pinned on the Obsidian plugin's `main` ([obsidian #27](https://github.com/InkCommons/inkcommons-obsidian/pull/27)) and stays the reference shipped model of M2.11 to M2.14. [Report](eval/reports/m2.9-real-delayed-marks.md) | here `crates/synth`, `crates/recognizer`, `crates/eval`, `ml/`, `data/synth/`, `eval/`, `docs/`, Hub, `inkcommons.github.io`, `inkcommons-obsidian` | M2.8, maintainer approval | published (Hub tag `m2.9-preview`) |
| M2.10 | Line model fine-tuned with real ink, as M8.11d: the maintainer's word and Evaluate captures for training, and a [held-out line list](docs/data/line-heldout-capture.md) (80 French prompts in no text prompt pool, half dev, half test read once) for selection and the final report, so the score is not inflated by prompts seen in training. Rule frozen before training; trained on WULFENIX with the maintainer's go. The r30 arm (seed 7, TTA decoding) passes the rule with [amendment 1](eval/thresholds/m2.10-real.toml) and is published as the [M2.10 preview](docs/models/m2.10-preview.md), Hugging Face tag `m2.10-preview` ([#248](https://github.com/InkCommons/inkcommons-recognition/pull/248), [#254](https://github.com/InkCommons/inkcommons-recognition/pull/254)). The site pins it (`recognition/demo/model.js`, Hub `c864e49`) for the Evaluate page and inline maths; since [site #137](https://github.com/InkCommons/inkcommons.github.io/pull/137) the demo reads text with the Hub `m2.12-preview` reader (see Shipped models). [Report](eval/reports/m2.10-real.md) | here `data/prompts/`, `crates/eval`, `crates/inbox`, `ml/`, `eval/`, `docs/`, `inkcommons.github.io` | M2.9, maintainer approval | published (Hub tag `m2.10-preview`) |
| M2.11 | Real handwriting: a large gain on PluColl words, not another marginal one. [Diagnosis and plan](eval/reports/m2.11-plan.md) and [rule frozen before training](eval/thresholds/m2.11-plucoll.toml) (with amendment 1): more real ink of the same training writers (the PluColl [sessions view](docs/datasets/loaders.md)), fresh geometric augmentation of real words, then a function-preserving widening to 128 units, then decoding; three seeds and a control arm (ADR 0041), selection on the never-read sessions dev, PluColl test read once. Trained on GEEKR9 with the [run kit](scripts/m211/README.md). [Report](eval/reports/m2.11-plucoll.md): no grade, M2.9 stays the best PluColl model ([#351](https://github.com/InkCommons/inkcommons-recognition/pull/351)). Its TTA prerequisite p5 merged afterwards ([report](eval/reports/m2.11-p5-tta.md), [#391](https://github.com/InkCommons/inkcommons-recognition/pull/391), [ADR 0053](docs/adr/0053-final-reading-tta.md) accepted in [#399](https://github.com/InkCommons/inkcommons-recognition/pull/399)) | here `crates/corpora`, `ml/`, `scripts/`, `eval/`, `docs/`, Hub | M2.9, maintainer approval | done |
| M2.12 | More varied synthetic handwriting: a style sampler in `crates/synth` (PluColl training-writer population, documented random prior) and a training campaign under the improvement protocol (ADR 0041). [Plan](eval/reports/m2.12-plan.md), [rule](eval/thresholds/m2.12-styles.toml), [report](eval/reports/m2.12-styles.md): no grade, M2.9 stays the shipped model ([#339](https://github.com/InkCommons/inkcommons-recognition/issues/339)) | here `crates/synth`, `ml/`, `scripts/`, `eval/` | M2.11 | done |
| M2.13 | Real-word levers, two starts (M2.9 and the M2.12 I-SA checkpoint) and synthetic document lines, with fresh PluColl views and TTA-3 decoding, under the improvement protocol. [Plan](eval/reports/m2.13-plan.md), [rule](eval/thresholds/m2.13-lines.toml), [report](eval/reports/m2.13-lines.md): no grade (the special words en test guard fails), M2.9 stays the shipped model ([#402](https://github.com/InkCommons/inkcommons-recognition/pull/402), [#411](https://github.com/InkCommons/inkcommons-recognition/pull/411), [#415](https://github.com/InkCommons/inkcommons-recognition/pull/415), [#416](https://github.com/InkCommons/inkcommons-recognition/pull/416), [#417](https://github.com/InkCommons/inkcommons-recognition/pull/417)) | here `crates/corpora`, `ml/`, `scripts/`, `eval/` | M2.12 | done |
| M2.14 | Short runs from the M2.12 I-SA start, with and without special words. [Plan](eval/reports/m2.14-plan.md), [rule](eval/thresholds/m2.14-lines.toml), [report](eval/reports/m2.14-lines.md): no new candidate (the rule falls back to the M2.12 candidate), the test not read by maintainer decision, M2.9 stays the shipped model ([#419](https://github.com/InkCommons/inkcommons-recognition/pull/419), [#421](https://github.com/InkCommons/inkcommons-recognition/pull/421), [#426](https://github.com/InkCommons/inkcommons-recognition/pull/426)) | here `data/synth`, `ml/`, `scripts/`, `eval/` | M2.13 | done |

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
| M4.3 | Optional external backends with explicit consent: platform APIs, commercial SDKs, vision-language models | `inkcommons-core` | M4.1 | deferred |
| M4.4 | Public demo page | `inkcommons.github.io` | M3.3 | done |
| M4.5 | Recognition debug view: engine debug output (ADR 0029), demo panel, Obsidian modal | here, inkcommons.github.io, inkcommons-obsidian | M4.2 | in progress |
| M4.6 | Edit gestures: a small on-device classifier, separate from text recognition, for strike-through or scratch-out to delete, circling (lasso) to select and a caret to insert. It uses the stroke shape and its overlap with existing ink and recognised words, returns the target ink and word spans, and abstains (keeps the stroke as ink) when unsure. Trained on synthetic gestures over engine ink plus commercially usable captures. Rust runtime and WebAssembly, size and latency budget, false-trigger rate on ordinary writing as the main metric | here `crates/`, `ml/` | M4.1, M5.2 | todo |
| M4.6b | Apply edit gestures in the `inkcommons-core` editor: delete, select and insert at the caret, with preview, undo and a setting to turn them off | `inkcommons-core` | M4.6 | todo |

### M5 · Quality

| ID | Task | Where | Depends on | Status |
| --- | --- | --- | --- | --- |
| M5.1 | Writer adaptation from user corrections, on device | here | M4.2 | in progress |
| M5.2 | Page analysis: separate text, drawings and mathematics; segment lines and words. The synthetic `pages-v1` test split was read once ([report](eval/reports/m5.2-page-analysis.md#m52-test-reading-of-the-synthetic-pages-read-once-2026-12-25), [corpus](eval/reports/m5.2-synthetic-pages.md), [#401](https://github.com/InkCommons/inkcommons-recognition/pull/401)); evaluation on real pages is closed as not planned ([#326](https://github.com/InkCommons/inkcommons-recognition/issues/326)) | here | M2.4 | in progress |
| M5.2b | Multi-line ink: segment lines before line recognition, multi-line capture prompts, line scoring, converter and `inkinbox` routing. [Report](eval/reports/m5.2b-multiline.md) ([#194](https://github.com/InkCommons/inkcommons-recognition/pull/194), [#204](https://github.com/InkCommons/inkcommons-recognition/pull/204), [#208](https://github.com/InkCommons/inkcommons-recognition/pull/208)) | here `crates/recognizer`, `crates/eval`, `crates/corpora`, `crates/inbox` | M5.2 | done |
| M5.3 | Recognition and synthesis loop: rewrite recognised text in the user's style and compare | here, `inkcommons-cursive` | M2.4 | in progress |
| M5.3b | [Replay confirmed text in school order](docs/spec/school-replay.md) and pair it with captured gestures | here | M5.3 comparison, M7.6 | in progress |
| M5.3f | [Configurable model gesture](docs/research/gesture-settings-defaults.md): mark timing, handedness, t bar direction, with sourced defaults | here | M5.3b | in progress |
| M5.5 | Graphometry: measure a handwriting style (page, word, letter, stroke, kinematics) with uncertainty, summarise it as an interpretable style profile and draw engine parameters from population profiles to vary synthetic training ink. Design in [ADR 0043](docs/adr/0043-graphometry.md); first slice `crates/graphometry`, synthetic round trip before any real ink; usefulness decided by an ADR 0041 experiment. Merged: `crates/graphometry`, ADR 0043 accepted ([#293](https://github.com/InkCommons/inkcommons-recognition/pull/293)), [round trip](eval/reports/graphometry-roundtrip.md) and [alignment](eval/reports/graphometry-alignment.md) reports, profile builder ([#301](https://github.com/InkCommons/inkcommons-recognition/pull/301)), `write_page` ([#372](https://github.com/InkCommons/inkcommons-recognition/pull/372)), [style sampler](docs/data/style-sampler.md) ([#343](https://github.com/InkCommons/inkcommons-recognition/pull/343)) | here `crates/graphometry`, `docs/`, `eval/`, `inkcommons-cursive` | M5.3, ADR 0043 acceptance for real ink | in progress |
| M5.4 | Children's handwriting on school ruling, with an academic partner | here | M1.5 | deferred |

### M6 · More languages and scripts

| ID | Task | Where | Depends on | Status |
| --- | --- | --- | --- | --- |
| M6.1 | Other Latin-script languages: vocabulary, lexicons, test sets | here | M2.5 | todo |
| M6.2 | Arabic, right to left, using synthetic data from the engine | here | M2.5 | deferred |
| M6.3 | Devanagari and other Brahmic scripts | here | M2.5 | deferred |
| M6.4 | Japanese kana and vertical writing | here | M2.5 | deferred |

### M7 · Offline recognition (images)

Recognise handwriting that exists only as images: photos, scans, PDFs. See [ADR 0015](docs/adr/0015-offline-recognition-scope.md). Starts after the online pipeline is validated on real handwriting.

| ID | Task | Where | Depends on | Status |
| --- | --- | --- | --- | --- |
| M7.1 | Survey of offline handwriting recognition: line and page models, segmentation, datasets and licences, Rust and WebAssembly feasibility | here `docs/research/` | | done |
| M7.2 | Result contract v2: link characters to image regions as well as strokes | here `docs/spec/`, `schema/` | M7.1 | review |
| M7.3 | Synthetic line and page images rendered from engine ink: pen width, ruling, noise, blur, perspective | here `crates/` | M7.1 | done |
| M7.4 | Baseline offline line recogniser (convolutional encoder with CTC), trained in Julia, Rust runtime, shared decoder | here `ml/`, `crates/` | M7.2, M7.3 | review |
| M7.5 | Page to line segmentation for images | here `crates/` | M7.4 | deferred |
| M7.6 | [Feasibility study](docs/research/m7.6-trajectory-recovery.md) on recovering pen trajectories for the online and gesture pipelines. See the [M7.6b graph experiment](eval/reports/m7.6b-graph-recovery.md) | here `docs/research/` | M7.1 | deferred |
| M7.7 | Online + offline fusion: render captured ink, union of N-best, log-linear rescoring; oracle and tuned gains on real and synthetic ink. [Report](eval/reports/m7.7-online-offline-fusion.md) | here `crates/`, `eval/` | M2.6b, M7.4 | review |
| M7.7b | Offline pilot for fusion: `strip-ctc-v2` dilated CNN trained on clean renders of the online model's own ink, one seed, gates G1 and G2 frozen before scoring. [Report](eval/reports/m7.7b-offline-pilot.md) | here `ml/`, `crates/`, `eval/` | M7.7, M2.7b | review |
| M7.7c | Second offline pilot: more weight on real ink, selection on real-word validation loss, gates G1 and G2 unchanged and re-frozen before training. [Report](eval/reports/m7.7c-offline-pilot.md) | here `ml/`, `crates/`, `eval/` | M7.7b | review |
| M7.7d | Online + offline fusion, three seeds of the M7.7c recipe: G1 reported only, G2a and G2b required on each seed, rule frozen before training. Stopped by the pre-registered rule (seed 27 misses G2a); fusion not shipped. [Report](eval/reports/m7.7d-offline-fusion-seeds.md) | here `ml/`, `scripts/`, `eval/` | M7.7c | review |

### M8 · Mathematics

Recognise handwritten mathematical expressions in maths regions, with every symbol linked to its strokes. Generation of handwritten formulas comes first. Models must allow commercial use. See [ADR 0022](docs/adr/0022-mathematical-expressions-scope.md).

Priority (maintainer, 2026-12-18): M8 is the priority track. Critical path to the exit criteria: whole-formula regions ([#145](https://github.com/InkCommons/inkcommons-recognition/issues/145)), a commercially usable real formula test set (the maintainer will write a first set of real formulas through M8.14), then M8.11, M8.16 (model card, named M8.12 until 2026-12-20) and M8.15.

Coordinator note (2026-12-30): whole-formula regions ([#145](https://github.com/InkCommons/inkcommons-recognition/issues/145)) are done, closed on 2026-12-18 by [#165](https://github.com/InkCommons/inkcommons-recognition/pull/165).

| ID | Task | Where | Depends on | Status |
| --- | --- | --- | --- | --- |
| M8.0 | Scope ADR: initial symbols and structures, architecture direction, data rules, milestone | here `docs/adr/` | | done |
| M8.1 | Survey of online mathematical expression recognition: structural and encoder-decoder approaches, published sizes and accuracies on CROHME 2014, 2016, 2019 and 2023 and on MathWriting, Rust and WebAssembly feasibility, open engines and their licences, licence audit of real maths ink corpora for commercial use, output formats (LaTeX, Presentation and Content MathML, OpenMath Content Dictionaries, MathJSON) | here `docs/research/` | M8.0 | done |
| M8.2 | Maths result contract: symbols with stroke spans, relations, label graph, LaTeX, Presentation MathML, scored hypotheses, place of an optional semantic export. ADR, JSON schema, Rust and Julia types, examples, InkML profile extension, shared with `inkcommons-core` | here `docs/spec/`, `schema/`, `crates/`, `ml/` | M8.0 | done |
| M8.3 | Symbol and relation vocabulary, LaTeX subset accepted as input and its canonical form (one spelling per formula), ground truth label graph format compatible with CROHME `.lg` files. Internal formats only, no shared contract | here `docs/spec/`, `crates/` | M8.0 | done |
| M8.4 | Metrics in Rust: expression rate exact and within one or two errors, segmentation, symbol and relation scores on label graphs, checked by hand against the lgeval definitions | here `crates/eval`, `docs/` | M8.2, M8.3 | done |
| M8.5a | Handwritten formulas in the engine: paths for every M8.3 symbol with several stroke orders, 2D layout from the M8.3 LaTeX subset (exponents, indices, fractions, limits, radicands), per-symbol stroke indices and relations, seeded variation | `inkcommons-cursive` | M8.3 | done |
| M8.5b | Synthetic maths corpus: formula sampling with licences, engine calls, augmentation (size, slant, spacing, baseline drift, stroke order), sharding, InkML with label graphs and manifests | here `crates/synth` | M8.5a | done |
| M8.6 | Loaders for approved real maths ink that allows commercial use (corpora from the M8.1 audit, volunteer maths ink), with deterministic splits and label graphs where available. [Report](eval/reports/m8.6-detexify.md) | here `crates/corpora` | M8.3, approval of at least one such source | done |
| M8.7 | Isolated symbol classifier trained on synthetic ink. [Report](eval/reports/m8.7-symbol-classifier.md) | here `ml/` | M8.5b | done |
| M8.8 | Stroke model for segmentation, symbol and relation classes, safetensors export, Rust parity tests. [Report](eval/reports/m8.8-stroke-model.md) | here `ml/`, `crates/` | M8.7 | done |
| M8.9 | Global parsing in Rust from candidate graph to label graph, LaTeX and MathML, n best. Reports: [parser](eval/reports/m8.9-parser.md), [n best](eval/reports/m8.9-nbest.md) | here `crates/` | M8.8 | done |
| M8.10 | WebAssembly build, size and latency budget per formula, connection to M5.2 maths regions. [Report](eval/reports/m8.10-math-wasm-budget.md), [ADR 0033](docs/adr/0033-wasm-math-module.md) accepted. [#143](https://github.com/InkCommons/inkcommons-recognition/issues/143) is closed, and so are whole-formula regions ([#145](https://github.com/InkCommons/inkcommons-recognition/issues/145), by [#165](https://github.com/InkCommons/inkcommons-recognition/pull/165)); only the phone latency remains (the report's "TODO for phone") | here `crates/` | M8.9 | in progress |
| M8.11 | Experiments: synthetic only, real only, mixed, on commercially usable real ink, with M8.4 metrics per corpus. [Report](eval/reports/m8.11-real-gap.md), [rules](eval/thresholds/m8.11-real-gap.toml), [model card](docs/models/m8.11-math-preview.md): arm A seed 7 published on 2026-12-19 | here `eval/` | M8.6, M8.9 | published (Hub tag `m8.11-math-preview`) |
| M8.11b | Targeted synthetic maths ink for the errors M8.11 leaves on real formulas: large operators and function names, split two-stroke symbols, drift into exponents. Arms O, S, D and OSD against the M8.11 preview, selection on synthetic validation and the real dev set, final test on a new real list (v3) read once. [Report](eval/reports/m8.11b-targeted.md), [rules](eval/thresholds/m8.11b-targeted.toml) | here `crates/synth`, `ml/`, `eval/` | M8.11, M8.14 | done, not accepted |
| M8.11c | Decoder-side fix for the maths preview, no training: n-best rescoring with a LaTeX token prior built from the synthetic train formulas, over the readings plus combinations of label changes. Weight chosen on the real dev set (list v2) only, behind an option. [Report](eval/reports/m8.11c-rescoring.md), [rules](eval/thresholds/m8.11c-rescoring.toml) | here `crates/recognizer`, `crates/eval` | M8.11 | done |
| M8.11d | First maths training on real ink: one consented real capture (40 formulas), aligned to its reference LaTeX by the preview models, lightly augmented, mixed into the synthetic arm A data at 5, 15 or 30 % of the steps of a fine-tuning of the M8.11 preview, against a fine-tuning without real ink. Selection on synthetic validation as a guard and the real dev set (list v2) read with the LaTeX prior; final test on list v3 read once. [Report](eval/reports/m8.11d-real.md), [rules](eval/thresholds/m8.11d-real.toml), [model card](docs/models/m8.11d-math-preview.md) | here `crates/recognizer`, `crates/eval`, `ml/` | M8.11, M8.11c | published (Hub tag `m8.11d-math-preview`) |
| M8.11e | Maths coverage run: named functions, integrals with bounds, Greek letters, capitals in fractions, selection on the real dev data. [Report](eval/reports/m8.11e-coverage.md), [rules](eval/thresholds/m8.11e.toml): no new model (every trained arm fails the synthetic V1 guard), `m8.11d-math-preview` stays; the list 4 test half not read | here `crates/synth`, `ml/`, `eval/` | M8.11d | done |
| M8.11f | LaTeX priors from public formula text and a small language model, against the M8.11c trigram. [Report](eval/reports/m8.11f-latex-prior.md), [rules](eval/thresholds/m8.11f-latex-prior.toml): p-text adopted with the M8.11d reader; [follow-up with the M8.16 reader](eval/reports/m8.11f-m816.md), [rules](eval/thresholds/m8.11f-m816.toml): not adopted, the M8.11c trigram stays | here `data/formulas.toml`, `crates/eval`, `ml/`, `eval/` | M8.11c, M8.11d | done |
| M8.12 | Maths vocabulary v2 run ([ADR 0039](docs/adr/0039-math-vocabulary-v2.md), 182 classes): fine-tuning of M8.11d on synthetic formulas of grammar 3 with a layout control, an old-layout mix and a writing-order arm, real ink at 5 %, selection under the improvement protocol ([ADR 0041](docs/adr/0041-improvement-protocol.md)). [Rules](eval/thresholds/m8.12.toml), [selection](eval/reports/m8.12/selection.json), [test](eval/reports/m8.12/test.json): the registered selection kept M8.11d; [amendment 3](https://github.com/InkCommons/inkcommons-recognition/pull/296) promoted the control c1, which became M8.16 ([#307](https://github.com/InkCommons/inkcommons-recognition/pull/307)) | here `crates/synth`, `ml/`, `eval/` | M8.11d | done |
| M8.13 | Semantic export from the label graph: Strict Content MathML with OpenMath Content Dictionary symbols and MathJSON, several interpretations or abstention on ambiguity, tested on hand-built cases | here `crates/`, `docs/spec/` | M8.2, M8.9 | todo |
| M8.14 | Maths prompts for volunteer contributions under the M1.5 protocol, with a licence that allows commercial use and per-symbol confirmation by the writer. First real formulas (one writer, 40 formulas, CC BY 4.0): [report](eval/reports/m8.14-first-real-formulas.md) | here `docs/`, capture page | M1.5, M8.3 | review |
| M8.15a | Site page on writing formulas: realistic maths and physics examples (for example quadratic formula, sums and integrals, Maxwell and Schrödinger equations, kinematics with units and vectors), handwritten with the formula engine and replayed stroke by stroke, plus free input through a MathLive math field (LaTeX underneath) rendered in a chosen hand. Bilingual, local only | `inkcommons.github.io`, `inkcommons-cursive-math` | M8.5a | todo |
| M8.15b | Site page on recognising formulas: what is recognised (M8.3 vocabulary), honest status and limits, then a demo that writes a formula, shows symbols and relations with their strokes, LaTeX and MathML, and lets the writer correct it in a MathLive field. Results are linked to the writing page. First slice: a Formula type in the website demo ([site #46](https://github.com/InkCommons/inkcommons.github.io/pull/46)), with the [draft model card](docs/models/m8.10-math-preview.md) of the M8.8 models | `inkcommons.github.io` | M8.10, M8.15a | in progress |
| M8.16 | Model card with licences and evidence that every training and evaluation source allows commercial use, integration issues for `inkcommons-core`, `inkcommons-plugin` and `inkcommons-obsidian` (MathJax rendering next to the ink, per-symbol correction, opening a hypothesis in the MathLive equation dialog) | here `docs/models/`, issues | M8.11 | in progress: [model card](docs/models/m8.16-math-preview.md) published (Hub tag `m8.16-math-preview`, M8.12 arm c1 seed 9 after [amendment 3](eval/thresholds/m8.12.toml)). Integration issues filed on 2026-12-21: [core #20](https://github.com/InkCommons/inkcommons-core/issues/20), [plugin #17](https://github.com/InkCommons/inkcommons-plugin/issues/17), [obsidian #31](https://github.com/InkCommons/inkcommons-obsidian/issues/31), all closed on 2026-12-28, with the earlier [core #10](https://github.com/InkCommons/inkcommons-core/issues/10) closed on 2026-12-30; what remains is in [core #22](https://github.com/InkCommons/inkcommons-core/issues/22) and [plugin #19](https://github.com/InkCommons/inkcommons-plugin/issues/19). Diagnoses of the M8.16 reader: [crossed x read as X](eval/reports/m8.16-x-case.md) ([#334](https://github.com/InkCommons/inkcommons-recognition/issues/334)), [open-hook z](eval/reports/m8.16-z-descender.md) ([#404](https://github.com/InkCommons/inkcommons-recognition/issues/404)). The published maths model is now [m8.17b-math-preview](docs/models/m8.17b-math-preview.md) ([#418](https://github.com/InkCommons/inkcommons-recognition/pull/418), [#420](https://github.com/InkCommons/inkcommons-recognition/pull/420), Hub commit `5680451`), on the site ([site #174](https://github.com/InkCommons/inkcommons.github.io/pull/174)) and the `inkinbox` default ([#422](https://github.com/InkCommons/inkcommons-recognition/pull/422)) |
| M8.17 | The open-hook descending z ([#404](https://github.com/InkCommons/inkcommons-recognition/issues/404)): synthetic formulas of the current engine with that z, a supplement that writes some x as z, fine-tunes from M8.12 c1 (seeds 7, 8, 9) with real ink at 5 %. [Report](eval/reports/m8.17-z.md), [rules](eval/thresholds/m8.17-z.toml): dev results, no grade; not released and stopped before the test (list 6 not read for M8.17): its arms read more crossed x as X | here `crates/synth`, `data/`, `eval/` | M8.16 | done |
| M8.17b | The open z with the crossed x kept ([#404](https://github.com/InkCommons/inkcommons-recognition/issues/404), [#334](https://github.com/InkCommons/inkcommons-recognition/issues/334)): a crossed-x supplement, a crossed-x guard and a `\times` guard. [Report](eval/reports/m8.17b-xcross.md), [rules](eval/thresholds/m8.17b-xcross.toml), [model card](docs/models/m8.17b-math-preview.md): preview grade, arm b1 seed 8, list 6 test read once, published on 2026-12-26 ([#418](https://github.com/InkCommons/inkcommons-recognition/pull/418), [#420](https://github.com/InkCommons/inkcommons-recognition/pull/420)) | here `crates/synth`, `data/synth/`, `eval/`, `docs/`, Hub | M8.17 | published (Hub tag `m8.17b-math-preview`) |
| M8.18 | The letter t in maths rows: a t supplement (parametric rows, joined t) and a t probe. [Probe baseline](eval/reports/m8.18-t-probe-baseline.md), [report](eval/reports/m8.18-t-forms.md), [rules](eval/thresholds/m8.18-t-forms.toml): no candidate, `m8.17b-math-preview` stays. No real test list exists for this line, so any candidate is at most a preview | here `crates/synth`, `data/synth/`, `eval/` | M8.17b | done |
| M8.18b | M8.18 with the real training share. [Report](eval/reports/m8.18b-t-real.md), [rules](eval/thresholds/m8.18b-t-real.toml): no candidate, `m8.17b-math-preview` stays | here `eval/` | M8.18 | done |
| M8.18c | A lighter t supplement (1,000 pages). [Report](eval/reports/m8.18c-t-light.md), [rules](eval/thresholds/m8.18c-t-light.toml): no candidate, `m8.17b-math-preview` stays | here `crates/synth`, `data/synth/`, `eval/` | M8.18b | done |
| M8.18d | The t supplement under a noise-aware real dev guard, with maths list 7 as the real dev list in six parts ([#436](https://github.com/InkCommons/inkcommons-recognition/pull/436), [#437](https://github.com/InkCommons/inkcommons-recognition/pull/437), proposal [#439](https://github.com/InkCommons/inkcommons-recognition/pull/439)). [Report](eval/reports/m8.18d-noise-guard.md), [rules](eval/thresholds/m8.18d-noise-guard.toml): t1h seed 18 is a candidate, at most a preview; not published, publication is a separate maintainer decision ([#440](https://github.com/InkCommons/inkcommons-recognition/pull/440)) | here `data/prompts/`, `crates/`, `eval/` | M8.18c | done |
| M8.18e | A confirmation reading of the M8.18d candidate on unread parts of list 7, against `m8.17b-math-preview`, no training, before any publication. [Rule](eval/thresholds/m8.18e-confirm.toml) proposed, not accepted; nothing started ([#442](https://github.com/InkCommons/inkcommons-recognition/pull/442)) | here `eval/` | M8.18d | review |

**Exit criteria:** a synthetic-only maths model runs in a browser on M5.2 regions with known label graph and expression rates, and the same metrics on at least one approved real maths test set that allows commercial use.

## Research questions

| ID | Question |
| --- | --- |
| RQ1 | How much real handwriting does a model pre-trained on InkCommons synthetic ink need to reach the error rate of a model trained on real data only? |
| RQ2 | Which synthetic variations matter most: hands, pen parameters, slant, speed, noise or text sources? |
| RQ3 | How quickly does on-device adaptation from a user's corrections reduce errors, and how is overfitting avoided? |
| RQ4 | Can recognition and synthesis reinforce each other, for example to explain errors or to beautify notes? |
| RQ5 | What helps recognise children's handwriting taught with French school models? |
| RQ6 | How far do images rendered from synthetic ink carry an offline recogniser, and can trajectories recovered from images reuse the online pipeline? |
| RQ7 | How far does a model trained only on synthetic maths ink carry on real maths ink that allows commercial use, measured by expression rate and label graph scores? |
| RQ8 | How much commercially usable real maths ink, such as isolated symbols or volunteer formulas, closes the gap to a model trained on real data only, and does symbol or structure error dominate what remains? |
| RQ9 | Does writer adaptation (M5.1) also reduce errors on mathematical symbols, and can a confirmed text sample adapt the symbol classifier? |
| RQ10 | Under a browser budget, how close can a structural recogniser come to published encoder-decoder results while keeping symbol to stroke links? |

## Out of scope for now

- Handwritten mathematics beyond the M8 initial scope: matrices, arrays and diagrams.
- Historical documents. Projects such as Kraken and eScriptorium already address them.
- Training on user data without explicit, revocable consent.
