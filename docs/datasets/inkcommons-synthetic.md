# Dataset card for InkCommons synthetic ink v1

The local generator produces labelled, single-line online handwriting for
French and English. The [dataset register](../../data/datasets.toml) lists
`inkcommons-synthetic` as **reviewing**. Only a maintainer can approve it.
Generation checks use synthetic examples. Wait for approval before training,
evaluation or publication. There is no published release or fixed benchmark yet.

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

- [InkCommons Cursive](https://github.com/InkCommons/inkcommons-cursive/tree/9bc97a189994a275aac14e375d14781eeaebfa84)
  supplies the letter forms, trajectories and InkML exporter under
  [MIT](https://github.com/InkCommons/inkcommons-cursive/blob/9bc97a189994a275aac14e375d14781eeaebfa84/LICENSE).
- The [original prompts](../../data/texts.toml) are part of this project under
  [MIT](../../LICENSE). Each language has 128 words and 48 short lines in
  Latin script, including punctuation, digits and accented French letters.
  The lists are curated examples with no third-party text corpus.
- Both licences were checked on 2026-12-17. The default inputs allow training
  and redistribution of derived samples, including commercial use, with the
  MIT notices retained. [Project policy](../data-policy.md) specifies MIT for
  synthetic ink. Keep the output `LICENSE` with copies. For other inputs,
  verify the source terms, record the grant, date and URLs, and supply any
  additional notices. The validator checks declarations. A reviewer must
  verify ownership and permission.

## Generation and splits

The [default config](../../data/synth/default.toml) documents all distributions.
The generator shuffles the ten engine hands in ABI order with fastrand 2.5.0
and split seed 1729. The first eight train, the ninth validates and the last
tests. The split seed stays fixed when changing generation seeds. A writer
key combines the preset and a parameter seed. Every writer, language and
augmentation of a base hand stays in the same split.

| Split | Base hands | Writers | Samples per language | Distinct prompts per language |
| --- | --- | ---: | ---: | ---: |
| train | everyday, ronde, manuscript, ecole, anglaise-1900, traditionnelle, eduscol-2013-a, eduscol-2013-b | 64 | 4,000 | 96 words, 32 lines |
| valid | anglaise | 8 | 500 | 16 words, 8 lines |
| test | connected | 8 | 500 | 16 words, 8 lines |

Each shuffled block of 20 visits every hand in both languages once.
Within a hand the generator chooses among eight parameter seeds, draws a
word with probability 0.6 or a line otherwise, and samples the corresponding
pool with replacement. Strictly normalised prompts are disjoint across
splits. Words can recur within lines. Freeze the manifest and test indexes
for each version, check hand overlap before training and keep test
transcripts out of training and tuning. See [evaluation](../evaluation.md).

## Files and labels

- `manifest.json` records the generator version, engine revision, SHA-256
  hashes of the input files, effective settings, sources, hand partition
  and actual counts. Keep the matching source revision and Cargo.lock.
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

## Limitations

This small vocabulary repeats frequently. Both languages use the same
French hand presets. Timing, pressure and noise are simulated. A single
held-out hand per evaluation split cannot represent human writer diversity.
Report results separately by language and unit.
