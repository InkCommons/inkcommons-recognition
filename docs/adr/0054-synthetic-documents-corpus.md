# 0054 · A self-contained synthetic documents corpus, published as a dataset

- Status: accepted (2026-12-25, maintainer decision)
- Date: 2026-12-25
- Task: [#388](https://github.com/InkCommons/inkcommons-recognition/issues/388) phases 1 and 2 ([ADR 0051](0051-synthetic-documents-with-a-teacher.md))

## Context

[ADR 0051](0051-synthetic-documents-with-a-teacher.md) makes the generator
the oracle of a synthetic documents corpus and adds a teacher as a filter.
Phase 1 of #388 writes that corpus (`inksynth documents`,
[report](../../eval/reports/documents-v1.md)). Phase 2 filters its lines.

On 2026-12-25 the maintainer said the synthetic documents could live in a
separate repository, and then chose where and when:

- the generator stays in this repository: it shares the Cursive engine,
  graphometry and the page truth format of #321;
- the corpus goes to a Hugging Face **dataset** repository of the
  InkCommons organisation;
- it is published after phase 2, filtered and with its datasheet. Before
  any upload, the datasheet, the repository name, the file layout and the
  licence card go to the maintainer, and nothing is created or uploaded
  before the maintainer's go.

## Decision

- **Generator here, corpus elsewhere.** `crates/synth/src/documents.rs`
  draws the documents, `crates/eval/src/document_corpus.rs` holds their
  truth format (`DocumentTruth` version 1, which projects onto the
  `PageTruth` version 1 of #321), and the teacher filter is a Julia client
  in `ml/`. Generated files stay out of git under `data/generated/`.
- **One self-contained directory per version** (`documents-v1`,
  `documents-v2`, …). Each holds:
  - the data and truth;
  - `manifest.json`, with the generator and engine commits, the seed,
    counts and split rule, and the SHA-256 of every input: texts, maths
    configuration, population file and its provenance, page layout;
  - the filtered manifest (phase 2);
  - the test split hash and the rule of the readings counter;
  - a datasheet and REUSE-style licence information.

  A version is reproducible from its manifest alone: the same generator
  commit with the same inputs writes byte-identical files.
- **The test split** of each version is fixed by its `index_sha256` and
  read once per milestone through `eval/readings/synthetic-documents.tsv`,
  as for pages-v1. The teacher filter never reads it.
- **The test split is published too** (maintainer decision, 2026-12-25).
  The card and the datasheet label it "frozen benchmark, do not train on
  it", with its SHA-256. InkCommons training excludes it by that hash and
  by the held-out text filters.
- **A split may grow without a new version.** Document seeds depend only
  on the split and the index. A larger train count therefore adds
  documents after the existing ones and leaves valid and test
  byte-identical. The manifest records the counts.
- **Publication goes through one checked step.** A recognition command
  packs a version for the Hub: sharded files, one config per unit
  (documents, pages, lines) with the splits as Hub splits, and a dataset
  card generated from the manifest. It verifies every file against the
  manifest hashes. The `hf` CLI is called only through that step, and
  only after the maintainer's go.
- **Licence (proposed in the datasheet, for the maintainer at upload).** The data could be CC BY 4.0.
  The ink comes from the MIT Cursive engine. The text lines come from the
  MIT `inkcommons-fr` and `inkcommons-en` sources, which are compiled from
  public-domain books. The population writers come from statistics pooled
  over PluColl training writers (CC BY 4.0), so attribution to PluColl is
  given. The generator code stays MIT.

## Consequences

- The corpus can move to its host without code from this repository, and
  its users can check every file.
- A change to the documents needs a new generator version and a new
  corpus version. The old test split stays readable under its own hash.
- The upload itself, the repository name and the licence card wait for
  the maintainer's go on the datasheet. This ADR creates no repository and
  uploads nothing.
