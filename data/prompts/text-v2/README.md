# Text prompt pools, version 2

Prompts for the capture and evaluate pages of the website, drawn at random
per run. See [docs/data/text-prompts.md](../../../docs/data/text-prompts.md).

The prompts in the `*.toml` files were written by the InkCommons project.
They are dedicated to the public domain under
[CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/): use them for
any purpose, without credit. They contain no personal data. Names are common
first names or places.

`alphabet.txt` is `model.alphabet.txt` of the preview model at Hub commit
`9bb76c002674b0dd09ab7f14e42d3b50bf4daeca`
([InkCommons/inkcommons-recognition-preview](https://huggingface.co/InkCommons/inkcommons-recognition-preview/tree/9bb76c002674b0dd09ab7f14e42d3b50bf4daeca)),
SHA-256 `ed1260366d9dd503af7c00ec5aea8cbc778be2aff827bd29d033bdeefc9ccc76`:
one class per line, the space first and the CTC blank last.

## Decimal numbers in the page language

Each prompt is stored once, with stable ids. The pages show decimal numbers
in the language of the page and export exactly what they showed, with the
page language per sample (`lang`, see
[contribution-protocol.md](../../../docs/data/contribution-protocol.md#input-method-and-readings)):

- **French pages** use a decimal comma (`3,14`). When they group thousands,
  they use a narrow no-break space, U+202F (`1 000`), never a comma.
- **English pages** use a decimal point (`3.14`).

This applies to the decimals of language `und` in `numbers.toml`, `n015` to
`n026`, which the pool stores with either separator (`3,14` and `3.14`): a
French page shows each with a comma, an English page with a point, for
example `n026` `-273.15` as `-273,15` in French. Prompts with their own
language keep their text: the English-only thousands `n032` `1,000`, `n033`
`12,500` and `n065` `€1,000` are never shown on a French page, and the French
or English percentages and money (`n055`, `n057`, `n060` to `n064`) are
already in their page's convention. The other prompts are shown as stored.

Validation accepts both separators: `inkrec`, `inkinbox` and the site's
reader keep the text as written, and `text_prompts::check_draw` accepts a
`und` prompt shown with the other decimal separator or with U+202F between
digit groups. U+202F is not in `alphabet.txt`: the preview model cannot
write it, and strict scoring already reads it as a space.

The maths lists (`math-v1`, `math-v3`, `math-eval-v1`) are not changed;
the same display rule applies to their decimals (math-v1 m18 and m40,
math-v3 t17, math-eval-v1 e13 and e36), as described in
[math-capture.md](../../../docs/data/math-capture.md#page-language-decimals-and-the-handwritten-model).
