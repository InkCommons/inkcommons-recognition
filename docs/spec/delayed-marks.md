# Delayed marks v1

Status: accepted with [ADR 0024](../adr/0024-delayed-mark-reordering.md) ·
Task: M2.6 · Code: [`crates/recognizer/src/marks.rs`](../../crates/recognizer/src/marks.rs) ·
Evaluation: [M2.6 report](../../eval/reports/m2.6-delayed-marks.md)

Many writers finish a word, or a whole line, before they add its accents,
i dots, t bars and cedillas. This is the usual practice in French schools.
The synthetic training ink mostly writes each mark right after its letter.
A BiLSTM-CTC model trained on it links a late mark poorly to a letter
written long before, so « établi » is read as « etabli ».

Before recognition, the recogniser can move each delayed mark to just after
the stroke it belongs to. The ink is never changed. Recognition reads a
reordered copy and maps every result back to the original strokes and points.

## Modes

| Mode | Effect | Default |
| --- | --- | --- |
| `off` | Keep the writing order | `inkrec batch` |
| `strokes` | Move each delayed mark after its whole host stroke | Recognizer, WebAssembly |
| `split` | Also cut a connected host after the marked letter and insert the mark there | Experimental |

Rust: `Options::mark_order` with `marks::MarkOrder`. WebAssembly: request
option `markOrder`. C: `inkcommons_mark_order` (mode 0, 1 or 2). Julia:
`mark_order(xy, offsets; mode)` and `reorder_ink`. Version: `MARKS_VERSION = 1`.

## Detection

Coordinates are screen coordinates with y pointing down, for one line of
writing. All distances are in units of the **line scale**: the distance
between the 10% and 90% quantiles of the y coordinates of all points,
weighted by arc length. It approximates the body height and barely moves
with ascenders or marks. Flat ink uses its height or width instead.

A stroke `m` is a **delayed mark** of an earlier stroke `h`, its **host**,
when all of the following hold.

1. **Small.** `m` is at most 1.0 tall, 2.0 wide and 3.0 long (path length).
   This admits long accents that touch the letter and t bars that cross two
   letters.
2. **Host.** `h` is not itself a moved mark, its path is at least 4/3 as
   long as that of `m`, and its horizontal extent, widened by 0.25 on each
   side, contains the centre of `m`'s bounding box.
   - If the stroke written just before `m` qualifies, it is the host.
   - If the stroke written just before `m` overlaps `m` horizontally but
     does not qualify, `m` stays in place. This keeps the bars of a capital
     E, F, H or I together.
   - Otherwise the host is the qualifying stroke with a point nearest to the
     centre of `m`, counting horizontal offsets twice. Ties go to the
     earliest stroke.
3. **Written later.** The pen went further right before writing `m`: some
   non-empty stroke between `h` and `m` has its centre more than 0.25 right
   of the centre of `m`. Small strokes over the same host do not count,
   because they are sibling marks.
   In `split` mode it is also enough that `h` extends more than 0.3 right
   of the centre of `m`.

Marks written first, marks written right after their letter, punctuation
written in order and strokes that are not small never move. Empty strokes
keep their place. Ink with non-finite coordinates keeps its order, and the
preprocessing then reports the error.

## Writing order

In `strokes` mode, each host is followed by its moved marks from left to
right by centre, then by the remaining strokes in their original order.

In `split` mode, the host is cut just after the last point at most 0.3
right of the mark's centre, which is where the pen leaves the marked letter.
The cut is skipped if less than 1.0 of path length would remain, since a
short exit stroke on its own reads as punctuation. The mark then follows the
whole host.

The result is a list of pieces `[stroke, start, end)` that cover every
original point exactly once. Native and WebAssembly builds give identical
pieces: only IEEE-exact operations are used.

## Marks written first

`early_marks` finds the opposite case for the text-only gesture comparison
([gesture report](gesture-report.md#text-only-comparison)): a small stroke,
such as an i dot, written before the stroke under it. A stroke is an early
mark of the next non-empty stroke when it is small by the limits above, that
next stroke draws at least 4/3 of its path length and has points strictly
left and right of its centre, and the previous non-empty stroke does not
reach within 0.25 of that centre. A host never moves. `early_marks_order`
puts each early mark just after its host, as whole strokes. Recognition does
not use it: the `mark_order` modes are unchanged.

## Results

Frame source indices refer to the reordered copy. The decoder builds its
spans on that copy. Each range is then mapped to its original stroke, with
the piece offset added to its point range. Adjacent ranges of one stroke are
joined. Character spans in [result v1](recognition-result.md) and forced
alignments therefore always refer to the original stroke and point indices,
whatever the mode. The result contract does not change.

## Training

A model trained in one order should be read in the same order. The M2.5
preview was trained in the original order. M2.6b models are trained on the
`strokes` order, with optional shares of synthetic ink rewritten from truth
spans with marks after the word (`inkrec truth-order ... school`) or right
after the letter (`letter`). See the
[M2.6b report](../../eval/reports/m2.6b-retrain.md). `strokes` never moved
a mark written right after its letter on the synthetic test hands, and
changes none of the native synthetic test lines. To train
with reordering, take the pieces from `mark_order` and the points from
`reorder_ink` before `preprocess`, and record the mode with the model in
the `mark_order` metadata key ([ADR 0027](../adr/0027-mark-order-metadata.md)).
The [M2.7b preview](../models/m2.7b-preview.md) was trained in `strokes`
order before that key existed; its model card records it. See
the cost estimate in the [M2.6 report](../../eval/reports/m2.6-delayed-marks.md#retraining).

## Limits

- One horizontal line, written left to right.
- A mark over a host written as one connected word is already right after
  its host, so `strokes` cannot help. `split` targets this case, but it
  lowered accuracy on the validation hand for the current model.
- The shape of a mark is not used. A mark read as an apostrophe stays an
  apostrophe if it was written in place.
