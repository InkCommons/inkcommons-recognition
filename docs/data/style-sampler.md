# Varied synthetic writers (style sampler)

`inksynth` can draw a **fresh writer for every word or line** (for every page
with `inksynth images`), instead of a few writers per engine hand. Task
[M2.12](../../eval/thresholds/m2.12-styles.toml) uses it to test whether much
more varied synthetic handwriting makes real handwriting read better.

The sampler lives in [`crates/synth/src/style.rs`](../../crates/synth/src/style.rs).
A configuration turns it on with a `[style]` section. The four M2.12 pools
are in [`data/synth/m212/`](../../data/synth/m212/):

| File | Writers |
| --- | --- |
| `control.toml` | the current engine writers (no `[style]`): the m24c tablet settings, 80 % words and 20 % lines |
| `population.toml` | drawn from the PluColl training population (`source = "population"`) |
| `random.toml` | drawn from a wide random prior (`source = "random"`), documented in the file |
| `school.toml` | the five school hands, unstyled (`source = "school"`): the school-hand guard |

A `mixture` source draws each writer from the population with probability
`population_share`, otherwise from the prior.

## Guarantees

- **Deterministic.** A writer is a function of its seed only. Drawing it
  takes nothing from the corpus random stream. A styled pool and the control
  pool of the same seed therefore have the same text and unit for every
  sample id; only the writer differs.
