# Writer profile in capture manifests

The optional `writer` key of capture ZIP manifests: where and in which
language the writer learned to write, and the hand they write with. The
decision, the value lists and the privacy reasoning are in
[ADR 0042](../adr/0042-writer-profile.md).

## Shape

```json
"writer": { "version": 1, "language": "fr", "learnedIn": "FR", "handedness": "right" }
```

| Member | Question on the page | Values |
| --- | --- | --- |
| `version` | — | `1` (required) |
| `language` | Language in which you learned to write | one of 62 ISO 639 codes, or `other` |
| `learnedIn` | Country where you learned to write (primary school) | one of the 249 ISO 3166-1 alpha-2 codes, upper case |
| `handedness` | Hand you write with | `left`, `right`, `both` |

The lists are `LANGUAGES`, `COUNTRIES` and `HANDS` in
`crates/eval/src/writer_profile.rs`; the site keeps the same lists in
`recognition/writer-profile.js`.

## Meaning

| Manifest | Meaning |
| --- | --- |
| no `writer` key | not asked: written before the question existed |
| `{ "version": 1 }` | asked; every question left at "prefer not to say" |
| a member present | that question answered |
| a member absent | that question left at "prefer not to say" |

`writer.language` is the language the writer learned to write in. It is
unrelated to the manifest's top-level `language`, which is the language
of the prompts.

## Where it may appear

- Words captures, manifest version 2 (not version 1).
- Maths, multi-line and held-out line captures, at their current version.
- Session manifests ([session-capture.md](session-capture.md)), as an
  optional shared key: stated once in the session manifest, copied to
  every run on expansion, refused in a run manifest.

Readers refuse unknown members, `null`, values outside the lists and any
version other than 1. The profile lives in `manifest.json` only: never in
InkML, `refs.tsv`, corpora, indexes or model inputs.

## At intake

`inkinbox` checks the key with the rest of the manifest, keeps it in the
intake log line of the capture and in its consent register entry, shows
it on the capture page of the private viewer, and counts it in the
"Writer profile coverage" tables of the intake page (`/api/writers`:
writers, uploads and samples per answer, aggregates only). `inkinbox
request … list` and `export` give it back; `erase` removes it with the
captures ([requests.md](requests.md)).

## In reports

A report outside the private store shows a group only when it holds at
least 5 writers; smaller groups are merged into "other", and an "other"
under 5 is shown as "fewer than 5"
(`inkcommons_eval::writer_profile::merge_small`). Writers are counted
through the consent register, not through ZIPs.
