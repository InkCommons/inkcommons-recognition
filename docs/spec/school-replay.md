# School replay

Show **School example** and the selected hand next to the animation.
Ask the user to confirm the exact text first. A photograph can support a
reading and a placement. It cannot establish how the writer moved the pen.
See the [four histories of one image](../research/m7.6-trajectory-recovery.md).

## Make a demonstration

```sh
cargo run --locked -p inkcommons-gesture --example school_replay -- été target/school
```

Open `target/school/school.svg` in a browser. École and Écriture B play
side by side. The red dot tracks the pen. Reload to restart. The preview
doubles the elapsed time and moves at constant speed within each trace.
The two InkML files retain the full timing and pressure. The manifest
records the word, presets, engine revision and the resolved settings of
each preset.

```rust
use inkcommons_gesture::{FrenchHand, Settings, replay::{replay, Placement, Reading}};

let hand = FrenchHand::Ecole;
let preset = Settings::default();
let demo = replay(Reading::Text("été"), hand, 7, &preset, Placement::default(), None)?;
let paired = replay(Reading::V1(&result, index), hand, 7, &preset, Placement::default(), Some(&ink))?;
let photo = replay(Reading::V2(&page_result, index), hand, 7, &preset, Placement::default(), None)?;
```

Use one supported horizontal line of up to 128 Unicode scalars. Blank
lines and unsupported characters fail. School presets are `ecole`,
`traditionnelle`, `anglaise-1900`, `eduscol-2013-a` and `eduscol-2013-b`.
The engine also accepts its other named hands. Use the same hand, decimal
u64 seed and build to reproduce the sample.

## JavaScript and Wasm

Build with `./scripts/build-wasm.sh target/wasm`. Supply the bytes of
`school-replay.wasm` or a compiled module. The separate player needs no
model, font, network access or browser APIs.

```js
import { createSchoolReplay } from './target/wasm/school-replay.mjs';

const player = await createSchoolReplay(bytes);
const hand = 'ecole';
const example = await player.replay({ text: 'été', hand, seed: '7' });
const paired = await player.replay({ result, candidate: 0, hand, inkml: originalXml });
const photo = await player.replay({
    result: imageResult, candidate: 0, hand, placement: { fit: 'regions' },
});
const lefty = await player.replay({
    text: 'petit', hand, marks: { dots: 'letter' }, writer: { handedness: 'left' },
});
```

The JS seed defaults to `'7'`. The wrapper sends UTF-8 JSON through the
[package buffer](../../crates/wasm/src/buffer.rs). On success it copies
`point_count()` samples from `points()` before another call can reuse the
memory. Rust errors reject the promise. See the [types](../../crates/wasm/js/school-replay.d.mts).

## Writer and mark settings

Both APIs take optional settings. Rust passes a [`Settings`](../../crates/gesture/src/settings.rs)
value. JS adds `marks` and `writer` to the request. Omitted fields take
the hand preset's defaults, listed with their sources in the
[defaults note](../research/gesture-settings-defaults.md). Without any
settings the replay is byte-identical to the Cursive preset, except that
`eduscol-2013-a` and `eduscol-2013-b` add their marks after the word. Unknown keys and
values fail.

| Field | Values | Effect |
| --- | --- | --- |
| `marks.accents`, `marks.dots`, `marks.tBars` | `letter`, `lift`, `word` | When to add the mark: right after its letter, at the next pen lift or after the word. `dots` covers i and j |
| `writer.handedness` | `right`, `left` | Sets the schematic pen. The t bar stays left to right unless `crossbar` is explicit |
| `writer.crossbar` | `auto`, `left-to-right`, `right-to-left` | `auto` crosses the t from the left for both hands, as the 2013 ductus shows. Unlike Cursive's own `Auto`, it never reverses the bar by hand |
| `writer.position` | `below`, `beside`, `above` | Schematic hand position relative to the line |
| `writer.paperRotation` | −90 to 90 | Clockwise degrees of the paper on the desk |
| `writer.penAngle` | −180 to 180 | Clockwise degrees of the pen relative to the posture |

Position and the two angles change only the synthetic pressure and
`gripAngle`, never X, Y, time or stroke order. The crossbars of F, Z, Æ
and Œ and the first bar of an ornate A keep the preset's timing.

`settings` in the result repeats every field after resolution. When the
request sets any field, the InkML gains a plain annotation before the
profile annotation:

```xml
<annotation type="inkcommons-gesture-settings" encoding="application/json">{"marks":{"accents":"word","dots":"letter","tBars":"word"},"writer":{"handedness":"left","position":"below","crossbar":"auto","paperRotation":0.0,"penAngle":0.0}}</annotation>
```

