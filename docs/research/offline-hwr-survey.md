# M7.1 · Reading handwriting from images

[Issue #58][issue] · [M7 and RQ6][plan] · **All sources accessed 2026-12-17.**
Each link covers the adjacent statement or table row. Dataset proposals cite
their release and terms inside each entry. Measurements are the authors’
or the project's published results. This review used papers, release
metadata, terms and repository files. No external samples or weights were used.

**Recommendation.** Start with a selected line and a compact convolutional
encoder feeding the shared character decoder. Budget 3 MiB for weights and
alphabet, with warm greedy p95 targets of 150 ms per line on a laptop and
300 ms on a phone. Measure the extra errors
from cropping and ordering separately. A reader who selects an accented
letter should be able to find it on the original page even after deskewing.
That requirement drives the choice of an explicit page-to-line pipeline.

**Scope.** [Proposed ADR 0015][scope] keeps ink authoritative where available.
Its prerequisites for offline implementation are review of this survey and
the ADR, plus M2.4 validation on approved real handwriting. The inputs here
are photos, scans and rasterised PDF pages. [ADR 0002][rust] requires local
Rust preprocessing and inference on native and `wasm32-unknown-unknown`,
Julia training and safetensors exchange. [M7.6][plan] is independent of M7.2–M7.5.

## Published evidence

### What fits a line recogniser?

The pairs below are test character / word error rates (CER / WER) in percent.
Lower is better. A dash means no corresponding figure was established from
the cited experiment. CTC denotes connectionist temporal classification,
LM a language model. Keep the authors’ scoring, training and decoding
conditions with each result. [Our scoring protocol][eval] applies to future
InkCommons runs.

| Line system and conditions | Reported errors | Parameters and inference | Primary source |
| --- | --- | --- | --- |
| CNN, three bidirectional LSTMs, CTC best path, no pretraining or external LM | IAM English 5.47 / 17.93, RIMES French 4.31 / — | IAM 3.2M, 10.77 lines/s on CPU at batch one | [Wick et al., §4.2, tables 1, 4 and 6 row A][wick] |
| Same CTC path with cursive font pretraining, then real lines | IAM 4.99 / 16.85, RIMES 4.25 / — | IAM 3.2M, 11.57 lines/s under the same protocol | [Wick et al., tables 4 and 6 row B][wick] |
| Same pretrained encoder with Transformer decoding and CTC prefix scoring, no external LM | IAM 3.96 / 12.20, RIMES 3.49 / 9.03 | IAM 4.8M, 0.70 lines/s on CPU at batch one | [Wick et al., tables 4–6, row I][wick] |
| Fully convolutional encoder, vertical max pooling, CTC, no external LM | IAM 5.01 / 16.49, RIMES 3.04 / 8.32 | 1.7M, isolated-line time — | [Coquenet et al., figure 8, tables 1, 12–13][van] |
| Gated, depthwise separable CNN with CTC, no LM, lexicon or augmentation | IAM 7.99 / 28.61, RIMES 4.35 / 18.01 | Separate 128 px IAM timing variant with an extra block, 1.4M and 74 ms/sample on V100, batch two | [Coquenet et al., §§IV–V, tables II–IV][gfcn] |
| HTR-VT, CNN features into a Transformer encoder with CTC, no external LM or pretraining | IAM 4.7 / 14.9 | 53.5M, inference — (table 9 times training) | [Li et al., §§3–4, tables 1, 4 and 9][vt] |
| TrOCR Small / Base / Large, pretrained image Transformer and autoregressive text Transformer, synthetic data plus IAM, beam 10, no external LM | IAM CER 4.22 / 3.42 / 2.89 respectively, WER — | 62M / 334M / 558M, 348.4 / 633.7 / 666.8 seconds total for 2,915 lines, timing hardware unspecified in table 5 | [Li et al., tables 4–5 and implementation details][trocr] |
| HTR-JAND distilled student, gated CNN, attention and CTC, preprint | Table III gives IAM 4.59 / 18.54, RIMES 6.22 / 21.99, Bentham 5.13 / 17.01 | Table VII lists the +CL student at 0.75M and 28 ms/line with **4.12** IAM CER. Device unclear. Keep that row separate | [Hamdan et al., tables II, III and VII][jand] |
| Distilled compact CNN with separable and temporal convolutions, static INT8 | IAM 11.23 / 35.5 on 2,915 lines | 0.6M, 0.72 MB, median 1.75 ms/line, one Apple M5 CPU thread | [Handwriting Reader, lite_en project benchmark][lite] |
| Joint English, French and Arabic model, dynamic INT8, additional synthetic fields and mixed lines | IAM CER 12.53, RIMES CER 8.71 | 1.27M, 1.35 MB, median 3.4 ms/line, same M5 setup | [Handwriting Reader, joint project benchmark][lite] |
| POPP Generic, French 1926 census table rows | 7.08 / 19.05, then 4.52 CER after self-training with 2.4M unlabelled rows | — | [POPP project report, recognition pipeline][popp-study] |

**Comparability.** [Wick][wick] uses 6,161 IAM training lines and 2,915
test lines. [HTR-VT][vt] and the [fully convolutional baseline][van] use
6,482 and 2,915. [HTR-JAND][jand] lists 1,861 IAM test lines after
preprocessing. Even with 778 RIMES test lines, training counts differ
between [Wick][wick] (10,171) and [Coquenet][van] (10,532).

**Compact models.** The [Handwriting Reader][lite] numbers are developer
measurements with ONNX Runtime on CPU. The project also offers a browser
demo. [Apple's mobile CNN][apple] takes 48 × 48 images. Its 1 MB CASIA
model gets 87.4% top-1 accuracy on 3,755 isolated Chinese character classes
from online ink. In another [edge deployment study][edge], a single
64 × 64 character forward pass took 18.5 ms on a Raspberry Pi 4
(Cortex-A72, no vectorised kernels). French and English phone line
latency remains an open measurement.

**Assessment.** In [Wick's rows B and I][wick], adding the Transformer
decoder reduces IAM CER by 1.03 percentage points and takes about 16.5
times as long per line at the reported CPU rates.
TrOCR Small would take about 237 MiB at four bytes per parameter
([62M parameters][trocr], excluding packaging). Test the [compact FCN][van]
approach first. Keep CNN–BiLSTM as a control if limited horizontal context
hurts repeated letters or long words. None of these timings establishes
browser latency.

### What changes between a crop and a page?

| Problem | Evidence |
| --- | --- |
| Finding a line | [Grüning et al.][aru] label baseline, separator and other pixels with ARU-Net, then cluster predictions into baselines. They report 0.922 F-value on the complex ICDAR 2017 cBAD track. [The competition][cbad] supplies page bounds there and text regions on the simple track. |
| Extracting the right ink | [Coquenet et al., §6.1 and tables 9–10][van] use a U-Net-like segmenter and crop boxes. On IAM, CER goes from 5.01% on supplied lines to 6.55% for the two-stage paragraph system. Their vertical attention network instead attends to successive rows and applies CTC per line. It gets 4.45% CER and 14.55% WER at 2.7M parameters and 32 ms per paragraph in their experiment. They flag vertically overlapping lines as a limitation. |
| Reading order and layout | [DAN, §§3–5 and tables 4, 7][dan] learns a sequence of text and layout tags with a convolutional encoder and autoregressive Transformer decoder. On **RIMES 2009 pages** it reports 4.54% CER, 11.85% WER, 3.82% layout error rate and 5.8 s/page on one V100. Its **RIMES 2011 lines** score 2.63% CER and 6.78% WER. The releases and units differ. |
| Capture | [IAM][iam] supplies scanned forms. [Das et al., DewarpNet][photo] identify viewpoint, physical page deformation and illumination variation in handheld photos and estimate a dense mapping for rectification. |
| School ruling | [HEMA][grid] describes 8 mm Seyès squares with fine horizontal guides every 2 mm. The [French ministry guide, p. 76][school] places letters on the heavier line and describes 3 and 2.5 mm beginner spacings before 2 mm. |

**Assessment.** A baseline leaves the crop height and ownership of dots and
descenders open. A good crop still leaves reading order open. A wrong order
can give perfect isolated lines and an unusable transcript. Borrow the
[single-column scope and soft ruling cues of M5.2][page]. Camera images
lack its capture neighbours. A single perspective correction can model a
flat page, while a curved sheet may require a local warp as in [DewarpNet][photo].

### What does rendering ink establish for RQ6?

- [InkSight, table 1 and §§3–4][sight] mixes recognition of rendered ink
  and real images with tasks predicting strokes. The authors vary stroke
  width, colour and background and include IAM and RIMES among real OCR
  sources. [TRACE, §3.4][trace] renders IAM online lines with width and
  contrast variation, grid distortion, noise and blur and supplements
  training with 200,000 generated samples. TRACE trains for stroke recovery.
- [Fadeeva et al., §4.5 and table 8][render] train an image-only PaLI
  comparison on rendered MathWriting. With their two-line layout, mean
  LaTeX token error is 13.93% in black and white and 8.07% with time and
  distance encoded in colour. [Park et al., equation 1][brush] instead
  model width, spreading, ink density and edge softness with a speed-based
  pressure proxy.
- **Interpretation.** Use geometry and appearance for the recognition
  image. Reserve time, pen lifts and letter indices for generating truth.
  A scan cannot supply the artificial colour channels. The font experiment
  in [Wick][wick] gives an encouraging but small RIMES change (4.31 to
  4.25 CER). None of these comparisons isolates the effect of training
  on Cursive trajectories and testing on real French or English photos.
  That transfer is the experiment to run.

### Can recovered strokes stand in for observed ink?

[TRACE, table 1][trace] predicts line trajectories parameterised by distance.
On rendered IAM-On test lines its mean L2 dynamic time warping (DTW) loss is
0.02423 against equidistant points and 0.02745 against the original points.
Its IAM offline scans lack reference trajectories. [Wang et al., §4.1 and
table 6][ordered] first predict ordered stroke instances and then points
within each stroke. Their 2026 preprint reports DTW 53 on English CASIA
characters from held-out writers with full point retention. The authors
warn that sampling and preprocessing differ across studies.

[InkSight, §§3–4 and figures 8–9][sight] predicts stroke starts and
coordinates with a vision-language model. On 200 HierText examples, raters
accepted 87% of tracings from Large-i (about 1B parameters) as good or
okay and judged 67% plausibly human. In a different test, an online
recogniser trained on Small-i reconstructions
of IAM scored 7.8% CER on IAM-OnDB, versus 6.1% with real online training
and 4.6% with both. This tests training augmentation.

**M7.6 proposal.** Keep recovery experimental. Drawing a uniform bar from
either end, or adding a dot last, can leave identical pixels. Plausible
paths cannot certify direction, order, timing or pressure. In particular,
[gesture comparison][gesture] scores direction and order separately.
Never present reconstructed motion as observed ink or use it to correct a
learner's gesture. Keep any estimate separate and labelled as inferred.

On held-out paired renders, then approved paired scans, compare original
ink → online, recovered paths → the same frozen online model and image →
M7.4. Use matched line crops, include recovery time and require any text
hint to come from a measured system. Report CER/WER, normalised DTW under
one resampling rule, pen-lift F1, stroke order and direction accuracy,
abstentions and raster overlap. Include reverse bars, retracing and delayed
accents. Test augmentation separately. Pursue inference reuse only for
repeatable gains over direct reading within the same device budget.

## Data and licence review

[Project rules][rules] require maintainer approval **before download or
use, including evaluation**. No entry in the [surveyed register][reg] is
approved. Keep real images, signatures, transcriptions and writer IDs
private. Require consent for contributions and a partner and ethics review
for children's writing. Carry restrictions into model cards and review
redistribution and weight release separately under the [data policy][policy].
[The roadmap][plan] excludes historical recognition as a product goal.
The historical entries below document benchmarks only.

**Reading the terms.** [CC BY 4.0][by] permits reuse including commercial
use, [BY-NC 4.0][nc] restricts use to non-commercial purposes and
[BY-SA 4.0][sa] requires compatible licensing of shared adaptations.
For sharing, preserve credit and notices, link the licence and indicate
changes. These grants cover licensed rights. Check privacy and third-party
rights separately. The use fields below are our assessment of the cited
editions, independent of project approval.

### Existing entries to retain

- [`rimes`][reg] is reviewing. The [complete 2024 deposit][rimes] has
  5,605 fictitious French communications and 12,610 page images under
  [BY-NC 4.0][nc]. Respect the register's non-commercial LM or offline
  comparison scope. The [ICDAR 2011 line deposit][lines] overlaps the
  letters. Its 10,188 / 1,138 / 778 split sums to **12,104**, against
  12,111 images and 12,107 transcripts in the description. Reconcile IDs
  after approval and keep each letter and writer in only one split.
- [`iam-ondb`][reg] is reviewing for non-commercial research. It contains
  whiteboard ink and derived images. The [IAM offline forms][iam] below
  are a different collection. For paired French scans and trajectories,
  [Buffalo][ub] describes copied lines by 200 writers in `ibm-ub-2`.
  [The register][reg] records unknown training, evaluation and commercial
  rights for that candidate and for `ironoff` (French and English words).
  Seek written terms before considering either for M7.6.
- [`inkcommons-synthetic`][reg] covers online ink and is reviewing.
  The MIT engine licence alone does not clear prompt texts, backgrounds
  or a new raster release. Document those inputs and review the image
  edition before generation. Keep derivatives with their source under
  the [evaluation protocol][eval].

### Proposed additions for a later register review

These are [manifest-format][manifest] candidates only. Each `checked` date
applies to the release, licence and any additional source in its notes.
Prioritise IAM and the RIMES line subset for research comparisons. Use CVL
to check English transfer, masking printed examples and tracking repeated
texts separately from writer overlap. No unrestricted contemporary French
school-photo source was established here.

```toml
[[dataset]]
id = "iam-offline"
name = "IAM Handwriting Database 3.0"
url = "https://fki.tic.heia-fr.ch/databases/iam-handwriting-database"
mode = "offline"
languages = ["en"]
status = "candidate"
licence = "research-only"
licence_url = "https://fki.tic.heia-fr.ch/databases/download-the-iam-handwriting-database"
checked = "2026-12-17"
access = "Register with IAM"
writers = "657"
samples = "13,353 labelled lines"
uses = { training = "conditional", evaluation = "conditional", commercial = "prohibited" }
notes = "Non-commercial research only. Cite IAM. Keep writer identities private."

[[dataset]]
id = "rimes-icdar2011-lines"
name = "ICDAR 2011 French Handwriting Recognition Competition, line snippets"
url = "https://zenodo.org/records/10805048"
mode = "offline"
languages = ["fr"]
status = "candidate"
licence = "CC-BY-NC-4.0"
licence_url = "https://creativecommons.org/licenses/by-nc/4.0/legalcode.en"
checked = "2026-12-17"
access = "Public Zenodo deposit"
writers = "Subset count unspecified"
samples = "12,111 images and 12,107 transcripts reported. Split counts total 12,104."
uses = { training = "conditional", evaluation = "conditional", commercial = "prohibited" }
notes = "Non-commercial only. Credit and mark changes. Check IDs and overlap with rimes."

[[dataset]]
id = "cvl"
name = "CVL-Database 1.1"
url = "https://cvl.tuwien.ac.at/research/cvl-databases/an-off-line-database-for-writer-retrieval-writer-identification-and-word-spotting/"
mode = "offline"
languages = ["en", "de"]
status = "candidate"
licence = "research-only"
licence_url = "https://cvl.tuwien.ac.at/research/cvl-databases/an-off-line-database-for-writer-retrieval-writer-identification-and-word-spotting/"
checked = "2026-12-17"
access = "TU Wien CVL distribution and contact page"
writers = "310"
samples = "27 writers copied seven texts and 283 copied five. Six English prompts, one German."
uses = { training = "conditional", evaluation = "conditional", commercial = "prohibited" }
notes = "Non-commercial research only. Cite Kleber et al. Word boxes omit punctuation."

[[dataset]]
id = "read-icdar2017-htr"
name = "READ ICDAR 2017 HTR v1"
url = "https://zenodo.org/records/835489"
mode = "offline"
languages = ["de", "fr", "it"]
status = "candidate"
licence = "CC-BY-4.0"
licence_url = "https://creativecommons.org/licenses/by/4.0/legalcode.en"
checked = "2026-12-17"
access = "Public Zenodo deposit"
writers = "Count unspecified"
samples = "Train-A 50 pages, Train-B 10,000 pages. Test A and B1 share 65 pages, B2 has 57."
uses = { training = "allowed", evaluation = "allowed", commercial = "allowed" }
notes = """
Credit and mark changes. Train-A baselines reviewed, polygons unchecked. Train-B has page text.
Verify language per page. Collection languages from READ section 5.3
https://readcoop.eu/wp-content/uploads/2017/12/READ_3.8_update.pdf
"""

[[dataset]]
id = "cbad-icdar2017"
name = "READ ScriptNet ICDAR 2017 cBAD"
url = "https://zenodo.org/records/835441"
mode = "offline"
languages = ["mul"]
status = "candidate"
licence = "CC-BY-SA-4.0"
licence_url = "https://creativecommons.org/licenses/by-sa/4.0/legalcode.en"
checked = "2026-12-17"
access = "Public Zenodo deposit"
writers = "Count unspecified"
samples = "2,035 annotated pages from nine archives"
uses = { training = "allowed", evaluation = "allowed", commercial = "allowed" }
notes = "Baseline detection. Verify languages. Attribute, mark changes and share adaptations alike."

[[dataset]]
id = "bentham-r0"
name = "Bentham Dataset R0 v1"
url = "https://zenodo.org/records/44519"
mode = "offline"
languages = ["en"]
status = "candidate"
licence = "CC-BY-4.0"
licence_url = "https://creativecommons.org/licenses/by/4.0/legalcode.en"
checked = "2026-12-17"
access = "Separate Zenodo image and PAGE ground-truth archives"
writers = "Several hands in the collection, R0 count unverified"
samples = "Page images with layout and line transcripts, count unspecified in record"
uses = { training = "conditional", evaluation = "conditional", commercial = "unknown" }
notes = """
Metadata says CC BY, description offers research use. Credit and mark changes.
Confirm coverage of both archives and commercial reuse before relying on the grant.
Collection language and hands from Toselli, slide 7
https://www.oeaw.ac.at/fileadmin/Institute/ACDH/pdf/events/ToolGallery11/Presentation_Toselli.pdf
"""

[[dataset]]
id = "popp-generic"
name = "POPP French census 1926, Generic subset v1.0"
url = "https://zenodo.org/records/6581158"
mode = "offline"
languages = ["fr"]
status = "candidate"
licence = "CC-BY-4.0"
licence_url = "https://creativecommons.org/licenses/by/4.0/legalcode.en"
checked = "2026-12-17"
access = "Public Zenodo deposit"
writers = "80"
samples = "3,840 training, 480 validation and 480 test rows"
uses = { training = "allowed", evaluation = "allowed", commercial = "allowed" }
notes = "Credit and mark changes. Protect personal details. Keep double pages together."
```

## Recommendations for M7.2–M7.5

The following design, arithmetic and targets are proposals for [M7][plan].
They make no contract or runtime decision.

### M7.2 · Make a highlight survive the round trip

Preserve [v1 ink results][v1]. Propose a v2 span with the same half-open
Unicode scalar range and an explicit choice of stroke ranges or image regions.
Bind each image result to the original page ID, revision, pixel dimensions
and orientation. Define origin at the top left, x rightward, y downward,
coordinates on pixel edges. Allow multiple polygons per character, shared
regions and gaps. Leave uncertain characters unaligned. For PDFs retain
the page index and raster-to-page transform in the host.

Map CTC frame intervals through the stride, padding, resize, crop and
inverse page warp. Treat peaks as approximate horizontal anchors because
[CTC permits sparse emissions][ctc]. Follow [proposed ADR 0016][forced]
in distinguishing non-blank frame runs from estimated extents. Test
expansion between adjacent anchors against labelled masks before claiming
glyph boundaries. Map sampled edges for curved warps.
Reject stale, non-finite, degenerate or
out-of-bounds regions. Test a rotated `été`, a detached dot, an unaligned
space, decomposed accents and overlapping cursive joins. Follow the
[contract change process][rules] with an ADR, core coordination, version
bump, schema, examples and Rust/Julia validation together.

### M7.3 · Render a paired experiment

Extend the [seeded Rust generator][synth] after approval. Keep the original
ink and its [character labels and pen lifts][augment]. Rasterise each
pen-down run with antialiasing and round caps, including isolated dots.
Keep separate foreground masks, scalar ownership, line polygons, baselines,
page order and transforms. Apply geometry to image and truth together.
Blur, shading and compression affect pixels alone. Check that projecting
the truth back recovers the source marks within one pixel on invertible
fixtures. Record explicit paths, licences, versions, seeds, hashes and
sampled parameters beside [ignored outputs][rules].

For [RQ6][plan], hold text, base hands and training steps fixed while adding
width and opacity variation, paper and ruling, then scan noise and blur,
then photo perspective, shadows and curvature. Hold out hands, prompts,
backgrounds and page templates before rendering. Keep derivatives together.
Compare synthetic-only, approved real-only, mixed and synthetic pretraining
followed by fine-tuning at matched real sample counts. Under [M0.6][eval]
freeze writer-disjoint test manifests, mark unverifiable splits exploratory
and tune only on validation writers. Report strict and lenient CER/WER by
language, corpus, origin, capture type and ruling. Require improvement on
real held-out pages before retaining a more expensive renderer.

### M7.4 · Bound the line model before training

**Runtime evidence.** The [M0.7 convolution control][bench] ran a **1D**
2.688M multiply-accumulate (MAC) workload with greedy CTC. Hand-written
Rust took 0.412 ms warm median in Node for 167,834 Wasm bytes, Burn Flex
0.313 ms for 547,075 bytes after binding generation. The [proposed
ADR 0005][runtime] favours hand-written Rust for the BiLSTM. The control
does not measure 2D image convolutions. [M0.7][bench] also flags Candle's
Rayon dependency and possible native C kernels in tract on AArch64 Linux.

**Proposed first pass.** Use hand-written direct convolutions with reusable
buffers. Compare single-threaded Burn Flex on the identical graph only if
profiling warrants it. Take host-supplied pixels, validate dimensions,
stride, products and allocation caps, convert to greyscale ink intensity,
resize proportionally to 32 pixels high and pad right to a multiple of four.
For overlong inputs return a size error with a recrop option. Never truncate
text. Share this Rust preprocessing with Julia by `ccall` per [ADR 0002][rust].
Keep C/C++, threads, filesystem and network out of the recogniser.

For a 32 × 1,024 line, use zero padding of one pixel for 3 × 3 filters,
bias and ReLU after each hidden convolution. Strides are height × width.
Collapse the unit height, then use four width-preserving 1D convolutions
with dilations 1, 2, 4 and 8, padding twice the dilation on each side.
Use [M3.3's 126 classes][device] including blank for sizing. For kernel
area K, input channels I, output channels O and output area A, count
`(K × I + 1) × O` parameters and `A × K × I × O` dense MACs per layer.
These counts exclude bias additions, activations, resizing and decoding.

| Layer | Output H × W × channels | Parameters | MACs |
| --- | --- | ---: | ---: |
| 3 × 3, stride 2 × 2, one input channel | 16 × 512 × 16 | 160 | 1,179,648 |
| 3 × 3, stride 2 × 2 | 8 × 256 × 32 | 4,640 | 9,437,184 |
| 3 × 3, stride 2 × 1 | 4 × 256 × 64 | 18,496 | 18,874,368 |
| 3 × 3, stride 2 × 1 | 2 × 256 × 96 | 55,392 | 28,311,552 |
| 3 × 3, stride 2 × 1 | 1 × 256 × 128 | 110,720 | 28,311,552 |
| Four 1 × 5 layers, combined | 1 × 256 × 128 | 328,192 | 83,886,080 |
| Linear 1 × 1 head | 1 × 256 × 126 | 16,254 | 4,128,768 |
| **Total** | **256 frames** | **533,854** | **174,129,152** |

Raw FP32 weights take **2,135,416 bytes**. Two buffers each sized for the
largest activation take `2 × 16 × 512 × 16 × 4 = 1 MiB`. Count packing,
input copies, logits and decoder scratch separately. Avoid materialising
all image patches. The graph needs about 65 times the MACs of the
[M0.7 control][bench]. Cache access and kernel shapes make proportional
latency extrapolation unreliable.

Use stable row-wise log-softmax. The [decoder API][decoder] currently
takes an `Ink` and point map. Reuse the non-blank runs exposed by
[forced alignment][runs] before its stroke-specific gap filling.
Separate [search and Viterbi alignment][decode]
from span construction, sharing the alphabet, greedy path, beam, lexicon
and character LM with online recognition. Project aligned frames into v2
regions without fabricating strokes. Mask batch padding. From the
[CTC collapse rule][ctc], a transcript needs at least one frame per label
plus one per adjacent equal pair. For example, `elle` requires five. Count
infeasible examples and test lower width stride if needed.

Train with CTC loss in Julia. Give the CNN its own architecture identifier following
[ADR 0009][format]. Bind pixel conventions, strides, kernel orientation,
tensor layout and alphabet hash to the export. Check seeded asymmetric
filters, borders, odd widths, repeated letters and a trained checkpoint.
Target absolute error ≤ 1e-5 for every logit and log probability and
identical transcripts and frame alignments across Julia, Rust and Wasm.
Run greedy, beam alone, then beam with language resources on identical
scores as in the [online survey][online].

### M7.5 · Segment one selected column first

1. **Prepare a working copy.** For scans and PDF rasters estimate skew
   from text bands. For photos first check contrast and focus, normalise
   illumination and rectify a reliable page quadrilateral. If the page
   curls or corners are missing, permit a manual crop. Preserve the map
   to original pixels throughout.
2. **Estimate ruling and baselines.** Detect long periodic runs in colour
   before greyscale conversion when available. Test several grid spacings
   and phases using the [Seyès guides][school]. Downweight rules only in
   the detection mask. A crossed `t` or blue-ink accent must survive in the
   recognition crop. Compare with plain horizontal projection valleys.
3. **Extract and order.** Link connected components into local baseline
   bands. Follow low-ink seams between bands and expand each crop to
   retain dots, accents and descenders. Order bands top to bottom and read
   each left to right. Return ambiguous columns, marginalia and intersecting
   lines for review. Allow the host to order selected blocks. If merges
   persist, test a small learned baseline and separator mask following
   [Grüning et al.][aru] before considering [paragraph attention][van].
4. **Isolate errors.** On the same pages run reference crops in reference
   order, detected crops in matched reference order and detected crops in
   predicted order. Retain unmatched lines and all insertions and deletions.
   Join lines with one space for [page CER/WER][page]. Report one-to-one
   polygon matches at intersection over union ≥ 0.5, line precision, recall
   and F1, splits, merges, detached-mark recall and inverted pairs among
   matched lines. Use baseline metrics separately for [cBAD][cbad].
   Include empty ruled pages, skipped rows, shadows and crossing ascenders.

### Proposed device targets

[M3.3][device] proposes 512 KiB raw Wasm, 200 KiB gzip, 5 KiB JS, 1 MiB
for model and alphabet and 4 MiB peak linear memory for online recognition.
Its eight-word laptop p95 targets are 100 ms greedy and 400 ms beam.
Phone measurements are pending. Keep those budgets intact for the ink path.

**Proposed limits for a separately loaded image package**, reusing the
[Wasm packaging approach][wasm]. Allow 768 KiB raw Wasm, 300 KiB gzip,
8 KiB JS, 3 MiB for safetensors plus alphabet and 16 MiB peak linear memory
for one line. For segmentation allow no extra weights and 48 MiB peak
linear memory for a 1,536 × 2,048 greyscale page, processing lines serially.
Measure optional LM and lexicon bytes and timing separately.

| Proposed browser workload | Mid-range laptop | Mid-range phone |
| --- | ---: | ---: |
| Cold load from resident bytes through first greedy line, p95 | 350 ms | 750 ms |
| Warm 32 × 1,024 line, greedy p50 / p95 | 75 / 150 ms | 150 / 300 ms |
| Same line, beam 16, up to five results, no LM, p50 / p95 | 300 / 500 ms | 600 / 1,000 ms |
| Warm page segmentation alone, p95 | 350 ms | 750 ms |
| Same page through 12 greedy lines in reading order, p95 | 2 s | 4 s |

These are engineering targets. Benchmark batch one from resident pixels
through parsed results, including copies, preprocessing, decoding and
region mapping. Measure host image/PDF decoding separately. Repeat on
physical devices and native Rust, record hardware, OS, browser, thermal
state, hashes, seeds, sample counts, cold runs, warm-up and peak memory
including host copies. Compare matched eight-word lines with [M3.3][device]
and stratify by pixel width. If over budget, profile the encoder, decoder
and page buffers separately. Try narrower temporal layers or tiled page
processing before trading away accents or changing the decoder.

[issue]: https://github.com/InkCommons/inkcommons-recognition/issues/58 "Accessed 2026-12-17"
[forced]: https://github.com/InkCommons/inkcommons-recognition/blob/807fa1dc8025ed3d7b2a75621b61d3b818843869/docs/adr/0016-ctc-forced-alignment.md "Accessed 2026-12-17"
[runs]: https://github.com/InkCommons/inkcommons-recognition/blob/807fa1dc8025ed3d7b2a75621b61d3b818843869/crates/recognizer/src/decode/align.rs "Accessed 2026-12-17"
[lite]: https://github.com/Smaail0/handwriting-reader/blob/a9dc71bd51c9112dc8dbe4348d2df68f6bedf4a3/README.md "Accessed 2026-12-17"
[edge]: https://www.scitepress.org/Papers/2026/142551/142551.pdf "Accessed 2026-12-17"
[plan]: https://github.com/InkCommons/inkcommons-recognition/blob/f6673858836a564d2d6ab1a314578c2ff23d4c68/ROADMAP.md "Accessed 2026-12-17"
[scope]: https://github.com/InkCommons/inkcommons-recognition/blob/f6673858836a564d2d6ab1a314578c2ff23d4c68/docs/adr/0015-offline-recognition-scope.md "Accessed 2026-12-17"
[rust]: https://github.com/InkCommons/inkcommons-recognition/blob/f6673858836a564d2d6ab1a314578c2ff23d4c68/docs/adr/0002-online-recognition-rust-wasm.md "Accessed 2026-12-17"
[eval]: https://github.com/InkCommons/inkcommons-recognition/blob/f6673858836a564d2d6ab1a314578c2ff23d4c68/docs/evaluation.md "Accessed 2026-12-17"
[page]: https://github.com/InkCommons/inkcommons-recognition/blob/f6673858836a564d2d6ab1a314578c2ff23d4c68/docs/research/page-analysis-survey.md "Accessed 2026-12-17"
[gesture]: https://github.com/InkCommons/inkcommons-recognition/blob/f6673858836a564d2d6ab1a314578c2ff23d4c68/docs/adr/0014-gesture-comparison.md "Accessed 2026-12-17"
[rules]: https://github.com/InkCommons/inkcommons-recognition/blob/f6673858836a564d2d6ab1a314578c2ff23d4c68/AGENTS.md "Accessed 2026-12-17"
[reg]: https://github.com/InkCommons/inkcommons-recognition/blob/f6673858836a564d2d6ab1a314578c2ff23d4c68/data/datasets.toml "Accessed 2026-12-17"
[policy]: https://github.com/InkCommons/inkcommons-recognition/blob/f6673858836a564d2d6ab1a314578c2ff23d4c68/docs/data-policy.md "Accessed 2026-12-17"
[manifest]: https://github.com/InkCommons/inkcommons-recognition/blob/f6673858836a564d2d6ab1a314578c2ff23d4c68/crates/eval/src/manifest.rs "Accessed 2026-12-17"
[v1]: https://github.com/InkCommons/inkcommons-recognition/blob/f6673858836a564d2d6ab1a314578c2ff23d4c68/docs/spec/recognition-result.md "Accessed 2026-12-17"
[synth]: https://github.com/InkCommons/inkcommons-recognition/blob/f6673858836a564d2d6ab1a314578c2ff23d4c68/crates/synth/src/main.rs#L215-L245 "Accessed 2026-12-17"
[augment]: https://github.com/InkCommons/inkcommons-recognition/blob/f6673858836a564d2d6ab1a314578c2ff23d4c68/crates/synth/src/augment.rs "Accessed 2026-12-17"
[bench]: https://github.com/InkCommons/inkcommons-recognition/blob/f6673858836a564d2d6ab1a314578c2ff23d4c68/docs/research/rust-runtime-survey.md "Accessed 2026-12-17"
[runtime]: https://github.com/InkCommons/inkcommons-recognition/blob/f6673858836a564d2d6ab1a314578c2ff23d4c68/docs/adr/0005-inference-runtime.md "Accessed 2026-12-17"
[device]: https://github.com/InkCommons/inkcommons-recognition/blob/f6673858836a564d2d6ab1a314578c2ff23d4c68/eval/reports/m3.3-wasm-budget.md "Accessed 2026-12-17"
[decoder]: https://github.com/InkCommons/inkcommons-recognition/blob/f6673858836a564d2d6ab1a314578c2ff23d4c68/crates/recognizer/src/decode/mod.rs "Accessed 2026-12-17"
[decode]: https://github.com/InkCommons/inkcommons-recognition/blob/f6673858836a564d2d6ab1a314578c2ff23d4c68/docs/adr/0008-ctc-decoding.md "Accessed 2026-12-17"
[format]: https://github.com/InkCommons/inkcommons-recognition/blob/f6673858836a564d2d6ab1a314578c2ff23d4c68/docs/adr/0009-bilstm-ctc-format.md "Accessed 2026-12-17"
[online]: https://github.com/InkCommons/inkcommons-recognition/blob/f6673858836a564d2d6ab1a314578c2ff23d4c68/docs/research/online-hwr-survey.md "Accessed 2026-12-17"
[wasm]: https://github.com/InkCommons/inkcommons-recognition/blob/f6673858836a564d2d6ab1a314578c2ff23d4c68/docs/adr/0010-wasm-package.md "Accessed 2026-12-17"
[wick]: https://arxiv.org/pdf/2110.05909v3 "Accessed 2026-12-17"
[van]: https://arxiv.org/pdf/2012.03868v2 "Accessed 2026-12-17"
[gfcn]: https://arxiv.org/pdf/2012.04961v1 "Accessed 2026-12-17"
[vt]: https://arxiv.org/pdf/2409.08573v1 "Accessed 2026-12-17"
[trocr]: https://arxiv.org/pdf/2109.10282v5 "Accessed 2026-12-17"
[jand]: https://arxiv.org/pdf/2412.18524v1 "Accessed 2026-12-17"
[aru]: https://arxiv.org/pdf/1802.03345 "Accessed 2026-12-17"
[dan]: https://arxiv.org/pdf/2203.12273v4 "Accessed 2026-12-17"
[sight]: https://arxiv.org/pdf/2402.05804v5 "Accessed 2026-12-17"
[trace]: https://arxiv.org/pdf/2105.11559v1 "Accessed 2026-12-17"
[render]: https://arxiv.org/pdf/2402.15307 "Accessed 2026-12-17"
[brush]: https://arxiv.org/pdf/2608.03198v1 "Accessed 2026-12-17"
[ordered]: https://arxiv.org/pdf/2609.02251v1 "Accessed 2026-12-17"
[popp-study]: https://publications.ut-capitole.fr/id/eprint/52094/1/gay_52094.pdf "Accessed 2026-12-17"
[apple]: https://machinelearning.apple.com/research/handwriting "Accessed 2026-12-17"
[cbad]: https://zenodo.org/records/835441 "Accessed 2026-12-17"
[iam]: https://fki.tic.heia-fr.ch/databases/iam-handwriting-database "Accessed 2026-12-17"
[photo]: https://openaccess.thecvf.com/content_ICCV_2019/papers/Das_DewarpNet_Single-Image_Document_Unwarping_With_Stacked_3D_and_2D_Regression_ICCV_2019_paper.pdf "Accessed 2026-12-17"
[grid]: https://www.hema.com/fr-fr/papeterie/cahiers-carnets/cahiers "Accessed 2026-12-17"
[school]: https://eduscol.education.gouv.fr/sites/default/files/document/guide-pour-enseigner-la-lecture-et-l-ecriture-au-cp-67854.pdf#page=76 "Accessed 2026-12-17"
[by]: https://creativecommons.org/licenses/by/4.0/legalcode.en "Accessed 2026-12-17"
[nc]: https://creativecommons.org/licenses/by-nc/4.0/legalcode.en "Accessed 2026-12-17"
[sa]: https://creativecommons.org/licenses/by-sa/4.0/legalcode.en "Accessed 2026-12-17"
[rimes]: https://zenodo.org/records/10812725 "Accessed 2026-12-17"
[lines]: https://zenodo.org/records/10805048 "Accessed 2026-12-17"
[ub]: https://www.buffalo.edu/cubs/research/datasets.html "Accessed 2026-12-17"
[ctc]: https://www.cs.toronto.edu/~graves/icml_2006.pdf "Accessed 2026-12-17"
