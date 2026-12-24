# 0004 · Report strict and lenient error rates together

- Status: accepted (2026-12-24, maintainer decision)
- Date: 2026-12-17

## Context

Accents, punctuation and case matter for transcription. A recogniser that
drops accents can turn French `où` into `ou`. For search, readers may still
want both spellings to match. A single score hides that distinction.

## Decision

Use strict CER and WER as the primary model comparison and publish lenient
CER and WER for the same samples. Apply the [evaluation protocol](../evaluation.md)
to both French and English. Keep writers disjoint across splits and publish
separate results for each language, corpus and origin.

## Consequences

Dataset loaders must preserve original transcripts and writer groupings.
The scorer derives both variants from the same files. It reports edit counts
and reference lengths for each because normalisation can change both the
number of characters and the number of words.
