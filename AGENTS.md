# Working on InkCommons Recognition

This guide applies to every contributor, human or AI agent. Read it before changing anything. The plan is in [ROADMAP.md](ROADMAP.md).

## Mission

Recognise text from handwriting captured as digital ink, starting with French and English. Keep the ink as the source of truth and run locally by default.

## Golden rules

1. **Never lose the ink.** Code that reads InkML must not rewrite or drop traces. Recognition results are separate annotations.
2. **No data or weights in git.** Raw datasets, generated corpora, checkpoints and weight files (`*.safetensors`) go to the Hugging Face Hub or local storage under ignored paths (`data/raw/`, `data/generated/`, `models/`). Tiny synthetic fixtures under `eval/fixtures/` are the only exception.
3. **Licences first.** Do not download or use a dataset until its entry in `data/datasets.toml` has `status = "approved"`. Only a maintainer approves. Record the licence URL and the date you checked it.
4. **Privacy.** Never commit real handwriting from a person without recorded consent. Tests use synthetic ink only. A backend that sends ink off the device must be opt-in and documented.
5. **Reproducibility.** Seed every random process. Scripts take explicit paths and write a manifest of inputs, versions and parameters next to their outputs.
6. **Contracts are versioned.** The recognition result schema and the InkML annotation profile are shared with `inkcommons-core`. Change them only through an ADR, bump the version and update Rust, Julia, schema and examples in the same pull request.
7. **Rust and WebAssembly.** Everything that runs at recognition time (preprocessing, inference, decoding) is Rust and must build for `wasm32-unknown-unknown`. Do not add C or C++ dependencies, threads, file system or network access to `crates/recognizer`. Machine learning (training, experiments, analysis) is Julia in `ml/`. There is no Python in this repository: do not add Python code, scripts or CI steps.
8. **English** for code, comments, documentation, commits and pull requests.

## Attribution

End every commit message with exactly this line:

```text
Assisted-by: AI
```

Do not add `Co-Authored-By` lines, model names or "Generated with" footers to commits or pull request descriptions. Pull request descriptions end with the same `Assisted-by: AI` line.

## Repository map

| Path | Content | Owner area |
| --- | --- | --- |
| `crates/recognizer/` | Rust types, preprocessing, `Recognizer` trait, later the inference runtime | Rust |
| `crates/inkml/` | InkML reader and writer (pure Rust, builds for WebAssembly) | Rust |
| `crates/math/` | Maths symbol vocabulary, LaTeX subset and symbol label graphs (no dependencies, builds for WebAssembly) | Rust |
| `crates/eval/` | `inkrec` command: CER and WER scoring, maths label graph metrics, dataset manifest and model register checks | Rust |
| `crates/fixtures/` | Generates `eval/fixtures/` from the InkCommons Cursive engine | Rust |
| `crates/inbox/` | `inkinbox`: checks and files volunteer capture ZIPs and raw InkML files in private storage; private page to upload, view, replay, analyse and route captures (native only, not WebAssembly) | Data |
| `ml/` | Julia package `InkCommonsML`: training, experiments, analysis | Julia |
| `schema/` | JSON schemas of the shared contracts | Contracts |
| `data/datasets.toml` | Dataset candidates and their licence review | Data |
| `data/models.toml` | Pretrained models used offline (priors, teachers) and their licence review | Data |
| `data/formulas.toml` | Formula text sources for LaTeX priors, their licences and the hashes of the local canonical corpora | Data |
| `eval/` | Fixtures, test set definitions and evaluation reports | Evaluation |
| `docs/` | Architecture, specifications, research notes, ADRs, templates | Docs |

## How to work

1. **Pick a task.** Choose a task from ROADMAP.md whose dependencies are done. Find its GitHub issue or create one with the task template. Assign it to yourself or comment that you are working on it. Do not start a task someone else has claimed.
2. **Work in isolation.** Create a branch named `<task-id>-<short-slug>`, for example `m0.3-licence-audit`. When several agents share a machine, use one `git worktree` per agent. Never push to `main` and never rewrite another contributor's branch.
3. **Stay in scope.** Change only what the task needs. Report other problems in a new issue instead of fixing them on the way. If a task turns out larger than expected, stop and propose a split.
4. **Check.** Run `./scripts/check.sh` before every push. It runs the same checks as CI.
5. **Open a pull request** using the template. Link the issue and the task ID. Keep pull requests small enough to review in one sitting.
6. **Report.** When you finish, post a summary in the issue: what changed, how it was verified, open questions, and anything you could not do. Do not edit task status in ROADMAP.md. The coordinator does that after review.

## Coordination between agents

- One task, one owner, one branch. Tasks in different owner areas can run in parallel. Tasks that change a shared contract cannot run in parallel with each other.
- Record decisions that affect others as ADRs in `docs/adr/`, numbered sequentially. Use the next free number and rebase if someone takes it first.
- Large generated outputs are referenced by path or Hub URL in reports, not pasted.
- If you depend on unmerged work from another branch, say so in the pull request and wait for it to merge.

