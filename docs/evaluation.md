# Evaluation protocol for French and English

Report **strict CER and WER** as the primary measures of transcription accuracy.
Report **lenient CER and WER** alongside them to show how much spelling,
typography and word boundaries affect the result. Lenient scoring can hide a
change in meaning such as French `ou` and `où`.

## Test sets and splits

- Use [approved data](data-policy.md). Give each writer a stable, pseudonymous
  key and assign the whole writer to train, validation or test. Keep that
  assignment across languages, sessions and corpora wherever identities can
  be linked. Keep derivatives and augmentations with their source. For
  synthetic ink, group by base hand across settings and seeds.
- Use an official split if it is writer-disjoint. Otherwise partition writer
  keys deterministically and record the algorithm, seed and proportions. Check
  for overlap before training. If writer identity cannot be verified, label
  those results exploratory and keep them outside the fixed benchmark.
- Freeze a versioned test manifest per language, corpus and origin (real or
  synthetic) with sample IDs, writer keys and reference version. Keep it
  under the same access controls as the data. Use validation for checkpoint
  selection, decoder tuning and early stopping. Never train or tune on the
  fixed test sets, including their transcripts. Version corrections and
  rescore all systems being compared.
- Score each manifest separately. Keep French and English results separate
  and always distinguish synthetic from real ink. Report the sample unit
  (e.g. word or line) and use the same boundaries for every system.

## Text normalisation

Apply the same rules to each reference and hypothesis, regardless of language.
Only the scorer's copies change. Preserve the original text and ink.

### Strict

1. Compose canonically equivalent Unicode sequences with NFC.
2. Map `‘`, `’` and `ʼ` (U+2018, U+2019, U+02BC) to ASCII `'`.
   Map `«`, `»`, `“` and `”` to ASCII `"`.
3. Trim Unicode whitespace and replace each internal run with one ASCII
   space. This includes tabs, no-break spaces (U+00A0), narrow no-break
   spaces (U+202F) and thin spaces (U+2009).

Keep case, accents, ligatures and punctuation. Spaces next to punctuation
still count, including the space before a French exclamation mark.

### Lenient

Start with the strict text and apply these steps in order.

1. Lowercase with Unicode's locale-independent mapping, decompose with NFD
   and remove all Unicode marks (general categories `M*`).
2. Expand `œ` to `oe` and `æ` to `ae`, including lowercased `Œ` and `Æ`.
3. Delete ASCII apostrophes so contractions and elisions stay together.
   Replace every other Unicode punctuation character (`P*`) with a space so
   adjacent words stay distinct. Keep digits and symbols such as `+` and `€`.
4. Trim and collapse whitespace again.

| Input | Strict | Lenient |
| --- | --- | --- |
| `L’été` | `L'été` | `lete` |
| `Don’t` | `Don't` | `dont` |
| `« Mon cœur ! »` | `" Mon cœur ! "` | `mon coeur` |
| `“Encyclopædia”` | `"Encyclopædia"` | `encyclopaedia` |
| `Jean-Paul,hello…world` | `Jean-Paul,hello…world` | `jean paul hello world` |

## Metrics

For each sample and variant, compute Levenshtein distance with cost one per
insertion, deletion or substitution. Align samples independently.

| Rate | Units | Corpus calculation |
| --- | --- | --- |
| Character error rate (CER) | Unicode scalar values, including spaces | Total character edits / total reference characters |
| Word error rate (WER) | Nonempty whitespace-separated tokens | Total word edits / total reference words |

Use each variant's own normalised reference lengths. Sum counts before
dividing (micro-average). For instance, strict `été` against `ete` costs
2/3 characters and 1/1 words. Both lenient distances are zero.

Insertions can push a rate above 1. An empty reference contributes zero
units and all hypothesis units as insertions. If the total reference length
is zero, report 0 for zero edits and 1 otherwise. Keep the counts visible
so readers can identify this case.

## Scoring files

For a local synthetic split, `inkrec batch MODEL.safetensors CORPUS SPLIT OUT`
loads the adjacent `MODEL.alphabet.txt` and uses the model's feature settings
with greedy CTC. Supply a new output directory. It writes `refs.tsv` and
`hyps.tsv` in French then English index order and a `run.json` with input
hashes. Each language also has its own pair under `fr/` or `en/`, with
subdirectories for each observed unit (`word/` or `line/`). An abstention
produces an explicitly empty field. Use the combined output for comparison
with Julia and the individual tables for reporting. See the
[M2.2 report](../eval/reports/m2.2-synthetic-baseline.md).

Run from the repository root with one reference and hypothesis file per test set.

```sh
cargo run --quiet --locked -p inkcommons-eval -- score refs.tsv hyps.tsv
```

Use headerless UTF-8 lines of `id<TAB>text`. The first tab separates a
nonempty, unique ID from the text, which may be empty. Further tabs are
whitespace in the text. Blank lines are skipped. IDs match exactly, in any
order. A missing hypothesis counts as empty text and increments `missing`.
An explicitly empty hypothesis does not increment it. Hypothesis-only IDs
are ignored.

The command prints a TSV header and one row per variant. An empty `id`
marks a corpus total. Append `--per-sample` for individual rows sorted by ID
before each total. Rates are fractions rounded to four decimal places.
The [Rust API](../crates/eval/src/metrics.rs) exposes `Variant::score` for
both variants. The functions `normalize`, `cer` and `wer` use strict rules.

## Report format

Write one Markdown file per experiment under [eval/reports](../eval/reports/).
Follow the [worked example](../eval/reports/example.md).

1. **Run** — identify the model and checkpoint, decoder and parameters,
   training data versions, seeds, code revision and scorer version.
2. **Inputs** — identify each corpus, language, origin, sample unit, split
   manifest version, writer count and input paths or hashes. Record exclusions.
3. **Results** — give both variants per test set with sample and missing
   counts, character edits and reference length, CER, word edits and
   reference length, and WER. Record latency if measured, including hardware,
   runtime, batch size and timing method.
4. **Reproduction and limitations** — include exact commands, caveats and
   observations. Reference restricted artifacts by approved location.
   Keep identifying sample data out of public reports.
