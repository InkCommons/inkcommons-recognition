# 0020 · Recognition result v2 for ink and images

- Status: accepted (2026-12-24, maintainer decision)
- Date: 2026-12-17
- Task: [M7.2 · #59](https://github.com/InkCommons/inkcommons-recognition/issues/59)

## Context

[Result v1](0003-recognition-result-v1.md) requires ink for every alignment.
A scan has no observed strokes. A rendering can have both the original ink
and an image. The [offline survey](../research/offline-hwr-survey.md)
requires a highlight to survive cropping, rotation and deskewing, including
detached marks. [ADR 0015](0015-offline-recognition-scope.md) keeps ink
authoritative when available.

## Decision

Propose [result v2](../spec/recognition-result-v2.md) alongside v1. Keep the
candidate, confidence, Unicode scalar and snapshot rules. Each span carries
two arrays, `ink` and `regions`. At least one must contribute a link. Keeping
both on the same span lets an editor highlight the same character in two
views without matching independent alignments or inventing pen motion.

Bind at most one original raster to a snapshot by local page ID, revision,
pixel dimensions and orientation. One request per page avoids ambiguous
coordinates. Represent boxes and tilted regions uniformly as convex polygons
on integer pixel edges. Bounded vertex counts and exact integer tests keep
validation predictable on WebAssembly. Split complex outlines into pieces.
Highlights are estimates, with no claim of pixel-accurate segmentation.

The v2 reader promotes v1 losslessly. The v2 writer always emits version 2.
Keep online output and [InkML profile v1](0006-inkml-profile-v1.md) on result
v1. The profile binds one reading to physical traces and has no page binding.
Store v2 separately with its source revision. Never strip regions to fit a
profile or rewrite a trace.

## Consequences

- Hosts retain the inverse mapping through image preprocessing, including
  the PDF page mapping, and invalidate results on source changes.
- Existing ink callers can continue using v1. A v1-only consumer must reject
  v2 and preserve the original document.
- Coordinate the [inkcommons-core follow-up](../spec/recognition-result-v2.md#inkcommons-core-follow-up)
  before enabling v2 exchange. This decision adds no image decoder, inference
  backend or new InkML persistence format.
