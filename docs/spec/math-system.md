# Maths system result v1

- Status: accepted, see [ADR 0052](../adr/0052-math-systems.md)
- Schema: [`math-system.v1.json`](../../schema/math-system.v1.json), with
  an [example](../../schema/examples/math-system.v1.json)
- Implementation: Rust `inkcommons_recognizer::page::system`
  (`read_system`, `recognize_math_system`, `MathSystem`)

A maths system result describes a system of equations: a tall left brace in
one stroke and two to six equations to its right, one per row. Each row is
an ordinary [maths result v1](math-result.md) with one candidate. The
brace is not a symbol of any row, and nothing links the rows: the result
is a layout, not a meaning.

## Snapshot

Encode one UTF-8 JSON object. Every field is required. Additional keys and
null values are invalid.

| Field | Type | Meaning |
| --- | --- | --- |
| `kind` | string | Exactly `math-system`. |
| `version` | integer | Exactly `1`. |
| `vocabulary` | string | As in maths result v1, equal to that of every row. |
| `partial` | boolean | Exactly `false`: a system is only reported once complete. |
| `model` | object | As in maths result v1, equal to that of every row. |
| `brace` | integer | Input stroke index of the brace. |
| `rows` | array | Two to six rows, top to bottom. |
| `latex` | string | `\begin{cases} ` + the rows' LaTeX joined by ` \\ ` + ` \end{cases}`. |
| `mathml` | string | The MathML projection, below. |

Each row has:

| Field | Type | Meaning |
| --- | --- | --- |
| `strokes` | array of integers | Input stroke indices of the row, in the order it was read. The brace is never one of them. |
| `result` | maths result v1 | A final snapshot (`partial: false`) with exactly one candidate: the row's equation `a = b`, with no unassigned ink. Its stroke indices are positions in `strokes`. |

Input stroke indices refer to the request's strokes, as in every result.

## MathML

One `math` element in the MathML namespace, without white space between
elements:

```xml
<math xmlns="http://www.w3.org/1998/Math/MathML"><mrow><mo stretchy="true">{</mo><mtable>
  <mtr data-row="0"><mtd><mrow>…</mrow></mtd></mtr> …
</mtable></mrow></math>
```

The `mrow` of row `i` holds the children of that row's own `math` element,
so its `data-symbol` attributes index that row's symbols; `data-row` gives
`i`.

## Reading

A system is reported only when:

- the leftmost stroke lies entirely left of every other stroke and is a
  brace: at least 7 points, a width between 6 % and 28 % of its height,
  and either a sharp left cusp at mid height with two shoulders whose arms
  bow towards their stems, or a slightly S-shaped brace (a sharp tip, both
  ends on the right, a hook then a shoulder), or a rounded brace with
  curled ends (at most 60 other strokes);
- the other strokes form two to six rows: three to six bands of white
  space between the central halves of the strokes' heights, so that a
  descender reaching into the next row stays in its own row, at the most
  compact of nine page slopes that agree on the rows; a band under or over
  a fraction bar, within its width, is that fraction's denominator or
  numerator and joins the bar's row, as does a small band of bars only;
  rows can differ in height (a row with a fraction is taller); or two rows
  from page analysis, or else split at the brace's middle in the empty
  band of stroke centres;
- every row reads as one complete equation, with no unassigned ink.

The brace may be drawn first, between the rows or last, and the rows in
any order (from the bottom row up, for example): rows are found on the
page, then each is read in pen order. The original points and their pen
order are never changed.

## Requests

- `inkrec math-read … --systems`;
- C interface: `"systems": true` in an `inkcommons_recognize_math` request;
- WebAssembly maths module: `"systems": true` in a `recognize` request
  (`recognize(strokes, { systems: true })` in `math.mjs`).

Without the option, or when no system is found, the reply is the usual
maths result v1. Hosts tell the two apart by `kind`.
