# 0021 · Convolutional image line model exchange v1

- Status: accepted (2026-12-24, maintainer decision) (amended for strip-ctc-v2, M7.7b)
- Date: 2026-12-17
- Task: [M7.4 · #61](https://github.com/InkCommons/inkcommons-recognition/issues/61)

## Context

[ADR 0015](0015-offline-recognition-scope.md) calls for a local recognizer
for selected lines. [M7.3](../datasets/inkcommons-synthetic-images.md)
provides RGB images with varying paper, camera pose and pen settings.
A small convolutional network can share the online alphabet and decoder.
Its features and tensors need their own identifier to prevent an online
loader from accepting an incompatible checkpoint.

## Decision

Use `strip-ctc-v1` for one complete, upright line. The host decodes the
image and supplies packed row-major RGB8 bytes and a v2 image source
with orientation zero, width 1–4096 and height 1–512 pixels. Aim for
a lowercase x-height around 14 pixels. No resizing or page segmentation
is included. [Rust](../../crates/recognizer/src/offline/features.rs)
computes the training and inference features.

### rgb-strip-v1

1. Measure intensity as red plus green in each pixel. Divide by the
   maximum in its 24 × 24 tile, floored at one. Start tiles at the top
   left and clip to the image. Use weight `clamp(3 × (0.62 − ratio), 0, 1)`.
2. Fit `y = a x + b` to pixel indices with these weights. Use row-major
   f64 sums, slope denominator `max(1, Σwx² − (Σwx)² / Σw)` and numerator
   `Σwxy − Σwx Σwy / Σw`. Clamp the slope to ±0.2 and fit the intercept
   through the weighted centroid. Repeat once with residuals at most
   11 pixels in absolute value. A zero-mass pass keeps the previous
   fit, initially zero.
3. At each x take 64 pixels starting at `round(a x + b) − 32`, with
   halves rounded away from zero. Pad outside the raster with zero
   weight. Average 2 × 2 blocks of f32 weights. A frame concatenates
   two adjacent pooled columns, left first and top to bottom. There
   are `ceil(width / 4)` frames with right zero padding.

### Model pair

Reuse [the online file conventions](../spec/model-format.md) for UTF-8
alphabet lines, SHA-256 binding, safetensors, model identity and limits.
The final alphabet entry is `<blank>`. Require the string metadata
`architecture=strip-ctc-v1`, `features=rgb-strip-v1`, `classes` (decimal C,
2–4096), `alphabet_sha256`, `id`, `version`, `languages` (comma-separated
BCP 47 tags) and `training_commit`. Accept exactly these ten finite
little-endian F32 tensors, in row-major order.

| Prefix | .weight | .bias |
| --- | --- | --- |
| conv0 | [80, 192] | [80] |
| conv1, conv2, conv3 | [80, 240] each | [80] each |
| head | [C, 80] | [C] |

Each convolution concatenates previous, current and next frames with
zeros beyond either end, applies the matrix, adds the bias and applies
ReLU. Stride and dilation are one. Julia folds training batch statistics
into each matrix and bias. The head applies one affine map per frame.
Apply log-softmax across classes, then [shared CTC decoding](0008-ctc-decoding.md).
Use the greedy path or the Viterbi path for each beam candidate.

### Consequences

The API returns [v2](0020-recognition-result-v2.md) with no ink links.
Each nonblank run `[i,j)` gives a full-height rectangular highlight
from x = 4i to x = min(4j, width) on original pixel edges. This marks
emission evidence, including spaces. It does not estimate a tight glyph
outline. A host supplying a crop must retain its mapping to the page
and keep the crop identity and revision current. Existing online
formats and InkML are unchanged.

The [experiment](../../eval/reports/m7.4-offline-baseline.md) measures
this fixed scale, limited context and synthetic domain. A different
strip or network layout needs a new identifier.

## Amendment 1 · strip-ctc-v2 (M7.7b, 2026-12-18)

[M7.7](../../eval/reports/m7.7-online-offline-fusion.md) found that the
nine-frame receptive field of `strip-ctc-v1` (36 px, about 2.5 x-heights)
cannot see whole letters with their capitals and accents. `strip-ctc-v2`
keeps the `rgb-strip-v1` features, the file conventions, the head and the
decoding above, and changes only the convolution stack:

| Prefix | .weight | .bias | Dilation |
| --- | --- | --- | ---: |
| conv0 | [96, 192] | [96] | 1 |
| conv1 | [96, 288] | [96] | 1 |
| conv2, conv3 | [96, 288] each | [96] each | 2 |
| conv4, conv5 | [96, 288] each | [96] each | 4 |
| head | [C, 96] | [C] | |

Exactly fourteen tensors. With dilation d, a convolution concatenates the
frames i − d, i and i + d, in that order, with zeros beyond either end of
the line, then applies the matrix, the bias and ReLU. The receptive field is
29 frames (116 px). With C = 133 the model has 170,149 F32 parameters
(680,596 bytes). The layout is fixed by the identifier; there is no
dilation metadata. Loaders reject a v2 file labelled v1 and the reverse
through the tensor count and shapes. `strip-ctc-v1` is unchanged.
