# Import online handwriting with inkcorpus

`inkcorpus` is a local Rust converter for M1.3. It reads unpacked files and
writes [InkML profile v1](../spec/inkml-profile.md) and an index for each
observed split and language. It never downloads data. Development and tests
use only [invented MIT fixtures](../../crates/corpora/tests/data/README.md).

## Try the fixtures

Run from the checkout root and choose fresh output directories.

```sh
cargo run --locked -p inkcommons-corpora -- convert --format unipen \
  --input crates/corpora/tests/data/unipen --dataset fixture-unipen \
  --out data/generated/demo-unipen --test-fixtures
cargo run --locked -p inkcommons-corpora -- convert --format iam-ondb \
  --input crates/corpora/tests/data/iam-ondb --dataset fixture-iam-ondb \
  --out data/generated/demo-iam --test-fixtures --official-splits
```

The test switch requires the matching fixture ID and directory. It reads
only the synthetic files embedded at build time. An arbitrary directory
or a registered dataset ID cannot use the exception.

## Approval and local storage

PluColl was approved on 2026-12-17. Follow the
[data policy](../data-policy.md) before obtaining any files. The normal
command, for use only after maintainer approval, is

```text
inkcorpus convert --format unipen|iam-ondb --input data/raw/<id> \
  --dataset <id> --out data/generated/<id> [--official-splits] \
  [--language TAG] [--y-axis up|down]
```

On each invocation the binary reads the build checkout's
[dataset register](../../data/datasets.toml) and runs the same checks as
`inkrec check-datasets`. It requires an exact approved ID and matching format
before walking the input or creating output. The supported pairs are
`unipen` or `plucoll` with `--format unipen`, and `iam-ondb` with
`--format iam-ondb`. Keep the checkout current. The operator must verify
that the files belong to that release and comply with its purpose,
attribution and redistribution terms. Conversion grants no new rights.

Use an isolated UTF-8 input tree without symlinks. Keep inputs, outputs,
writer mappings and logs private under ignored paths. Hashing writer IDs
is pseudonymisation only. Small ID spaces are easy to guess, and the ink
and labels themselves can identify people. Never commit or publish them.

## UNIPEN 1.0

Based on Isabelle Guyon's [UNIPEN 1.0 format definition](https://github.com/GrHound/UnipenTools2023/blob/main/unipen.def),
consulted 2026-12-17, especially the keyword definitions and the
component and point ranges in the glossary.

- Each `.dat` in the input tree starts a recording. Put shared headers in
  `.inc` files. An `.INCLUDE` is resolved beside the referring file, then
  from the input root, then by unique `.inc` basename. Nested includes fail.
- Each `.WRITER_ID` applies to subsequent components. A contributor code,
  path or set name cannot substitute for a writer. `.START_SET` resets
  component numbering and the sampling clock. Header settings persist.
- `.COORD` specifies the column order. X and Y are required. T is in ms.
  Without T, `.POINTS_PER_SECOND` must be positive. The inferred clock
  counts all recorded points including hover and adds `.DT` gaps in ms.
  P becomes F in the original pressure units. Z is altitude. Other numeric
  columns are checked and their names recorded, but only X/Y/T/F are
  projected. `.X_DIM` and `.Y_DIM` describe the device area in pixels.
- Each labelled `.SEGMENT` yields one sample with the lowercased segment
  type as its unit. Quoted labels support spaces and escaped quotes,
  backslashes, tabs and newlines. Unlabelled hierarchy entries provide
  boundaries. A set of pen strokes without any labels fails.
  For example, `WORD 0:2-1,3 OK "ink"` selects component 0 from point 2
  and all of components 1 and 3. Indices start at zero and include both
  ends. Both nonempty `.PEN_DOWN` and `.PEN_UP` streams count. Only contact
  points become traces. A bare lift has no ordinal. For `?` delineation,
  place the segment before its ink and the next segment of the same type
  immediately after it, or end the set. Use explicit ranges otherwise.
- Different hierarchy levels can share ink. Evaluate one unit at a time
  and check overlap across releases, especially UNIPEN and PluColl.
  `--language` supplies a BCP 47 fallback (default `und`). A local
  `.LANGUAGE` extension can specify a verified tag for subsequent ink.
  No language is inferred from a label or contributor.

### PluColl NLUK-210