- **Held-out texts stay out.** Styled pools go through the same prompt
  pools as every inksynth corpus. The held-out dev and test prompt texts are
  removed (#310, `held_out_removed` in the manifest), and the NLUK spellings
  are removed with `--exclude-nluk-tokens`.
- **Provenance.** Each sample records its writer's drawn parameters under
  `style` in the InkML source annotation. These are draws, never measured
  values. The manifest records the source and the SHA-256 of the population
  file.

## Random prior

`random.toml` documents every range. In short, each writer gets:

- a school hand (Ecole, Anglaise 1900, Traditionnelle, Eduscol 2013 A or B)
  and its forms: loops, eyelets, e, r, s and z forms, lead-ins, capitals;
- slant, width, ascender and descender stretch, letter and word spacing,
  baseline angle, speed, pauses, variation and six jitter channels;
- a connection level, print-like, mixed or cursive, and a connection rate
  for every letter pair around it. Print-like writers mostly use script
  forms and no loops;
- with a population file, a share of its letters in forms of the PluColl
  allograph bank.

## Population file (PluColl training writers)

```sh
inksynth population-profile \
  --corpus data/generated/plucoll --corpus data/generated/plucoll-sessions \
  --model <dir of the M2.9 preview> --created 2026-12 \
  --out data/generated/m212/plucoll-train.json
```

The command reads **only `train/en`** of each corpus: the 33 NLUK training
writers, CC BY 4.0, approved in `data/datasets.toml`. It never opens a
validation or test split.

1. **Alignment.** Each word is aligned to its text with the CTC model, or with
   the stroke-gap fallback.
2. **Per-writer profiles.** Each writer's profile is built in memory and
   fitted to the engine (`inkcommons_graphometry::engine`, global
   parameters).
3. **Pooled output only.** The file keeps:
   - the writers grouped by connection rate into groups of at least 5;
   - each group's mean engine parameters and the pooled within-group
     covariance;
   - letter forms and pair connection rates pooled over each group's ink;
   - between-writer summaries of the measures (ADR 0043, sections 3.11 and
     6.5).
4. **Legibility check.** A pooled letter form is kept only if words written
   with it read at most 0.10 CER worse than with the hand's own form.

No per-writer value, ink, text, writer id or path is written. The file
stays under an ignored path.

The 2026-12 build:

- 33 writers in 3 groups of 11;
- 9,231 words aligned by CTC, 30 by stroke gaps and 2,148 left unaligned;
- 15 pooled letter forms kept and 49 dropped as illegible. The group of
  writers who join most keeps none;
- 1.2 MB, SHA-256 `e2f169f3a83ca50e…`.

## Looking at the writers

```sh
# CURRENT.toml: a copy of data/synth/m212/control.toml named current-engine.toml
inksynth style-sheet --config CURRENT.toml \
  --config data/synth/m212/population.toml --config data/synth/m212/random.toml \
  --population POP.json --writers 6 --out eval/reports/m2.12/contact-sheet.svg
inksynth style-diversity --config CURRENT.toml --config data/synth/m212/school.toml \
  --config data/synth/m212/population.toml --config data/synth/m212/random.toml \
  --config MIXTURE.toml --population POP.json --model <M2.9 dir> --writers 48 --out diversity.json
```

The [contact sheet](../../eval/reports/m2.12/contact-sheet.svg) shows six
writers of each pool. It is synthetic ink only: the population writers use
forms pooled over at least 11 writers.

`style-diversity` measures how varied each pool's writers are:

1. Each of 48 writers per pool writes four fixed French and English lines,
   without corpus augmentation.
2. Every line is measured with the graphometry catalogue, using exact engine
   letter indices. Each writer is summarised by the mean of each measure over
   the four lines.
3. For each measure, the spread is the standard deviation of those means
   across writers.

The **diversity index** of a pool is the geometric mean, over measures, of
its spread divided by the first pool's. Here the first pool is the current
engine, `control.toml` named `current-engine`, so its index is 1.

**Covers** counts the measures where the pool's 5–95 % range contains the
PluColl writers' 5–95 % range.

With `--model`, the report also gives the greedy CER of that model on each
pool's lines.

48 writers per pool, M2.9 preview as the reader:

| Pool | Diversity index | Covers PluColl (of 13) | M2.9 greedy CER |
| --- | ---: | ---: | ---: |
| current engine | 1.00 | 2 | 1.0 % |
| school hands | 0.59 | 2 | 1.6 % |
| population | 1.49 | 3 | 10.9 % |
| random prior | 1.84 | 5 | 10.4 % |
| mixture (half and half) | 1.83 | 6 | 10.8 % |

Between-writer standard deviation per measure (PluColl: the 33 training
writers' profiles; word gap needs lines and PluColl has single words):

| Measure | Current engine | School | Population | Random | Mixture | PluColl |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| slant (°) | 14.880 | 10.942 | 14.118 | 13.177 | 13.453 | 17.286 |
| ascender ratio | 0.368 | 0.334 | 0.663 | 0.454 | 0.595 | 0.551 |
| descender ratio | 0.259 | 0.332 | 0.444 | 0.496 | 0.485 | 0.446 |
| letter width | 0.319 | 0.066 | 0.432 | 0.378 | 0.365 | 0.410 |
| word gap | 0.377 | 0.142 | 0.384 | 1.012 | 0.927 | – |
| height CV | 0.032 | 0.008 | 0.051 | 0.033 | 0.053 | 0.035 |
| baseline sd | 0.101 | 0.040 | 0.059 | 0.056 | 0.060 | 0.042 |
| baseline angle (°) | 0.142 | 0.054 | 0.588 | 1.416 | 1.177 | 0.522 |
| connection rate | 0.093 | 0.115 | 0.296 | 0.290 | 0.290 | 0.370 |
| lift before round | 0.313 | 0.494 | 0.282 | 0.377 | 0.382 | 0.451 |
| strokes per word | 0.302 | 0.380 | 1.030 | 1.011 | 1.004 | 2.436 |
| looped ascenders | 0.334 | 0.425 | 0.395 | 0.462 | 0.442 | 0.412 |
| speed | 3.238 | 0.495 | 2.264 | 4.737 | 3.756 | 2.359 |
| pause (ms) | 19.407 | 10.743 | 40.305 | 103.032 | 74.548 | 69.031 |

What the tables show:

- **Connection rate.** The current engine writers almost all join the same
  way (sd 0.09). The styled pools spread three times as much (0.29), closer
  to PluColl (0.37).
- **Strokes per word.** The styled pools still fragment words less than
  PluColl writers do.
- **Slant.** Slant stays below PluColl's spread because the engine's shear
  stops at 26.6°.
- **Legibility.** The styled pools are about ten times harder for M2.9 than
  the current engine's ink. That is still below M2.9's 16.8 % on unseen
  PluColl writers (`eval/reports/m2.11-plan.md`).

These are descriptions, not results. Whether the variety helps is decided
only by the registered M2.12 experiment (ADR 0043, section 5c).

## Privacy

- **Data used.** Only public (PluColl, CC BY 4.0) and synthetic data feed
  the population file and the pools. No private ink, maintainer profile or
  individual profile is read.
- **What the population file keeps.** It keeps pooled distribution
  parameters over groups of at least five writers, never one writer's
  values.
- **What the per-writer profiles are.** Those built during
  `population-profile` exist only in memory.
