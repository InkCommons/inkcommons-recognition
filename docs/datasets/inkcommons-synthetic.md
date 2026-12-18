# Dataset card for InkCommons synthetic ink v1

The local generator produces labelled, single-line online handwriting for
French and English. The [dataset register](../../data/datasets.toml) lists
`inkcommons-synthetic` as **approved** as of 2026-12-17. Check the register
before use and retain the licence evidence for the selected prompts.
For paired line and page PNGs, see the [synthetic image card](inkcommons-synthetic-images.md).
For handwritten maths pages, see the [synthetic maths card](inkcommons-synthetic-math.md).

## Reproduce a run

From the repository root, choose a new directory under `data/generated/`.

```sh
cargo run --locked -p inkcommons-eval -- check-texts data/texts.toml
cargo run --locked --release -p inkcommons-synth -- \
  --config data/synth/default.toml --texts data/texts.toml \
  --seed 42 --out data/generated/demo --limit 20
```

Omit `--limit` for all 10,000 samples. A limit takes a prefix. The binary
embeds the default config and text lists, so both file flags are optional.
`--seed` overrides the config's generation seed. For tests, replace
`--texts FILE` with `--tiny` to use only the first word and first line in
each language and split. No network service, real ink, personal data or
human participants are involved. Consent does not apply.

## Sources and permissions