For the [frozen M2.4 experiment](../../eval/reports/m2.4-plucoll.md), extract
the `.dat` files from the approved word archive into a private directory,
preserving the top-level archive directory. Pass its **parent** as `--input`
and add `--plucoll-nluk` to `convert --dataset plucoll --format unipen`.
This opt-in protocol pins the numbered-session fingerprint and the ordered
Appendix A prompt digest. It checks writer IDs, capture settings and word
boundaries, skips the overlapping CHAR hierarchy and excludes incomplete
sessions and the original within-writer test repetitions. Leave the input
tree unchanged. A new inventory or linked identity mapping requires a new
benchmark version.

The same word list serves both languages. Here `en` and `nl` denote
evaluation views of separate recordings. Neither identifies a writer's
language. The standard writer split is crossed with a fixed prompt split
so adaptation cannot see the validation or test spellings.

#### Sessions view (M2.11)

NLUK v1 uses only the first complete session of each writer. Each writer
recorded about five sessions. `--plucoll-nluk-sessions`, with the same
input and dataset, writes a **separate corpus** (for example
`data/generated/plucoll-sessions`) from the other complete sessions, in
numbered order:

- `train/en`: the 33 training writers, their 70 training spellings;
- `valid/en`: the 7 validation writers, their 35 validation spellings.
  This is the never-read dev of [M2.11](../../eval/thresholds/m2.11-plucoll.toml).

The 3 test writers are skipped before their files are parsed, so the view
has no `test` split. Writers, spellings and licence are those of NLUK v1:
PluColl, L. Schomaker et al., NICI/HP 1994, Zenodo 7894283, CC BY 4.0,
approved 2026-12-17. Changes: selection, pseudonymisation, InkML
conversion and reconstructed timing, as for NLUK v1. The NLUK v1 corpus is
unchanged: its InkML files and indexes reconvert byte for byte.

- Session 1 is hashed, not emitted, so no word of the view repeats a v1
  trajectory.
- A later word whose trajectory was already seen is dropped. The release
  repeats some recordings: one validation session is a full repeat and is
  dropped, and one training word is a repeat.
- A later session whose word blocks do not match the list is skipped
  whole: one training session.
- The manifest's `protocol` records sessions, words, skipped sessions and
  dropped repeats per split.

Result on the frozen inventory: 9,099 training words (130 sessions) and
875 validation words (25 sessions). Manifest SHA-256 `f4b8a769…` (it
includes the register hash, so it changes when `data/datasets.toml`
changes). Index SHA-256 values: `train/en` `54643f60…`, `valid/en`
`55c0dc36…`.

#### M2.12 views

M2.11 read the sessions view's `valid/en` for selection and the NLUK v1
test once. `--plucoll-nluk-m212`, with the same input and dataset, writes
a **separate corpus** (for example `data/generated/plucoll-m212`) with two
views that no experiment has scored:

- `valid/en`: the 7 validation writers, their 70 **training** spellings,
  sessions 1 to 5. Earlier views only used their validation spellings.
  This is the selection view of M2.12.
- `test/en`: the 3 test writers, their 105 test spellings, sessions 3 to
  5. NLUK v1 used session 1 (`en`) and session 2 (`nl`). This is the
  fresh test view of M2.12.

The training writers are skipped before their files are parsed. For the
test writers, sessions 1 and 2 are hashed, not emitted. The prompt split,
writer split, licence and changes are those of NLUK v1. Every word is
hashed, also those of other spellings, and a later word whose trajectory
was already seen is dropped. All files are labelled `en`: the label names
the evaluation view, not the writer's language. The manifest's
`protocol.session_blocks` lists, per split and in emission order, each
emitted session with its number, first sample id and word count, so
readings can be grouped by session.

Result on the frozen inventory: 2,240 validation words (32 sessions; 70
repeated words dropped, one full repeat session) and 945 test words (9
sessions). Index SHA-256 values: `valid/en` `ae6996ef…`, `test/en`
`811a6aeb…`. The conversion is byte-for-byte reproducible.

#### M2.13 views

M2.12 read valid-cross for selection and test-late once.
`--plucoll-nluk-m213`, with the same input and dataset, writes a
**separate corpus** (for example `data/generated/plucoll-m213`) with two
views that no experiment has scored
([rule](../../eval/thresholds/m2.13-lines.toml)):

- `valid/en` (**valid-new**): the 7 validation writers, the 105 **test**
  spellings, sessions 1 to 5. These are unknown words of unknown writers,
  as in every test view. This is the selection view of M2.13.
