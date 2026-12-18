# 0025 · Contributor credit and uses

- Status: proposed
- Date: 2026-12-18
- Task: M1.5

## Context

The [M1.5 draft](../data/contribution-protocol.md) credited every
volunteer under the shared name “InkCommons volunteers” and prohibited
training on volunteer ink. On 2026-12-18 the maintainers decided to let
each volunteer choose how they are credited and whether their ink may also
train models. Both choices stay subject to the planned legal review. The
protocol remains a draft, intake stays closed and nothing here opens
collection.

## Decision

### Credit

At export the volunteer picks one of two options. The choice is shown with
the first option preselected.

- **Anonymous** (default) — credited only under the shared name
  “InkCommons volunteers”. No name is stored.
- **Named** — a name or pseudonym of their choice, shown in the dataset
  credits. Never require a real name and never check one against real
  names, documents or accounts.

Say plainly that handwriting itself can identify a person: “anonymous”
means “without your name”, not untraceable.

### Uses

- **Evaluation** is required to contribute. It covers the restricted test
  set of M1.5.
- **Training models** is optional, off by default and has its own unticked
  checkbox. Refusing it has no other effect.

Each writer has one split for all their ink, as in M1.5. Writers without
the training opt-in are always in the test split. At each freeze, a seeded
writer-level assignment recorded in the freeze manifest may place opted-in
writers in train or valid. A writer once used for training never returns
to the test split, so the fixed test set is never used for training.
Report that opting in can change the test set composition.

### Changing or withdrawing a choice

The volunteer can change either choice or withdraw at any time with the
M1.5 receipt, as easily as they contributed.

- A credit change or removal applies to the next published credits file.
  Earlier published versions and third-party copies cannot be recalled.
- Withdrawing training excludes the ink from every later training manifest
  and run. Models already trained keep what they learned. Training cannot
  be undone and released weights are not recalled. Their model cards list
  the training manifest, so the exclusion can be checked.
- Withdrawing evaluation is a full M1.5 withdrawal: the ink, keys, name and
  linked records are erased as the protocol describes.

### Storing and publishing names

A name is personal data. Store it only in the restricted consent register
with the receipt verifier and the dated choices. Never put it in InkML,
references, manifests used for evaluation or training, logs or issues.
Intake moves the name from the capture manifest to the register and keeps
a manifest without it.

Publish named credits as a credits file next to the dataset card: one name
per line, deduplicated and sorted by Unicode code point. Do not link names
to writer keys, samples, languages, splits, dates or counts in any public
output. Model cards trained on opted-in ink credit “InkCommons volunteers”
and link the credits file. Under [CC BY 4.0][by] §3(a)(1)(A)(i) the named
option is the credit requested by the licensor, by pseudonym if they wish.
Honour credit removal requests under §3(a)(3).

### Capture ZIP manifest

The [capture interchange](0019-writer-sample-collections.md#private-interchange)
moves to manifest version 2 with a required `contributor` object:

```json
{ "version": 1, "credit": "anonymous", "uses": { "evaluation": true, "training": false } }
{ "version": 1, "credit": "named", "name": "Zoé M.", "uses": { "evaluation": true, "training": true } }
```

- `version` is the contributor object version, currently 1.
- `name` is present only when `credit` is `named`. It is in NFC, 1–64
  Unicode scalars, words of letters, numbers, punctuation or symbols with
  their combining marks, separated by single spaces. No control, format,
  private-use or unassigned characters.
- `uses.evaluation` is always `true`. `uses.training` is a boolean.
- Unknown keys are rejected in the manifest and the contributor object.
- A version 1 manifest has no `contributor` and reads as anonymous,
  evaluation only. Rewriting it produces version 2 with those defaults.
  Older readers reject version 2, so a choice is never silently dropped.
- Writing without a contributor uses the same defaults. Local tools that
  merge ZIPs fall back to these defaults rather than combine choices.

## Consequences

The volunteer can be credited without giving a real name, and training
use becomes possible without changing the test set guarantee of M1.5.
The consent forms gain a credit choice and a training box. The register
gains the name and the dated choices. A name can make a writer more
identifiable to people who know them. The default keeps the earlier
behaviour.

Open for legal review: whether a name in public credits is proportionate
for a small cohort, the lawful basis and retention for names, whether
trained weights hold personal data that withdrawal should reach, release
terms of models trained on volunteer ink, and the CC BY credit wording.

[by]: https://creativecommons.org/licenses/by/4.0/legalcode.en