- [InkCommons Cursive](https://github.com/InkCommons/inkcommons-cursive/tree/a178fd6cf1e1bf6c9bcb647d54e8cef161bbca75)
  supplies the letter forms, trajectories and InkML exporter under
  [MIT](https://github.com/InkCommons/inkcommons-cursive/blob/a178fd6cf1e1bf6c9bcb647d54e8cef161bbca75/LICENSE).
- The [original prompts and recipe](../../data/synth/recipe.toml) are part of
  this project under [MIT](../../LICENSE). They supply the tiny lists and
  ensure coverage of rare letters, digits and punctuation.
- French prose comes from Victor Hugo's *Les Misérables*, volumes
  [I](https://www.gutenberg.org/ebooks/17489),
  [II](https://www.gutenberg.org/ebooks/17493),
  [III](https://www.gutenberg.org/ebooks/17494),
  [IV](https://www.gutenberg.org/ebooks/17518) and
  [V](https://www.gutenberg.org/ebooks/17519).
- English prose comes from Charles Dickens's
  [David Copperfield](https://www.gutenberg.org/ebooks/766) and
  [Bleak House](https://www.gutenberg.org/ebooks/1023), George Eliot's
  [Middlemarch](https://www.gutenberg.org/ebooks/145) and William Makepeace
  Thackeray's [Vanity Fair](https://www.gutenberg.org/ebooks/599).

Checked on 2026-12-17. Each linked catalogue entry lists the work as public
domain in the USA. The authors died between 1863 and 1885, beyond the usual
[EU term for literary works](https://eur-lex.europa.eu/legal-content/EN/TXT/?uri=CELEX:32006L0116)
of life plus 70 years. Check local rights before downloading or distributing.
The [reuse terms, sections 1.C–1.E](https://www.gutenberg.org/policy/license.html)
and [permissions guide](https://www.gutenberg.org/policy/permission.html)
allow commercial derivatives of unrestricted text with branding removed.
Use only the original prose. The selected ranges exclude ebook wrappers,
credits and modern editorial notes. Keep the catalogue links as provenance.
Do not redistribute the downloads or imply endorsement.

These inputs permit training and redistribution of derived samples where
the works are public domain. [Project policy](../data-policy.md) specifies
MIT for synthetic ink. Retain the output `LICENSE`. A reviewer must check
permissions for new sources before use. The validator checks declarations.

## Rebuild the prompt lists

The [register](../../data/texts.toml) and [four prompt lists](../../data/texts/)
are checked in for offline generation. Each language has 20,000 distinct
words and 2,000 short lines. Each file contains one NFC UTF-8 prompt per
line with a final LF. Entries are in train, validation and test order.
The register records each file's relative path, SHA-256 and three split
counts. Both `inkrec check-texts` and `inksynth --texts` resolve paths
relative to the register and verify the bytes, format and split counts.
Keep the register and its adjacent `texts/` directory together.

The register header records the builder version, recipe and configuration
hashes and list parameters. Each book entry records the edition URL, rights
evidence, SHA-256, encoding and inclusive, one-based range of lines. The raw
files and generated handwriting stay out of git.

To reproduce the register, fetch the nine individual files from the
[Waterloo mirror](https://mirror.csclub.uwaterloo.ca/gutenberg/) into
`data/raw/`. Only this optional step contacts a server. It sends no ink.
Use the locked Rust dependencies and a fresh output directory. The builder
writes and checks the four lists before writing the register.

```sh
mkdir -p data/raw data/generated
awk -F'"' '$1 == "url = " && index($2, "https://mirror.csclub.uwaterloo.ca/") == 1 {print $2}' data/synth/recipe.toml |
  while read -r url; do
    curl -fsSL "$url" -o "data/raw/${url##*/}" || exit 1
  done
cargo run --locked -p inkcommons-synth -- build-texts \
  --raw data/raw --recipe data/synth/recipe.toml \
  --config data/synth/default.toml --out data/generated/rebuild/texts.toml
cargo run --locked -p inkcommons-eval -- check-texts data/generated/rebuild/texts.toml
cmp data/generated/rebuild/texts.toml data/texts.toml
diff -r data/generated/rebuild/texts data/texts
```

The builder rejects changed input bytes before extraction. If a mirror
updates a file, review that edition's rights, hash and boundaries together.
Edit the recipe and rebuild into a fresh path. Preserve the register and lists used
for each experiment, since changes to the prompt pools can change splits.

The builder joins wrapped paragraphs, normalises Unicode and apostrophes,
and restores common French œ spellings in the Latin-1 text. It counts words
of up to 24 characters including internal hyphens and apostrophes, folding case
except for English I and its contractions. It ranks by descending frequency
and breaks ties with a seeded shuffle. It shuffles distinct sentence
candidates of 3–9 words and 8–42 characters separately. Both shuffles use
fastrand with the list seed in `[prompts]`. Curated prompts stay first.
The builder skips duplicates across languages and splits after normalisation
and lowercasing, processing French first. In each block of ten additions
the ninth goes to validation and the tenth to test until their quotas fill.
The remaining prompts go to training.

The training pools cover all held-out characters. Counting case, space and
punctuation, French has 108 distinct characters and English has 73. Both
include A–Z, a–z, digits 0–9, apostrophes and hyphens. French also includes
`àâäçéèêëîïôöùûüÿæœ` and their capitals. A sampled run can omit rare forms.

## Generation and splits

The [default config](../../data/synth/default.toml) documents all distributions.
The generator shuffles the ten engine hands in ABI order with fastrand 2.5.0
and split seed 1729. The first eight train, the ninth validates and the last
tests. The split seed stays fixed when changing generation seeds. A writer
key combines the preset and a parameter seed. Every writer, language and
augmentation of a base hand stays in the same split.

| Split | Base hands | Writers | Samples per language | Distinct prompts per language |
| --- | --- | ---: | ---: | ---: |
| train | everyday, ronde, manuscript, ecole, anglaise-1900, traditionnelle, eduscol-2013-a, eduscol-2013-b | 64 | 4,000 | 16,000 words, 1,600 lines |
| valid | anglaise | 8 | 500 | 2,000 words, 200 lines |
| test | connected | 8 | 500 | 2,000 words, 200 lines |

Each shuffled block of 20 visits every hand in both languages once.
Within a hand the generator chooses among eight parameter seeds, draws a
word with probability 0.6 or a line otherwise, and samples the corresponding
pool uniformly with replacement. Frequency affects list selection only.
Strictly normalised prompts are disjoint across splits. Words can recur
within lines. Freeze the manifest and test indexes
for each version, check hand overlap before training and keep test
transcripts out of training and tuning. See [evaluation](../evaluation.md).

## Files and labels

- `manifest.json` records the generator version, engine revision, SHA-256
  hashes of the input files, effective settings, sources, hand partition
  and actual counts. The `books` array lists the input editions for the
  prompt pools and is empty for `--tiny`. Keep the matching source revision
  and Cargo.lock.
  Byte reproducibility is tested with the same build and inputs. Floating
  point results may vary across platforms. The output directory must be new.
  Discard an interrupted run if its manifest is missing or incomplete.
- Each `<split>/<language>/index.jsonl` lists the sample ID, root-relative
  path, writer key, base hand, unit and reference version. Each numbered
  shard directory holds up to 250 InkML files by default.
- Each [InkML profile v1](../spec/inkml-profile.md) contains exact truth,
  per-character ranges, language, hand and layout seed. Parse `source` as
  JSON for the text source, writer settings, augmentation seed and parameters.
  Use unsigned 64-bit precision for seeds. Spaces have no strokes.
- X and Y use scaled x-height units with Y down. T is synthetic elapsed
  time in milliseconds and F is synthetic pressure in [0, 1]. There is no
  capture device. The time warp is monotonic. Linear interpolation targets
  75–180 Hz within each same-character stroke segment. Endpoint retention
  and random interior drops make intervals irregular. Rotation, shear, scale
  and spatial noise act on the resulting points. The engine builds spans
  from the final labels, retaining delayed marks and pen lifts.

## Tablet simulation for isolated words

[M2.4b](../../eval/reports/m2.4b-gap.md) uses the optional
[tablet config](../../data/synth/tablet.toml). It samples only words, with
32 writer seeds per base hand. The manifest stores the effective bounds and
probabilities in `config.tablet`. Omitting the section preserves the original
generator and RNG sequence.

- A separate RNG seeded with the bitwise complement of the writer seed
  chooses whether to lift before rounds, whether to write marks immediately,
  and a horizontal stretch. The engine resolves the resulting stroke order.
- After drawing the ordinary augmentation parameters, the augmentation RNG
  draws a displacement amplitude and two phases for a smooth sinusoidal
  deformation in engine coordinates. The same field applies to all strokes
  in a sample. The provenance JSON records the width, amplitude and engine
  switches under `tablet`. The augmentation seed reproduces phases and gaps.
- Warp and interpolate as above, retaining run endpoints. The tablet clock
  then assigns one tick per contact step and rounds each independently
  sampled hover interval to the nearest tick (minimum one). This profile
  uses 100 Hz and disables interior drops. The synthetic dynamics determine
  sample density. A real device need not keep every letter endpoint.

## Limitations

The lists reflect nineteenth-century fiction. They include proper names,
historical spelling, dialect, potentially offensive language and some
sentence fragments. They do not estimate modern everyday usage. Both
languages use the same French hand presets. Timing, pressure and noise
are simulated. A single
held-out hand per evaluation split cannot represent human writer diversity.
Report results separately by language and unit.
