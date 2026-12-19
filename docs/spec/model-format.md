# BiLSTM-CTC model format v1

[ADR 0009](../adr/0009-bilstm-ctc-format.md) defines the exchange between
`InkCommonsML.save_model` and `inkcommons_recognizer::CtcRecognizer::from_bytes`.
The host provides two local files. Recognition never writes to the input ink.

## Files

- `NAME.safetensors` starts with a little-endian unsigned 64-bit JSON byte
  length, then a UTF-8 JSON object padded with ASCII spaces to a multiple
  of eight bytes, then contiguous little-endian float32 data. Each tensor
  has `dtype` equal to `F32`, an integer `shape` and a half-open pair of
  `data_offsets` in bytes relative to the data start. Values must be finite.
  No gaps, overlapping ranges, extra tensors or trailing data are allowed.
- `NAME.alphabet.txt` uses the [decoder format](../architecture.md#files-supplied-with-a-model).
  The Julia writer emits UTF-8, LF after every entry, one unique scalar per
  line plus one literal `<blank>` line, in projection order. Preserve spaces,
  case, accents and exact bytes. Blank can occupy any column.

## Header

The safetensors `__metadata__` object maps strings to strings. All of these
fields are required. The loader ignores additional metadata.

| Key | Value |
| --- | --- |
| `architecture` | `bilstm-ctc-v1` |
| `layers`, `hidden` | Layer count L (1–16) and units per direction H (1–1024), default 3 and 64 |
| `inputs`, `classes` | 3 and alphabet length C including blank (2–4096) |
| `features_version` | 1, for [Δx, Δy, stroke_start](../adr/0007-line-features-v1.md), or 2, the same with the first row starting from a virtual pen origin ([ADR 0035](../adr/0035-start-offset-features.md)) |
| `step`, `baseline`, `slant` | Finite decimal Float32 parameters, step positive. Defaults 0.05, 0, 0 |
| `alphabet_sha256` | Lowercase hex SHA-256 of the entire alphabet file, including line endings |
| `id`, `version` | Non-empty model identity and revision copied into each recognition |
| `languages` | Non-empty comma-separated BCP 47 tags without spaces |
| `training_commit` | Source revision used to train, or `untrained` for random fixtures |

One optional key is defined. Its absence means the value is not recorded.

| Key | Value |
| --- | --- |
| `mark_order` | `off`, `strokes` or `split`: the [delayed-mark mode](delayed-marks.md) applied to the training ink ([ADR 0027](../adr/0027-mark-order-metadata.md)). The runtime does not read it yet |

## Arrays and forward pass

Matrices use row-major order with the input index varying fastest. Julia
writes the transpose of each column-major matrix while retaining its logical
shape in the header. For every zero-based layer `i` and each `dir` in
`forward`, `backward`, use the first three tensors below. D is 3 for the
first layer and 2H thereafter. There are exactly 6L + 2 tensors.

| Key | Shape | Meaning |
| --- | --- | --- |
| `i.dir.Wi` | [4H, D] | Input weights |
| `i.dir.Wh` | [4H, H] | Recurrent weights |
| `i.dir.bias` | [4H] | Single gate bias |
| `head.weight` | [C, 2H] | Output projection |
| `head.bias` | [C] | Output bias |

Start each direction with zero hidden and cell states. At each frame
split `Wi x + Wh h_prev + bias` into four blocks of H, in order
`input, forget, candidate, output`. With elementwise operations,

```text
c = sigmoid(forget) * c_prev + sigmoid(input) * tanh(candidate)
h = sigmoid(output) * tanh(c)
```

Scan backward from the last frame and restore writing order. Concatenate
forward then backward hidden outputs per frame. Project the top layer
with `head.weight x + head.bias` to obtain logits. Subtract the frame's
log-sum-exp to obtain natural log probabilities. Julia uses C × T columns
and Rust uses flat row-major T × C. There is one output per input frame,
so the original preprocessing index map passes directly to decoding.

The CPU loss takes one-based target indices. Pass the alphabet's blank
index explicitly if blank is not last. Only the loss temporarily moves
blank to the last row for Flux. Adjacent repeated labels need a separating
frame. An empty target trains on the all-blank path.

## Limits and checks

The reference implementation limits the header and alphabet to 64 KiB
each, the tensor payload to 64 MiB and each encoder activation buffer to
64 MiB. The latter requires `T × max(2H, C) ≤ 2^24`. Preprocessing and
[decoder costs](../architecture.md#cost) apply separately.

Run `./scripts/check-julia.sh` from the repository root. CI generates a
three-layer, 64-unit model with five classes, nonzero random biases and
a synthetic multi-stroke line with non-default preprocessing. The ignored
`target/parity/parity.json` records seeds, versions, input points, offsets,
features, model digest and both reference arrays. Rust compares every
value to Flux within 1e-5 absolute and checks decoded texts, scores and
spans. The fixture contains no personal ink or trained weights. It measures
numerical agreement only.
