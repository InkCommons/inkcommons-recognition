# 0025 · Contributor credit and uses

- Status: accepted (2026-12-24, maintainer decision)
- Date: 2026-12-18
- Task: M1.5

## Context

The [M1.5 draft](../data/contribution-protocol.md) credited every
volunteer under the shared name “InkCommons volunteers” and prohibited
training on volunteer ink. On 2026-12-18 the maintainers decided to let
each volunteer choose how they are credited and whether their ink may also
train models. The capture page also exports words for personal use, such
as the adaptation page or a private message to a maintainer, so exporting
must never require agreeing to contribute. Both choices stay subject to the planned legal review. The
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

Both boxes are optional and unticked. Export works with neither.

- **No use ticked** — a personal export. The words are not a
  contribution, and the page says so in one sentence.
- **Evaluation** — consent to the restricted test set of M1.5. Only a ZIP
  with evaluation ticked, sent under the published protocol once intake
  opens, counts as a contribution.
- **Training models** — an extra on top of evaluation, with its own
  unticked box. It is available only while evaluation is ticked, and
  unticking evaluation clears it. This keeps one rule: a contribution is
  always evaluation, and training never comes alone. Refusing training has
  no other effect.

A ZIP sent before intake opens, or outside the published protocol, is not
a contribution, whatever its boxes say. Intake still records consent
through the M1.5 notice and receipt. The manifest only carries the choices
made at export.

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
  linked records are erased as the protocol describes. It also withdraws
  training.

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
{ "version": 1, "credit": "anonymous", "uses": { "evaluation": false, "training": false } }
{ "version": 1, "credit": "anonymous", "uses": { "evaluation": true, "training": false } }
{ "version": 1, "credit": "named", "name": "Zoé M.", "uses": { "evaluation": true, "training": true } }
```

- `version` is the contributor object version, currently 1.
- `name` is present only when `credit` is `named`. It is in NFC, 1–64
  Unicode scalars, words of letters, numbers, punctuation or symbols with
  their combining marks, separated by single spaces. No control, format,
  private-use or unassigned characters.
- `uses.evaluation` and `uses.training` are booleans. Both `false` is a
  personal export. `training: true` requires `evaluation: true`.
- Unknown keys are rejected in the manifest and the contributor object.
- A version 1 manifest has no `contributor` and reads as a personal,
  anonymous export with no uses: it was never collected under consent.
  Rewriting it produces version 2 with those defaults.
  Older readers reject version 2, so a choice is never silently dropped.
- Writing without a contributor uses the same defaults. Local tools that
  merge ZIPs, such as the adaptation page, fall back to these defaults
  rather than combine choices. This is the most restrictive setting.

### Licence in the capture ZIP manifest

Maintainer decision of 2026-12-19. A licence the writer ticks must be
recorded, so word captures carry it as the maths capture does
([math-capture.md](../data/math-capture.md#consent-licence-and-confirmation)).
Version 2 gains two optional keys, written after `contributor`:

```json
"licence": { "id": "CC-BY-4.0", "url": "https://creativecommons.org/licenses/by/4.0/legalcode.en", "accepted": true },
"publishable": true
```

- `licence` is present only when the writer ticked the CC BY 4.0 box.
  `id` and `url` are exactly those above. A reader treats
  `"accepted": false` like no licence.
- `publishable` is `true` exactly when the licence is accepted and
  `uses.evaluation` is `true`. Writers always write it. A reader rejects a
  value that does not match, and a `licence` without `publishable`.
- A ZIP without `licence`, including every personal export, every export
  from the adaptation page and every version 2 ZIP written before this
  change, is **not publishable**. Version 1 has neither key.
- The version stays 2: the keys are optional, the reader still accepts
  ZIPs without them, and an older reader that rejects unknown keys only
  rejects a licensed ZIP, never drops the licence silently.
- The capture page asks for the licence whenever a use is ticked: no
  contribution leaves the page without it. Publishable still only means
  "may be published later", after the review steps of M1.5.

## Consequences

The volunteer can be credited without giving a real name, and training
use becomes possible without changing the test set guarantee of M1.5.
Personal exports stay possible without any consent to contribute. The
consent forms gain a credit choice and a training box. The register
gains the name and the dated choices. A name can make a writer more
identifiable to people who know them. The default keeps the earlier
behaviour.

Open for legal review: whether a name in public credits is proportionate
for a small cohort, the lawful basis and retention for names, whether
trained weights hold personal data that withdrawal should reach, release
terms of models trained on volunteer ink, and the CC BY credit wording.

[by]: https://creativecommons.org/licenses/by/4.0/legalcode.en

## Amendment 1 · Notice version 1.0 (decided 2026-12-19, published 2026-12-20)

Maintainer decisions of 2026-12-19, applied in the
[participant notice version 1.0](../data/consent-en.md) and the
[protocol](../data/contribution-protocol.md). Collection is open by
e-mail; the receipt and online withdrawal page above wait for a future
intake with a server.

- **No publication of volunteer ink**, whatever the writer ticks. Only
  anonymous group statistics and the credits file are published. A public
  dataset of volunteer ink would need a new notice and a separate consent.
  The credits file sits next to model cards and result reports, not a
  dataset card.
- **The CC BY 4.0 box stays**, with the same manifest keys. It covers any
  rights the writer may have in the handwriting, so trained models and
  results can be shared, including commercially. `publishable` keeps its
  format meaning (a licensed contribution) but no longer allows publishing
  the ink. Consent, not the licence, is the basis for processing, and
  withdrawal stops all use.
- **Trained weights.** The
  [assessment](../data/contribution-protocol.md#trained-weights) under EDPB
  Opinion 28/2024 judges the likelihood of extracting a writer's ink or
  identity from the recognition models insignificant. Withdrawal excludes
  the ink from later training and does not reach models already trained.
- **Changes and withdrawal** go by e-mail to the collection address,
  identified by the sender address or the submission date and subject.
- **Retention.** Contributions are kept 3 years after the writer's last
  contribution, reviewed every year; a minimal proof of consent and
  withdrawal at most 5 years after processing ends.

This settles the open points above on names in public credits (named
credit stays optional and is never linked to ink), trained weights and the
CC BY wording, subject to an outside legal check that the maintainer may
still ask for.
