# 0042 · Optional writer profile: where and how the writer learned to write

- Status: accepted (2026-12-20, maintainer decision: the three questions
  below)
- Date: 2026-12-20
- Task: M1.5 collection, ADR 0041 strata

## Context

Handwriting differs by the school where a person learned to write, even
for mathematics: letter and digit shapes, the decimal separator, the
multiplication and division signs and notation habits such as interval
brackets or function names
([research note](../research/regional-handwriting.md)). A recogniser
evaluated on writers from one school tradition can look better than it
is. Capture manifests record the prompt language, the input method and
the device class, but nothing about the writer's handwriting background.
The [contribution protocol](../data/contribution-protocol.md) (step
"Minimise capture") foresaw optional fixed-choice questions with a skip
option to check test coverage; none was implemented.

## Decision

### Three optional questions

Asked once at setup on the Capture and Evaluate pages, next to "How are
you writing?", summarised before the export with a "Change" link, and
remembered on the device like the other setup answers (the writer can
clear them). Each question is independent, has fixed choices and
defaults to "prefer not to say".

| Question | Manifest member | Values |
| --- | --- | --- |
| Language in which you learned to write | `language` | 62 ISO 639 codes, or `other` |
| Country where you learned to write (primary school) | `learnedIn` | the 249 ISO 3166-1 alpha-2 codes |
| Hand you write with | `handedness` | `left`, `right`, `both` |

**Language list.** One code per language, no regional variants: the 24
official languages of the European Union, the other official languages of
the United Nations (Arabic, Chinese, Russian), the other national
languages of Europe (Albanian, Armenian, Azerbaijani, Belarusian, Bosnian,
Georgian, Icelandic, Macedonian, Norwegian, Serbian, Turkish, Ukrainian),
the regional languages of France taught at school (Basque, Breton,
Catalan, Corsican, Occitan) and widely written languages elsewhere
(Amharic, Bengali, Filipino, Hausa, Hebrew, Hindi, Indonesian, Japanese,
Korean, Malay, Persian, Punjabi, Swahili, Tamil, Thai, Urdu, Vietnamese,
Yoruba). Anything else is `other`. The list is a coverage tool, not a
statement about which languages matter; a code is added by amending this
ADR and both copies of the list.

**Country list.** All 249 officially assigned ISO 3166-1 alpha-2 codes
(iso-codes 4.15.0), with no selection: choosing countries would be a
political act the project has no reason to make. The page shows the names
the browser gives (`Intl.DisplayNames`), in the page language; nothing is
downloaded.

**Hand.** `both` covers writers who write with either hand.

The question is about schooling. The page never asks, and the manifest
never holds, nationality, native language, ethnic origin, current
country or place of residence, age, school name or year.

No age band for now: the protocol's earlier idea is not implemented.

### Manifest

A new optional top-level key, separate from `contributor` (credit and
uses, ADR 0025) because it answers a different question and has a
different lifetime:

```json
"writer": { "version": 1, "language": "fr", "learnedIn": "FR", "handedness": "right" }
```

- Members are present only when answered. `{ "version": 1 }` means
  "asked, every question skipped". A manifest without `writer` predates
  the question: "not asked". Readers keep the two apart.
- Values outside the lists, unknown members, `null` and other versions
  are refused. The key is allowed in every single-run kind (words
  manifest version 2, maths, multi-line, held-out line) and in session
  manifests, where it is a shared key stated once and copied to every run
  (a run that states it is refused, as for the other shared keys). A
  words manifest of version 1 cannot have it.
- The manifest version of each kind does not change: the key is optional,
  and an older reader that rejects unknown keys refuses a ZIP with a
  profile rather than dropping it silently.
- The profile is in the manifest only, never in InkML, references,
  corpora or model inputs.

The format is specified in
[docs/data/writer-profile.md](../data/writer-profile.md). The lists live
in `crates/eval/src/writer_profile.rs` and in the site's
`recognition/writer-profile.js`; a test on each side checks its copy.

### Use

- **Coverage**: describe each evaluation set by language, country and
  hand, and find the groups it lacks.
- **Per-group error reports**: the "writing culture" stratum of
  [ADR 0041](0041-improvement-protocol.md#23-strata).
- **Never** to identify anyone, to choose who may contribute or to weight
  a writer's consent. Not a model input for now; making it one needs a new
  ADR.
- Any report outside the private store gives a group only when it has at
  least **5 writers**; smaller groups are merged into "other", and an
  "other" below 5 is shown as "fewer than 5". Writers are counted through
  the consent register (ADR 0041 §2.2), not through ZIPs.

### Privacy reasoning

The three answers are quasi-identifiers: alone each is shared by many
people, but combined with a small cohort, a date and a prompt list they
can single a person out (a left-handed writer schooled in a small
country). Hence:

- every question is optional, with "prefer not to say" preselected, and
  the page states the purpose next to the questions;
- the answers travel only in the ZIP the writer downloads and sends; the
  page stores them in the browser for the next visit and nowhere else;
- the private intake keeps them with the capture and its register entry,
  shows them only on the private page and in aggregate counts, gives them
  back in access exports and removes them at erasure;
- public reports follow the 5-writer rule above; no public output links a
  profile to a writer key, sample, date or credit name;
- the participant notice states what is asked, why, and what is never
  asked (notice version 1.1).

### Roll-out

1. **Intake first.** This change: `inkinbox`, the corpus readers and the
   session reader accept and check the key. It is merged and inkinbox is
   redeployed before any page writes the key; otherwise uploads with a
   profile would be refused.
2. **Pages and notice together.** The site change (questions, summary,
   every export) and participant notice 1.1 go out in the same release:
   the questions never appear before the notice that explains them.
3. **Later, captures already received.** A `--writer-…` option of
   `inkinbox registry correct ID`, next to `--input METHOD`, will let the
   maintainer record a profile a writer gives afterwards (for example in
   reply to a request), as a dated correction that never rewrites the
   received ZIP. Not part of this change.

## Consequences

- Evaluation sets can be described and balanced by writing tradition, and
  per-group errors become possible once groups reach 5 writers.
- Three more fields to explain in the notice, to keep on erasure and to
  give back on access requests.
- Groups will stay small for a long time: most per-group results will be
  "other" or "fewer than 5" until the contributor path brings many
  writers.
- Dropping a question later means removing its member from the lists,
  the pages and the notice; the other two are unaffected.