Its JSON holds the same resolved values. [Profile v1](inkml-profile.md)
leaves other annotation types to their producers, so profile readers
ignore it. Pass the same settings to reproduce the sample. `gripAngle`
is Cursive's schematic direction from nib to grip, in clockwise degrees
from +x on the page: 45 for the default right hand and 135 for the left.
It is an illustration, not a measured posture.

After an immediate (`letter`) mark the pen lands again on the body and
continues into the next letter. The replay attributes this landing sample
to the next letter, so the marked letter has no one-sample stroke. Presets
never schedule immediate marks.

## Read the replay

[ICgs](https://github.com/InkCommons/inkcommons-cursive/blob/9bc97a189994a275aac14e375d14781eeaebfa84/docs/icgs.md)
means InkCommons gestures. Its OpenType table describes components by
glyph ID. The renderer supplies timing, pressure and mark scheduling.
For a preset we already have the planner that draws the school line.
Use `layout_french_with_marks` with the preset pen, the default French
style and the selected [settings](#writer-and-mark-settings), as in
[ADR 0014](../adr/0014-gesture-comparison.md) and [ADR 0030](../adr/0030-gesture-settings.md). This preserves the exact
reference at joins and on returns to earlier letters. No font or glyph
IDs are needed. The replay uses the existing ICgs player's output format.

- Rust returns Cursive `PenPoint` values. JS returns a flat `Float64Array`
  in the [ICgs viewer's order](https://github.com/InkCommons/inkcommons-cursive/blob/9bc97a189994a275aac14e375d14781eeaebfa84/examples/opentype/study.rs).
  Each group of six holds x, y, pressure, elapsed milliseconds, pen-down
  flag and source scalar index. Positive y goes down. At flag zero move
  to the point without drawing. Otherwise draw from the preceding point.
  Follow sample order, including pauses. Never sort by letter.
- `inkml` is a new [profile v1](inkml-profile.md) document from Cursive's
  exporter. X and Y use up to five decimal places, T two and F four.
  It records the demonstration's truth, hand, seed, language (`und`
  for supplied text) and any chosen settings. Its truth spans refer to the new traces only.
  Recognition is null. Keep the original XML unchanged.
- `characters[i]` corresponds to scalar `i` in the exact text. Spaces and
  combining accents owned by their base have empty stroke lists. Each
  `strokes` entry has a one-based local `number` and a zero-based `model`
  range within a demonstration trace. Its end is exclusive. A nonzero
  start offset means the pen continues from a join. Draw the arrow from
  `start` towards `arrowTo`, the first distinct sample in the run. Scale
  the arrow for display. A stationary run has a null target.
  `markTiming` is null for body strokes, including extra strokes. Marks
  retain Cursive's `letter`, `lift` or `word` schedule.
- `candidate` is the selected zero-based index or null for supplied text.
  `spans` retains that reading's links in [v2](recognition-result-v2.md)
  order, promoting [v1](recognition-result.md) with empty region lists.
  Each letter's `sourceSpans` indexes the character spans in this array.
  Word links remain available at line level. Polygon coordinates stay in
  the stored image frame. Keep the returned `image` descriptor with them.

## Pairing and placement

Select an existing candidate from a final snapshot. The library validates
the result and checks point bounds when supplied with the original ink.
Before following any link, check the host's current ink revision and all
five image fields. Discard stale replays. Keep results local since text,
source links and findings may be sensitive.

Pass captured ink to pair a reading with ink spans. The report uses
the same settings as the replay, so legitimate variants are judged
against the chosen model. For confirmed text
with known v1 spans use `Reading::Aligned(text, spans)` or JS `{ text,
spans, hand, inkml }`. Pair `report.characters[i]` with `characters[i]`.
The [M5.3 report](gesture-report.md) uses the untransformed school model
and retains abstentions. Use only its source ranges for “your gesture”.
Without captured ink or ink links the report is null. For an unaligned
confirmed line, a host with a local recognizer can run `compare_text`
separately with the same hand and seed. Preserve its uncertainty checks.

Placement changes only the displayed X and Y. The default keeps Cursive's
baseline at zero. Set `fit` to `ink` for the report's scale and additional
shear, anchored at the top left of the linked characters' bounds. Missing
shear defaults to zero. Set `fit` to `regions` to rotate the polygons to
upright display, then fit the whole line uniformly inside their combined
bounds from the top left. This uses region geometry only. Supply any
image slant estimate explicitly. Missing fit data produces an error.

Override `scale` (positive units per engine unit), `slantDelta` (extra x
per unit upward) or `origin` (top left after shear). The transform before
translation is `scale × (x − slantDelta × y, y)`. Use finite values.
