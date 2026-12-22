# M1.5 · Text prompt pools

The capture and evaluate pages of the website draw their text prompts at
random from pools kept in [data/prompts/text-v2](../../data/prompts/text-v2/).
A writer picks a category, or Mixed, and a run size (10, 20 or 40). The page
draws that many prompts with a seed, so the same seed gives the same prompts,
and records what it drew in the capture manifest. Runs can then be compared
across writers, devices and model versions. The fixed French and English
lists of the capture page and the maths formula lists
([math-capture.md](math-capture.md)) are unchanged.

## Pools

One TOML file per category. Every prompt has an `id` (category prefix and
three digits), `text`, an optional `language` (`en` or `fr`, default `und`
for both) and an optional `output_type` overriding the file's default: the
reading type the pages use for that prompt
([ADR 0026](../adr/0026-output-types.md)).

| Category | Prefix | Default reading type | Content | en | fr |
| --- | --- | --- | --- | --- | --- |
| `letters` | `l` | text | lowercase, capitals, accented letters and ligatures with their capitals, confusable pairs (u v, n m, l 1 I, O 0, S 5, Z 2, g 9, B 8…; pairs with digits read as alphanumeric) | 126 | 126 |
| `words` | `w` | text | short, long, accented, capitalised, double letters, i and j dots and t bars, proper nouns, apostrophes | 68 | 90 |
| `sentences` | `s` | text | short sentences with `, . ; : ! ? ' ’ « » “ ” ( ) -` and `…` | 42 | 43 |
| `numbers` | `n` | number | integers, decimals with a comma and a point, negatives, thousands, dates (alphanumeric), times (auto), phone-like groups, percentages and money (inline maths) | 55 | 53 |
| `symbols` | `y` | inline-math | `+ - × = < > ° % € & / ( ) * ^`, inline maths and codes such as A4, 2nd, CO2, H2O, n°3, 10h30, x+1 | 53 | 53 |

The counts are the prompts offered per language (`und` plus that language).
Each category offers at least 40 per language, so a run never repeats a
prompt. French sentences use an ordinary space before `; : ! ?` and inside
« »: the model alphabet has no other space.

`future.toml` holds prompts whose characters are outside the alphabet of the
current model, each with the category it will join (`target`): `÷`, `$`,
`@` and `#`. The pages never offer them. Move a prompt to its category when a
model with those characters is pinned.

## Checks

`inkrec text-prompts data/prompts/text-v2 out.js` checks the pool and writes
the website's copy (`recognition/text-prompts.js`), without the future
prompts. It refuses:

- a character outside the model alphabet (`alphabet.txt`, the
  `model.alphabet.txt` of the pinned preview model: 133 classes with the
  space and the blank) in an offered prompt, or a future prompt that fits it;
- a character the prompt's reading type can't emit;
- prompts that are not NFC, longer than 64 characters, untrimmed or with
  double spaces;
- duplicate ids, unknown languages or categories, and the same text twice in
  a category for one language;
- fewer than 40 prompts per category and language.

`./scripts/check.sh` runs it, and the tests of `crates/eval` check the
repository pool and the alphabet hash.

## Drawing and the manifest

The site draws with a 32-bit seed and the Mulberry32 generator. One
category: a Fisher–Yates shuffle of the category's prompts for the language,
then the first N. Mixed: the categories in a shuffled order, each shuffled,
taken in turn, so a run of 10 has two prompts per category. The manifest of
the ZIP records:

```json
"draw": { "pool": "inkcommons-text-prompts", "version": 2, "sha256": "…",
  "category": "mixed", "seed": 1729, "count": 10, "ids": ["w014", "l001", "…"] }
```

`sha256` is the hash of the five category files concatenated in category
order, as written by `inkrec text-prompts`. Each written sample adds
`promptId`, `category` and `outputType`. Skipped prompts stay in `ids` but
have no sample. On the evaluate page, `run.categories` gives the count,
exact readings and CER per category, for example letters 9/10 and symbols
4/10. All fields are optional: older ZIPs have none and stay valid.
`text_prompts::check_draw` in `crates/eval` checks a manifest's draw against
the pool: known ids of the category and language, distinct, and samples that
match the pool text and reading type. A prompt of language `und` may be shown
with the decimal separator of the page language (`lang`), as described in
the [pool README](../../data/prompts/text-v2/README.md#decimal-numbers-in-the-page-language).

## Licence

The prompts were written by the project and are dedicated to the public
domain under CC0 1.0. They contain no personal data.
