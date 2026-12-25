# Dataset card for synthetic handwriting images (M7.3)

`inksynth images` renders paired French and English handwriting for offline
line recognition and page segmentation experiments. It saves the source
InkML, an RGB PNG, a foreground mask and exact text and region labels.
The [smoke report](../../eval/reports/m7.3-synthetic-images.md) covers a
small local run.

## Generate locally

Use a fresh output directory for each run. These examples use the embedded
[config](../../data/synth/default.toml) and [text register](../../data/texts.toml).

```sh
cargo build --locked --release -p inkcommons-synth
target/release/inksynth images --seed 42 --limit 4 --out data/generated/lines
target/release/inksynth images --seed 42 --limit 4 --lines 5 \
  --capture photo --ruling seyes --out data/generated/pages
```

- `--lines` defaults to 1. Use 2–16 for a single-column page. The default
  limit is 20 images, capped at the configured sample count. Each page uses
  one hand, writer, split and language. The [ink generator's options](inkcommons-synthetic.md)
  apply, including `--tiny` for repeated test prompts. Image generation
  selects only line prompts and applies rotation once to the whole sheet.
- `--ruling` accepts `plain`, `lined`, `squared` (large), `small-squares` or
  `seyes`. Large squares and lined paper have a 50 px pitch before projection.
  Small squares use 25 px. Seyès adds guides every 12.5 px and a red margin.
  Baselines are 100 px apart. A common scale fits the longest and tallest ink.
- `--page-layout POPULATION.json` (opt-in, off by default) lays each page
  out with a layout drawn from a population style profile (graphometry
  `layout`, at least 5 writers; an individual profile is refused): line
  spacing, margin drift, size drift, baseline bow, word baseline offsets.
  The row records the drawn values and which were defaults under
  `page_layout`, and the manifest records the population file's SHA-256.
  The line InkML files stay as the engine wrote them. Without the flag,
  pages are unchanged.
- `--capture` accepts `clean` (textured stock), `scan` (slight skew, banding,
  blur and noise) or `photo` (rotation, perspective, uneven lighting,
  vignetting, blur and noise). Omitted capture and ruling are sampled
  independently per image. All styles vary ink colour and nominal pen width.
  At pressure F the diameter in output pixels is `pen_width × (0.5 + F)`.
- Hold seed, config and prompts fixed to pair variants. The first line's
  InkML stays identical when changing page length or appearance. The split
  follows the base hand and prompt pools of the ink generator. Keep all
  derivatives together. Paper styles and templates recur across splits.

## Read the manifest and labels

The root `manifest.json` records the effective recipe, seed, generator and
engine versions, lockfile and input hashes, sources, licences and split
counts. `images.records` lists the per-image JSONL manifests relative to the
output root. A missing root manifest indicates an incomplete run. Use
unsigned 64-bit integers for seeds and keep the same build and platform
for exact replay. The RNG seeded by the complement of the run seed draws
`page_seed` for additional lines and `render_seed` for appearance per image.
Each source InkML records its own layout, writer and augmentation settings.

**Provisional internal format** `inksynth-regions-0` is local to this
generator pending [#59](https://github.com/InkCommons/inkcommons-recognition/issues/59).
The shared recognition and InkML contracts remain unchanged.

- `path` and `mask` locate the RGB8 and grayscale8 PNGs. Both have the
  recorded `width` and `height`. `rgb_sha256` hashes decoded row-major RGB
  bytes. `paper` records colour, grain, width, ruling, camera and degradation
  settings. The mask stores antialiased ink coverage from 0 to 255 before
  lighting, blur and noise. Keep it and the annotations out of model inputs.
- `text` joins exact line truths with one LF. `boxes[i]` addresses Unicode
  scalar i, starting at zero. Spaces and line breaks have null entries.
  Each other entry is a tight half-open `[left, top, right, bottom]` box
  on pixel edges, measured right and down from the top left. Regions can
  overlap. Each point inherits the owner of its engine truth span. The
  rasteriser splits joins at their midpoint and unions all contributions
  for a scalar, including detached marks. Pen lifts leave gaps.
- `lines` gives reading order, half-open scalar ranges in `chars`, source
  paths and SHA-256, projected baselines and projected corners of the
  centreline bounds. To map an InkML point to the PNG, form
  `p = line.origin + scale × point − view.centre`, then compute
  `view.offset + R × p / (1 + dot(view.tilt, p))`. The rows of R are
  `[cos, −sin]` and `[sin, cos]` using the stored view values.

## Rights, privacy and limitations

The [approved synthetic ink entry](../../data/datasets.toml) and
[ink card](inkcommons-synthetic.md#sources-and-permissions) document the
MIT engine, MIT original prompts, book editions and reuse conditions
checked on 2026-12-17. Preserve the output LICENSE and source notices.
The paper and degradations are procedural. No human samples, downloaded
backgrounds or remote services are used. Review rights before any release
of an image edition. The PNG codec [png 0.18.1](https://crates.io/crates/png/0.18.1)
offers MIT or Apache-2.0. The generator and evaluation CLI use it.
The [offline line runtime](../adr/0021-strip-ctc-format.md) accepts RGB bytes.

The planar camera omits page curl and occlusion. Lines are independently
sampled and need not form a coherent passage. French hand presets serve
both languages. These images cannot establish accuracy on real scans,
photos or children's handwriting.