- `test/en` (**test-cross**): the 3 test writers, the 70 training and 35
  validation spellings, sessions 1 to 5. Earlier test views only used
  their test spellings. This is the decision view of M2.13. It shares no
  spelling with valid-new.

Everything else is as in the M2.12 views: training writers skipped, the
NLUK v1 prompt and writer splits, repeats of any earlier recording
dropped, every file labelled `en`, and `protocol.session_blocks`. The
manifest also lists the training and validation spellings in
`protocol.strata`, so test-cross can be reported in two strata (known and
unknown words).

Result on the frozen inventory: 3,360 validation words (32 sessions; 105
repeated words dropped, one full repeat session) and 1,575 test words (15
sessions). Index SHA-256 values: `valid/en` `6c85f157…`, `test/en`
`3754c992…`. The conversion is byte-for-byte reproducible, and the M2.12
views keep their index hashes. Convert the test view only on the
maintainer's machine; it never goes to a training host.

## IAM-OnDB

The [data layout](https://fki.tic.heia-fr.ch/DBs/iamOnDB/data.html),
[XML DTD](https://fki.tic.heia-fr.ch/static/iamondb/xmlformat.html) and
[transcription and task description](https://fki.tic.heia-fr.ch/databases/download-the-iam-on-line-handwriting-database)
were consulted 2026-12-17.

- Supply segmented lines under `lineStrokes/`, named `FORM-NN.xml`.
  Subdirectories are allowed. Each line contains one `StrokeSet`, with
  ordered `Stroke` children and `Point` elements carrying x, y and time.
  The loader treats time as seconds, subtracts the first point's time
  before scaling to ms, and retains gaps between strokes. An optional
  `pressure` attribute is supported as an extension. English is the default.
- Put `forms.txt` at the root with one form ID and writer ID per row.
  Under `ascii/`, each `FORM.txt` supplies one label per line after
  `CSR:` and any blank separator lines. The first is `FORM-01`.
  Internal blank lines fail to avoid shifting labels. Text spacing is preserved.
- Alternatively, XML under `original/` or in the line files can supply
  `Form` attributes `id` and `writerID` and `TextLine` attributes `id`
  and `text`. IDs must match exactly. Conflicting metadata, duplicate
  lines, missing writers or missing labels abort the import. Full forms
  supply metadata only. The loader never guesses stroke boundaries for lines.

## Detexify (isolated maths symbols)

`detexify-data` was approved on 2026-12-18 under the ODbL 1.0. The
[repository README](https://github.com/kirel/detexify-data) links a Google
Drive folder with `detexify.sql.gz`, a PostgreSQL 9.5 dump, `symbols.json`
and `README.txt`, consulted 2026-12-18. Put the folder in
`data/raw/detexify-data/` and decompress the dump there, because `inkcorpus`
does not extract archives:

```text
gunzip -k data/raw/detexify-data/detexify.sql.gz
inkcorpus convert --format detexify --input data/raw/detexify-data \
  --dataset detexify-data --out data/generated/detexify-v1
cargo run -p inkcommons-corpora -- convert --format detexify \
  --input crates/corpora/tests/data/detexify --dataset fixture-detexify \
  --out data/generated/demo-detexify --test-fixtures
```

- The loader reads the `COPY samples (id, key, strokes)` block of the dump
  and undoes the COPY text escapes. `strokes` is JSON
  `[[[x, y, t], ...], ...]` with screen coordinates, positive Y down, and
  time in ms since the epoch. Time becomes relative to the first point and
  keeps any backwards steps (292 samples in the 2016 dump). There are no
  user IDs or user agents in this dump: only the row ID, the symbol key and
  the strokes are read.
- `key` is a Detexify symbol ID such as `latex2e-OT1-_alpha`. The fixed table
  `MAPPING` in `crates/corpora/src/detexify.rs` maps 46 IDs to 40 classes of
  [vocabulary v1](../spec/math-vocabulary.md). `symbols.json` must list each
  mapped ID with the expected command, otherwise conversion aborts. Variants
  are mapped by glyph: `\varepsilon` and `\varphi` are the shapes the engine
  draws for `\epsilon` and `\phi`, so the lunate ϵ and the closed ϕ are left
  out. `\leqslant` and `\geqslant` count as `\leq` and `\geq`, `\textless`
  and `\textgreater` as `<` and `>`, `\mid` and `\textbar` as `|`,
  `\rightarrow` as `\to` and `\prime` as `'`. `\surd` is left out because a
  radical needs a radicand in a label graph. Detexify has no digits and no
  Latin letters. The manifest counts unmapped IDs and empty samples.
- Each sample becomes one InkML file with the
  [`inkcommons-math` annotation](../spec/math-result.md): one region with
  every stroke, owned by one reference symbol, no relations. The writer
  stores the X, Y, T and F channels with three decimals for X, Y and F and
  one for time, and writes the absent pressure as 0, as for the synthetic
  maths corpus. Files and indexes follow the `inksynth math` layout
  (`SPLIT/00000/ID.inkml`, `SPLIT/index.jsonl` with `path`, `id`, `label`,
  `key`, `strokes` and `points`), so `inkrec math-symbols` reads both.
- There are no writer IDs, so the split cannot be writer-independent. Each
  sample is assigned by the hash of `1729:` and the SHA-256 of its stroke
  JSON text, as in the writer partition below, so identical ink always
  lands in the same split. A Detexify user may appear in all three splits.
- The output is a Derivative Database under the ODbL 1.0. The converter
  writes a `NOTICE` next to the manifest with the source, the licence and
  this conversion method. Keep it with any copy, and add the ODbL notice to
  the card of any model trained on it.

## Writer assignment

Follow the [evaluation protocol](../evaluation.md). Use `--official-splits`
for a verified writer-disjoint release. All imported samples need an assignment.
A writer in two splits aborts conversion. For IAM-OnDB place the official form
lists at the root, one ID per line. `trainset.txt` maps to train,
`testset_v.txt` and `testset_t.txt` to valid, and `testset_f.txt` to test.
Keep the two original validation lists for separate reporting. For UNIPEN
supply `splits.tsv` mapping each writer ID to train, valid or test.
Two-column mapping files use whitespace, no header, and allow `#` comment lines.

Otherwise each writer gets a fixed partition independent of sample order,
languages and sessions. The writer key is the lowercase hexadecimal SHA-256
of UTF-8 `dataset\0ID\0WRITER` with NUL separators. When identities are linked
across releases, supply a private `writer-keys.tsv` in each input root mapping
local IDs to consistent shared tokens. Mapped writers use the hash of
`linked\0TOKEN`. Hash `1729:KEY` with SHA-256 and take the first eight bytes
as a big-endian unsigned integer modulo ten. Values 0–7 give train, 8 valid
and 9 test. These are target proportions. A small corpus can have empty splits.
Compare the resulting writer maps across corpora before training. Keep any
unverified identity links outside fixed benchmarks.

## Output and assumptions to check after approval

Samples retain original X and Y without scaling or inversion. The source
annotation records the assumed positive Y direction, up for UNIPEN and down
for IAM-OnDB. Verify the device convention for each release and set
`--y-axis` accordingly. This flag changes metadata only. Before recognition,
account for the recognizer's downward Y convention and calibrate raw pressure
where needed. Time starts at zero per sample. Missing pressure stays absent.
There are no predicted readings or inferred character alignments.

Files follow `inksynth` layout. Each `SPLIT/LANGUAGE/index.jsonl` contains
global numeric IDs, relative paths such as `valid/en/00000/00000003.inkml`,
the same pseudonymous key in `writer` and `hand`, the unit and reference
version 1. Shards hold up to 250 samples. The v1 `manifest.json` records
the converter version, source, settings, counts, writer assignments and
a SHA-256 digest of the sorted JSON map of consumed relative file paths
to content hashes. Freeze the manifest and indexes together with their
inputs. The batch scorer accepts French and English synthetic word or line
groups, and the PluColl NLUK v1 word groups.

For each new approved corpus, verify writer
coverage and overlaps, coordinate conventions, time units, label encodings,
form-to-line numbering and official splits before freezing any benchmark.

## Volunteer maths captures (M8.14)

`--format math-capture` reads the ZIPs exported by the maths mode of the
website's capture page, or extracted ZIPs, for the register entry
`inkcommons-volunteer-math`. It keeps only sessions with the CC BY 4.0 licence
and evaluation ticked and formulas the writer confirmed, writes every formula
to `test` (rule `all-test-v1`) with a layout-only reference label graph, and
never copies credit names. Format, checks and scoring are in
[math-capture.md](../data/math-capture.md). Try the engine fixtures:

```sh
cargo run --locked -p inkcommons-corpora -- convert --format math-capture \
  --input crates/corpora/tests/data/math-capture --dataset fixture-math-capture \
  --out data/generated/demo-math-capture --test-fixtures
```