## Commands

```sh
./scripts/check.sh            # everything CI runs
cargo test --workspace        # Rust only
julia --project=ml -e 'using Pkg; Pkg.test()'   # Julia only
cargo run -p inkcommons-eval -- check-datasets data/datasets.toml   # dataset manifest check
cargo run -p inkcommons-eval -- check-models data/models.toml       # model register check
cargo run -p inkcommons-eval -- score refs.tsv hyps.tsv            # CER and WER
cargo run -p inkcommons-eval -- score-math refs/ hyps/             # maths label graph metrics
cargo run -p inkcommons-eval -- math-recognize pairs/ context/ corpus test out/ --candidates 5 --score   # maths recognition to .lg, then metrics
cargo run -p inkcommons-eval -- math-prompts data/prompts/math-v1.toml out.js   # check the maths prompts, write the site copy
cargo run -p inkcommons-eval -- multiline-prompts data/prompts/multiline-v1.toml out.js   # check the multi-line prompts, write the site copy
cargo run -p inkcommons-eval -- line-prompts data/prompts/line-heldout-v1.toml out.js   # check the held-out line prompts, write the site copy (docs/data/line-heldout-capture.md)
cargo run -p inkcommons-eval -- path-prompts data/prompts/path-v1.toml out.js   # check the contributor path prompts, write the site copy (docs/data/path-prompts.md)
cargo run -p inkcommons-eval -- score-lines refs.tsv hyps.tsv --per-sample   # multi-line scores (docs/data/multiline-capture.md)
cargo run -p inkcommons-eval -- multiline-recognize corpus out --model model.safetensors --score   # segment and read a multi-line corpus split (valid; test needs --allow-test)
cargo run -p inkcommons-corpora -- convert --format multiline-capture --input DIR --dataset inkcommons-volunteer-multiline --out NEW_DIR   # multi-line capture ZIPs to a corpus
cargo run -p inkcommons-eval -- math-regions pairs/ context/ corpus test --truth-lines   # page maths regions against truth formulas
cargo run -p inkcommons-synth --bin inksynth -- pages --out data/generated/pages-v1   # synthetic page corpus with truth and a fixed test split (eval/reports/m5.2-synthetic-pages.md)
cargo run -p inkcommons-eval -- page-score data/generated/pages-v1 dev --out dev.json   # page analysis scores (test: --allow-test --milestone ID --readings eval/readings/synthetic-pages.tsv)
cargo run -p inkcommons-synth --bin inksynth -- documents --out data/generated/documents-v1 --population FILE --render train,valid   # synthetic documents with truth, line images and a fixed test split (ADR 0051, eval/reports/documents-v1.md)
cargo run -p inkcommons-eval -- page-score data/generated/documents-v1 valid --out valid.json   # page analysis on documents (test: --allow-test --milestone ID --readings eval/readings/synthetic-documents.tsv)
julia --project=ml ml/scripts/teacher_filter.jl filter CORPUS valid m29.jsonl teacher.jsonl OUT   # teacher filter of documents lines, train and valid only (ADR 0051; readers: read-m29, teacher; job: scripts/teacher-filter/filter-job.sh)
julia --project=ml ml/scripts/dataset_hub.jl pack CORPUS FILTER_DIR OUT && julia --project=ml ml/scripts/dataset_hub.jl verify OUT   # Hub dataset layout, card and datasheet, hashes checked (ADR 0054; upload only after the maintainer's go)
cargo run -p inkcommons-fixtures   # regenerate eval/fixtures/
cargo run -p inkcommons-synth --bin inksynth -- population-profile --corpus C1 --corpus C2 --model DIR --out FILE   # PluColl training population for the style sampler (docs/data/style-sampler.md)
cargo run -p inkcommons-synth --bin inksynth -- style-diversity --config A.toml --config B.toml --out FILE.json   # diversity of sampled writers (docs/data/style-sampler.md)
cargo run -p inkcommons-inbox -- ingest a.zip      # check, classify and file capture ZIPs (docs/data/ingest.md)
cargo build -p inkcommons-recognizer -p inkcommons-inkml --target wasm32-unknown-unknown
```

Stable Rust with the `wasm32-unknown-unknown` target (`rustup target add wasm32-unknown-unknown`) and Julia 1.10 or newer are required.

## Definition of done

- The deliverable and acceptance criteria of the task are met.
- Tests cover new behaviour. `./scripts/check.sh` passes.
- Documentation and, if relevant, schemas and examples are updated.
- New datasets, models and external services have licence and privacy notes.
- The pull request description explains what changed, how it was checked and what remains.

## Useful context

- InkML: [W3C Recommendation](https://www.w3.org/TR/InkML/).
- InkCommons Cursive documentation: `docs/opentype.md`, `docs/icgs.md` and `docs/fonts.md` in the engine repository, and its Rust function `layout_french_hand`, which returns pen points with letter indices.
- InkML handling in editors: `src/editor/core/format.ts` in `inkcommons-core`.
- `crates/fixtures/src/main.rs` shows how to turn engine output into InkML.
