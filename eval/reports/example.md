# Scoring example for French and English

## Run and inputs

This example uses two invented text pairs to check the scorer. It has
no model, decoder, training data, writers, random seed or latency measurement.
The scorer is `inkcommons-eval` 0.1.0 at the revision containing this report,
built with Rust 1.98.1 and the checked-in lockfile.

The [references](../examples/refs.tsv) and [hypotheses](../examples/hyps.tsv)
form a tiny synthetic example (v1), with one French line and one English line.
Both IDs are included. File order differs to demonstrate matching by ID.

## Reproduction

Run from the repository root.

```sh
cargo run --quiet --locked -p inkcommons-eval -- score eval/examples/refs.tsv eval/examples/hyps.tsv --per-sample
```

## Results

```tsv
id	variant	samples	missing	char_errors	chars	cer	word_errors	words	wer
en-1	strict	1	0	4	30	0.1333	2	4	0.5000
fr-1	strict	1	0	9	24	0.3750	4	5	0.8000
	strict	2	0	13	54	0.2407	6	9	0.6667
en-1	lenient	1	0	0	29	0.0000	0	4	0.0000
fr-1	lenient	1	0	1	21	0.0476	1	4	0.2500
	lenient	2	0	1	50	0.0200	1	8	0.1250
en-1	separator	1	0	4	30	0.1333	2	4	0.5000
fr-1	separator	1	0	9	24	0.3750	4	5	0.8000
	separator	2	0	13	54	0.2407	6	9	0.6667
```

The English line matches after lowercasing, expanding `æ` and removing
punctuation. In French, `chante` became `change`, so one character and one
word remain wrong. The strict French reference counts the space-separated
`!` as a fifth word.
The separator rows equal the strict ones: neither line has a decimal number.

The blank-ID rows illustrate micro-averaging across the file. The lenient
CER is 1/50 and WER is 1/8. These two lines demonstrate the [protocol](../../docs/evaluation.md).
A benchmark reports each language and origin separately.
