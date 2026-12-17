# Recognition result v2

[ADR 0020](../adr/0020-recognition-result-v2.md) proposes this standalone
format for one ordered ink sample, one original page raster, or both.
A span can link to both views of the same writing. Keep the sources intact
and the result separately replaceable.

## Reading and writing

Read the integer `version` before interpreting a document. Validate v1
against the [v1 schema](../../schema/recognition-result.v1.json) and
[v1 rules](recognition-result.md). To promote it, set `version` to `2`,
add `image: null` and add `regions: []` to every span. Preserve everything
else, including partial status, candidate order, text and point offsets.

V2 writers always emit `version: 2` and conform to the
[v2 schema](../../schema/recognition-result.v2.json) (draft 2020-12).
Use one UTF-8 JSON object with every key exactly once. Reject extra keys,
missing fields, unsupported versions and nulls except for `image`. Emit
integer fields in decimal without fractions or exponents. Preserve unknown
documents unchanged.

## Snapshot and spans

The [v1 snapshot and candidate rules](recognition-result.md#snapshot)
still apply to `partial`, `language`, `model` and `candidates`. A partial or
final result replaces the whole previous snapshot for the same request.
Rank non-empty transcriptions by non-increasing finite scores in [0, 1].
An empty candidate list means no reading. Each candidate owns its spans.

| Field | V2 rule |
| --- | --- |
| `image` | Required at the top level. Use `null` for ink alone or a page descriptor, even for an image with no aligned spans. |
| `kind`, `chars` | As in v1, a `character` covers one Unicode scalar and a `word` one or more in the exact text. Use zero-based half-open unsigned 32-bit ranges. |
| `ink` | Required array of [v1 ink ranges](recognition-result.md#spans-and-source-ink). Each selects original points on one original stroke. Use `[]` when unavailable. |
| `regions` | Required array of regions on the snapshot's page. Use `[]` when unavailable or when `image` is null. |

At least one array per span must be non-empty. Both can contribute to one
span. A character can share links with another character or a word. Links
can overlap and their order carries no rank. Omit an uncertain alignment,
leave gaps such as spaces, or use `spans: []` for a whole unaligned reading.
Never infer observed strokes from a raster or use predictions as truth.

## Original page coordinates

| Image field | Meaning |
| --- | --- |
| `id` | Opaque local page identifier. Never resolve it as a URL. |
| `revision` | Opaque revision of this exact raster. Change it on replacement, pixel edits, reorientation or rerasterisation. |
| `width`, `height` | Positive unsigned 32-bit dimensions in stored pixels before display rotation. |
| `orientation` | Clockwise rotation in degrees from stored pixels to upright display, one of 0, 90, 180 or 270. |

Both strings must contain a non-whitespace character. Compare all five
fields exactly with the host's current page before following any link.
If the host already baked the rotation into its source raster, use 0 and
the dimensions of that raster. Keep mirrored input transforms in the host.

Each region is an object containing only `polygon`, an array of 3 to 32
vertices. Each vertex is an unsigned 32-bit integer pair `[x, y]` on pixel
edges. In the stored raster, the top left is `[0, 0]`, x increases rightward
and y downward. The bottom right is `[width, height]`. Both outer edges are
valid. The first pixel occupies the box from `[0, 0]` to `[1, 1]`.

List distinct vertices in boundary order, clockwise or counterclockwise.
The last edge closes implicitly. For strict convexity, every other vertex
must lie strictly on the same side of each directed edge, consistently
across the boundary. Reject crossings, repeated points, collinear edges,
zero area and out-of-bounds vertices. Use exact cross products with widened
signed operands. Represent a box by its four corners. Use multiple polygons
for a detached dot, an accent or the pieces of a non-convex highlight.

Map estimates back through padding, resize, crop, deskew, orientation and
page warps before rounding to pixel edges. Sample curved edges as needed.
If a mapping is lost or rounding collapses an outline, omit the affected
link. A CTC peak alone gives no reliable glyph boundary. For PDFs keep
the page index and raster-to-page transform in the host. Keep page bytes,
paths and identifying metadata out of results.

## Validation and persistence

Schema validation covers structure. Also check language syntax, score order,
scalar and point ranges, geometry and source identity. The host tracks
request and ink revisions as in v1. Discard stale updates after either input
changes, even if dimensions and stroke lengths match.

- In [Rust](../../crates/recognizer/src/v2.rs), enable `serde` and deserialize
  into `inkcommons_recognizer::v2::Recognition`. Reading and writing check
  `validate()`. Call `validate_for(ink, image)` with the original optional
  ink and current optional page descriptor before using links.
- In [Julia](../../ml/src/result_v2.jl), use `InkCommonsML.parse_result(json)`
  and `InkCommonsML.result_json(result)` for validated v2 output.
  `InkCommonsML.validate_result(result, stroke_lengths, image)` checks the
  ordered point counts and current descriptor. Use `[]` for absent ink and
  `nothing` for absent image. Julia `stop` maps to JSON `end`.
- The online recogniser and [InkML profile v1](inkml-profile.md) retain
  result v1. Keep v2 outside InkML, including for ink-only v2 snapshots.
  Never drop regions, invent traces or replace the original XML to save v2.

## Examples

- [Ink only](../../schema/examples/recognition-result.v2.ink.json) promotes
  the [partial v1 result](../../schema/examples/recognition-result.partial.json)
  with strokes of nine and five points.
- [Image only](../../schema/examples/recognition-result.v2.image.json) maps
  `été` to a rotated page with a separate accent and overlapping joins.
- [Mixed](../../schema/examples/recognition-result.v2.mixed.json) uses strokes
  of four, one and eight points. The `i` and dot have both kinds of links.
  After an unaligned space, the `e` and combining acute use separate offsets.

## inkcommons-core follow-up

1. Mirror the v2 schema and types alongside v1. Dispatch by version, validate
   before promotion and gate v2 output on consumer support. Keep the current
   online backend and profile reader and writer on v1.
2. Bind page descriptors to local revisions. Retain the original ink, page,
   PDF and viewport mappings. Map scalar offsets with `Array.from(text)` and
   draw every linked polygon and stroke segment. Use exact arithmetic such
   as BigInt for cross products at the full unsigned 32-bit limit.
3. Store standalone v2 results beside their inputs and invalidate on edits.
   Preserve unrecognised annotations. Port the five examples and test stale
   revisions, mixed highlights, invalid geometry and unchanged InkML round trips.

These changes are pending in `inkcommons-core`. No editor change ships here.
