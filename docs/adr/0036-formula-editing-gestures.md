# 0036 · Editing gestures on formula ink: delete, insert, modify

- Status: accepted (2026-12-25, maintainer decision)
- Date: 2026-12-19
- Implementation: [#377](https://github.com/InkCommons/inkcommons-recognition/issues/377) (not started on main)
- Task: Formula demo, part C (maintainer's request: "les gestes d'édition
  permettent de supprimer / insérer / modifier")

## Context

The website's Formula demo reads a handwritten formula with the maths
module ([ADR 0033](0033-wasm-math-module.md)). It shows the readings, and
a MathLive field can rewrite an edited reading as cursive ink on the pad.
Correcting the ink itself still means Undo stroke or Clear: a writer who
wrote one wrong symbol in the middle of a formula has to undo everything
after it.

Pen editors solve this with editing gestures written on the ink: a
scratch-out deletes, a caret opens a gap, writing over a symbol replaces
it. Two facts shape a first version here:

- Every maths result v1 candidate already links each symbol to its ink:
  `symbols[i].ink` lists `{ stroke, start, end }` ranges of pad strokes. A
  gesture can therefore be resolved to symbols without a new model call.
- We have no gesture data. A trained gesture classifier would need
  captures and a new model, and it would also have to tell gestures apart
  from symbols such as `-`, `|`, `\wedge`-like strokes and `z`.

## Decision

Editing gestures are a separate **edit mode**, turned on with a toggle
("Edit mode" / « Mode édition ») next to the pad. In edit mode, each
finished stroke is first classified by simple geometric heuristics. If it
is a gesture, it is never added as ink. Outside edit mode, every stroke is
ink, as now. The mode, not the stroke's shape, separates gestures from
writing: a `-` or a `|` written in edit mode is a gesture only when it
also matches a gesture's shape and position (below).

The heuristics work in the stroke's own coordinates, with lengths relative
to the median symbol height `h` of the current best reading (or 40 CSS px
without one):

1. **Scratch-out → delete.** The stroke zigzags. Along its dominant axis
   (the longer side of its bounding box), it reverses direction at least
   3 times, counting only runs longer than `0.15 h`. Its path is at least
   2.5 times the length of that side. The gesture deletes every symbol of
   the best reading whose ink bounding box is at least 50 % covered by the
   gesture's bounding box, or whose ink the gesture's path crosses at least
   twice. A scratch-out over no symbol is ignored and is not ink.
2. **Caret `‸` or vertical bar → insertion point.** A caret is a stroke
   with one sharp turn (an apex turning more than 100°) whose two arms are
   each longer than `0.25 h`, with the apex above both ends. A bar is a
   near-vertical straight stroke (straightness over 0.9, within 20° of
   vertical) taller than `0.6 h`. The gesture must lie between two
   symbols: its x falls in the gap between the right edge of one symbol
   and the left edge of the next in reading order, or before the first or
   after the last symbol. The page then shows a marker. While it is shown,
   the strokes written next go into that gap: every symbol to the right of
   the point, on the same baseline band, is moved right by the width of
   the new ink as it grows, so the inserted symbols do not overlap. The
   insertion ends with the toggle, Esc, a new gesture or after a pause of
   1.5 s.
3. **Writing over a symbol → modify.** In edit mode, a stroke that is
   neither gesture and whose bounding box overlaps one symbol's ink box by
   at least 60 % of the smaller box replaces that symbol. The symbol's ink
   is removed and the stroke is kept, along with the strokes that follow
   within 1.5 s over the same box (a two-stroke `+` or `x`).
4. **Anything else** in edit mode is written as ink, as outside it.

After each edit, the pad's ink changes like any other writing. The page
reads it again, and the MathField follows the new best reading. In the
other direction, "Rewrite in cursive" writes the field's formula on the
pad. One edit (a deletion, an insertion with its strokes, a modification)
is one step of Undo (Ctrl/Cmd+Z and Undo stroke), which restores the ink
from before the edit.

The heuristics run in the page, on the pad's strokes and the result's
symbol ink. They need nothing new from the recogniser.

## Consequences

- Delete, insert and modify work without gesture data and without a new
  model. The thresholds are guesses to tune on real use: they are
  constants in one place.
- Edit mode costs one tap. In exchange, normal writing never loses a
  stroke to a misread gesture.
- Gestures resolve against the best reading. If that reading is wrong
  (two symbols read as one), a scratch-out deletes what the reader saw,
  and Undo restores it.
- Insertion moves ink to make room. That changes the writer's geometry,
  so it is only done in edit mode and only for symbols on the same band.
- A later trained classifier can replace the heuristics behind the same
  mode and the same edit operations. Captured gestures, with consent, would
  be its data. That is out of scope here.

## Phasing

1. This ADR and the scratch-out delete, with Undo and MathField sync.
2. Caret and bar insertion.
3. Writing over a symbol.

Each phase ships with a Playwright check on synthetic ink, in English and
French, on the site.
