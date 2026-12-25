# #388 phase 1 · Synthetic documents corpus documents-v1

[ADR 0051](../../docs/adr/0051-synthetic-documents-with-a-teacher.md) · [ADR 0054](../../docs/adr/0054-synthetic-documents-corpus.md) · [Issue #388](https://github.com/InkCommons/inkcommons-recognition/issues/388) · 2026-12-25

**All of this corpus is synthetic.** The ink is drawn by the MIT Cursive
engine. Some writers are drawn from a population file of statistics pooled
over PluColl training writers. No real handwriting, no capture and no
held-out text was read. Scores on this corpus say nothing about real pages.

Phase 2 grew train to 3,600 documents for M2.13, with valid and test
unchanged. See the [filter report](documents-v1-filter.md).

The corpus is new and versioned. pages-v1 (#321) and its frozen test split
are unchanged. The teacher filter of phase 2 reads only train and valid.

## Command

```sh
cargo run --release -p inkcommons-synth --bin inksynth -- documents \
  --out data/generated/documents-v1 \
  --population data/generated/m212/plucoll-train.json \
  --render train,valid --source-commit <commit of this repository>
```

- **Defaults:** seed 388, 600 train, 60 valid and 200 test documents.
- **Population:** `--population` takes a pooled, publishable population
  file (`inksynth population-profile`, [style sampler](../../docs/data/style-sampler.md)).
  It needs at least three groups.
- **Page layout:** `--page-layout` takes a publishable population style
  profile. Without it, the built-in synthetic layout is used.
- **Rendering:** `--render` writes, for the listed splits, a grey page
  image and one image and one InkML file per text line.
- **Threads:** `--jobs N` sets the number of threads. The files do not
  depend on it.
- **Determinism:** two runs (8 and 3 threads) gave byte-identical
  directories.

The directory holds `manifest.json`, `LICENSE` and, for each split,
`index.jsonl`, `<id>.inkml` and `<id>.truth.json`, plus `images/` for the
rendered splits. Every index row records the SHA-256 of its files.

The manifest records:

- the generator version and the source commit;
- the engine commit;
- the seed, counts, strata and split rule;
- the SHA-256 of the texts and of the maths configuration;
- the held-out formula filter;
- the population file's SHA-256, privacy and provenance (PluColl
  `train/en` index and manifest hashes, licence);
- the page layout and its hash;
- the realism ranges.

## Content

Each document has one writer, one language, one ruling and one template.

**Blocks:**

- headings, paragraphs and lists, from the `inkcommons-fr` and
  `inkcommons-en` sources of [`data/texts.toml`](../../data/texts.toml);
- inline and displayed formulas, from the `inksynth-math-1` grammar with
  its held-out filter;
- braced systems of 2–3 linear equations, also checked against the
  held-out formulas;
- tables with drawn rules;
- diagrams;
- margin notes, with an arrow in 60 % of cases;
- underlines and crossings-out.

**Realism knobs**, drawn for each document and recorded in its truth:

- slope;
- slant drift per row;
- pen pressure factor;
- sampling rate (60–240 Hz);
- the line layout of graphometry (`write_page` style): spacing, margin
  drift, baseline bow, word offsets, and size drift along the line and
  down the page.

**Truth** (`DocumentTruth` version 1, [`document_corpus.rs`](../../crates/eval/src/document_corpus.rs)):

- regions;
- lines with their words, role and region;
- formulas with their LaTeX and kind;
- drawings with their kind and targets;
- delayed marks and their host;
- class, kind and written text for every stroke;
- the reading of each line without its crossed-out words.

It projects onto the `PageTruth` version 1 of #321, so `inkrec page-score`
reads it.

| | train | valid | test |
| --- | ---: | ---: | ---: |
| Documents | 600 | 60 | 200 |
| Population writers / engine hands | 309 / 291 | 31 / 29 | 99 / 101 |
| Strokes | 64,119 | 6,137 | 18,694 |
| Text lines | 3,522 | 450 | 1,524 |
| Formulas (inline / display / system) | 278 / 200 / 200 | 36 / 30 / 30 | 109 / 100 / 100 |
| Tables / diagrams / margin notes | 100 / 100 / 300 | 30 / 0 / 30 | 100 / 100 / 100 |
| Crossings-out / underlines / arrows | 206 / 383 / 186 | 16 / 51 / 19 | 61 / 152 / 60 |
| Delayed marks | 8,964 | 799 | 2,917 |

Line roles of the rendered splits:

| Split | heading | paragraph | list item | table cell | margin note | with a crossing-out |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| train | 500 | 1,200 | 900 | 622 | 300 | 206 |
| valid | 60 | 120 | 60 | 180 | 30 | 16 |

Each split is half French and half English. Its rulings are spread evenly
over plain, college-ruled, Seyès and small squares.

## Splits

The three splits share no writer, template, seed or text line:

| | train | valid | test |
| --- | --- | --- | --- |
| Engine hands | ecole, traditionnelle, manuscript, everyday, anglaise | connected, eduscol-2013-a | ronde, anglaise-1900, eduscol-2013-b |
| Population groups (of G) | all but the last two | G−2 | G−1 (the last) |
| Templates | notes, exercise sheet, summary, lab notes, derivation, mind map | lesson plan, memo | worked example, report page |
| Text lines | register training lines without held-out prompt texts | register validation lines | register test lines |
| Seeds | seed × 3,000,000 + index | + 1,000,000 | + 2,000,000 |

- **Test hands:** they are those of pages-v1, and a test asserts it.
- **Population groups:** the PluColl population file has 3 groups of 11
  writers, so train uses group 0, valid group 1 and test group 2.
- **Population writers:** they start from the traditionnelle hand. They
  make up half of the documents of each split.

**Fixed test split.** documents-v1 has test index SHA-256
`f6458ed0fc8205ac8f37d80c8309627429579111d94f3f3e063a146acf276901`. It holds
for the default seed and counts, this population file
(`e2f169f3…f85f`), engine commit `a250a51c…a1aa97` and generator version 1.

- It is read once per milestone, with `inkrec page-score … test
  --allow-test --milestone ID --readings eval/readings/synthetic-documents.tsv`.
  The counter is still empty.
- The teacher filter never reads it.
- `scripts/check.sh` checks that `page-score` refuses it without a reading.

## Rule-based page analysis on valid

`inkrec page-score data/generated/documents-v1 valid`, for the current
page analyser, gives a reference point only:

| Split | Pages | Text F1 | Drawing F1 | Maths F1 | Macro-F1 | Line F1 exact/IoU | Word F1 exact/IoU |
| --- | ---: | ---: | ---: | ---: | ---: | --- | --- |
| valid | 60 | 0.915 | 0.819 | 0.867 | 0.867 | 0.331/0.756 | 0.527/0.717 |
| train | 600 | 0.913 | 0.746 | 0.836 | 0.832 | | |

Documents mix more content than pages-v1 (tables, margin notes, systems).
Line grouping is the weakest part (exact line F1 0.33).

## Cost

On GEEKR9, in the shared InkCommons slice (8 threads, nice 19), the whole
corpus with train and valid rendered took **4.2 s** with a peak of
**346 MB**. It holds 10,329 files and 188 MB: 153 MB for train
(103 MB of images), 15 MB for valid and 21 MB for test.

## Known limits

- **Text:** paragraphs are lines drawn independently from the register,
  not running prose. Headings and cells are short word sequences of the
  register.
- **Formulas:** they are true statements of the grammar. Systems are
  random linear systems, not worked solutions.
- **Writers:** the population writers come from English PluColl writers
  and write French text too. The engine hands are school models.
- **Size:** documents are short (about 6 text lines and 2 formulas).
  Counts scale linearly at about 5 ms per document.
- **No real ink:** a model trained on this corpus must still be selected
  and tested on real ink.
