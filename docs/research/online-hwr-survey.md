# Online handwriting recognition for French and English

[M0.2 · Issue #1][issue] · **All sources accessed 2026-12-17.** Each link cites
the statement or table row it accompanies. Repository sources refer to the
[M0.2 starting revision][plan]. The results below come from the cited authors.
We did not run any models or use any datasets for this survey.

**Recommendation for M2.2.** Start with three bidirectional LSTM layers of
64 units per direction, character CTC and a greedy decoder on completed lines.
Budget **1 MiB for FP32 weights**. On English lines, [Carbune et al., table 2][carbune]
report nearly identical errors for a three-layer point model and a five-layer
curve model. Points also let us reuse the [Rust resampler][resample]. Our
[proposed comparison](#proposed-baseline-and-comparisons) tests whether that
choice holds for French and for synthetic ink.

## Published evidence

Following [Chrome's terminology][chrome], an *online* recogniser sees the
ordered pen trajectory and an *offline* recogniser sees the finished image.
Either kind can run locally.

### Architectures and measurements

CER and WER denote character and word error rates. Lower is better. Keep the
authors' splits, scoring units and decoding conditions attached to each number.
A dash means the cited source gives no corresponding numeric measurement.
The [InkCommons scoring draft][eval] defines our own comparison protocol.

| Recogniser | Training and evaluation | Reported result | Model size | Inference time | Source |
| --- | --- | --- | --- | --- | --- |
| BiLSTM + connectionist temporal classification (CTC), points vs curves | IAM-OnDB English, 5,363 training lines and 3,859 test lines | 3 × 64 points, 4.03% CER. 5 × 64 curves, 4.02% CER | Layer widths only | — | [Carbune et al. 2020][journal], [§4.1, table 2][carbune] |
| Same study, 5 × 64 curves, decoder ablation | Same IAM-OnDB split | Without extra scoring functions, 5.9% CER and 18.6% WER. With them, 4.0% and 10.6% | Layer widths only | — | [Carbune et al., §§2.5, 4.1, table 3][carbune] |
| Xournal++ HTR, 3 × 128 BiLSTM + CTC | IAM-OnDB English lines and words, 10% of writers held out | Best **validation** CER 5.2% | 3,795,986 bytes for the ONNX file | — | [Model card][xournal] and [file metadata][xsize] |
| Production BiLSTM + CTC, 5 × 224 | Internal Latin training set, 3,293,421 items. Internal English evaluation, 32,645 items | 8.00% CER with curves alone, 6.54% with character n-grams, 6.48% after character classes and word LM | 5,386,170 parameters for Latin | 23 ms mean per English item on a 2.6 GHz Xeon E5-2690 | [Carbune et al., table 9][carbune] |
| Transformer encoder with CTC vs self-attention encoder–decoder | Arabic online handwriting, Online-KHATT sentences and CHAW words, no external language model | Online-KHATT CER / WER fell from 23.89% / 78.17% to 22.88% / 56.48%. CHAW went from 10.83% / 40.68% to 5.70% / 18.45% | — | — | [Alwajih et al., table II and conclusion][arabic] |
| 11-layer Transformer + CTC, no external LM | MathWriting human training split plus synthetic expressions, evaluated on test expressions | 5.49% **LaTeX token** error, 60% exact match | 35M parameters | — | [Gervais et al., §§5.1–5.2, table 6][math] |
| Gboard bidirectional quasi-recurrent network (QRNN), Bézier input | Latin-script mobile deployment, training set unspecified in this account | Google reports 20–40% fewer errors relative to its previous models | One byte per weight after quantisation, total unspecified | — | [Google's Gboard engineering report][gboard] |
| Compact CNN using images rendered from ink | CASIA-OLHWDB 1.0–1.2, about 1M training examples, 3,755 Chinese characters | 87.4% top-1 and 94.5% top-4 isolated-character accuracy | 1 MB | — | [Apple, table 1][applecnn] |

**Interpretation.** Use the [IAM-OnDB decoder ablation][carbune] to motivate
reporting both CER and WER before and after language modelling. The 4.03%
point result leaves open how well greedy decoding will work with fewer
features. The [Xeon timing][carbune] covers a different
model and input distribution. The [Gboard report][gboard] describes a QRNN,
so we cannot assign the paper's BiLSTM timing or parameter count to that app.

**Alternatives.** A [Transformer][transformer] uses self-attention across
positions. Full attention scores every pair of input steps. Its autoregressive
decoder generates one token at a time, whereas an encoder with a CTC head can
produce all frame scores together [as in the Arabic comparison][arabic].
A [Conformer][conformer] adds local convolution to attention. Gulati et al.
report 10.3M parameters and 2.7% / 6.3% WER without an external LM on
LibriSpeech test-clean / test-other (tables 1–2). This is **speech evidence**.
We have no verified on-ink latency or French/English handwriting result for
that architecture in these sources.

### What the encoder receives

| Representation | Evidence | Proposed test for InkCommons |
| --- | --- | --- |
| Raw points | [InkML][inkml] records traces with channels such as position, time and force. Our [point type][ink] keeps time and pressure optional. | Keep every original sample. Use normalised absolute positions with a stroke-start bit as a control for the delta model. |
| Resampled deltas | The “raw” model in [Carbune et al., §2.1.1][carbune] actually resamples at 0.05 normalised units, then uses Δx, Δy, Δt, pen state and stroke start. [Xournal++ HTR][xournal] uses just Δx, Δy and stroke start. | Start with the three channels. Preserve the displacement to each new stroke without interpolating across the pen lift. Test dots, delayed accents and crossbars. |
| Cubic Bézier curves | [Carbune et al., §2.1.2][carbune] fit multiple points per curve. Ten features encode displacement, control geometry, timing and pen state. This shortens the sequence. | Compare fitting cost plus inference time against point resampling. Retain the source point ranges for each curve to support [ink annotations][arch]. |
| Time and pressure | [OnlineHTR][onlinehtr] includes Δt. [Pointer Events §5.1][pointer] specifies pressure 0.5 during active input on hardware without pressure support. | Add Δt and pressure separately with availability masks. Test missing channels explicitly. A constant 0.5 alone cannot establish that the device measures force. |

### Decoding and confidence

[Graves et al., §§3–4][ctc] define CTC over paths of labels and blanks. Merge
adjacent identical labels first, then remove blanks. For example, `l l` becomes
`l` and `l blank l` becomes `ll`. Greedy decoding takes the best label at each
step. The most probable transcript can differ because its probability sums
over all paths that collapse to it. The forward recursion computes that sum
for a given transcript.

[Hannun et al., algorithm 1][prefix] describe prefix beam search for speech
CTC. Maintain two probability sums per text prefix, one ending in blank and
one ending in a label. Combine paths before pruning to the best prefixes.
A lexicon can disallow completed words. A language model (LM) instead weights
continuations. [Carbune et al., §2.5][carbune] combine character 7-grams,
word trigrams and character-class scores for handwriting. A neural alternative
uses recurrent state to represent history. [Mikolov et al.][rnnlm] compare
recurrent and backoff n-gram LMs by rescoring speech recognition lists.

**Our M2.3 proposal.** Rank distinct strings by
`S(y) = log P_CTC(y | ink) + α log P_LM(y) + β word_count(y)`.
Tune α and β on validation writers. First compare greedy, beam alone, then
beam with a pruned character LM. Test a lexicon separately with an escape for
unknown words such as names. Try neural rescoring only if the correct reading
often survives in the beam and the extra weights and runtime fit the budget.
Rescoring cannot recover a pruned string.

For candidate ranking, recompute the [CTC forward sum][ctc] for each retained
string and use `exp(S(y) − max S) / Σz exp(S(z) − max S)` over that list.
This measures relative support within one result, as in the
[current score contract][score]. Even a poor singleton gets 1. For a
user-facing probability of exact line correctness, fit a logistic calibration
on held-out writers using length-normalised log CTC probability and the
top-two score gap, with a separate indicator for a missing runner-up. Check
predicted against observed accuracy by confidence bin and language. This is
a proposal informed by [IBM's handwriting rejection study][confidence] and
[Guo et al. on calibration][calibration].

## Engines and platform interfaces

These are published capabilities and terms. Language lists describe the
documented products. Check the installed version, model and language before
benchmarking. [ADR 0002][adr] and the [integration plan][arch] keep external
engines outside the default recogniser.

| Engine or interface | Input, languages and execution | Licence and deployment boundary |
| --- | --- | --- |
| [OnlineHTR][onlinehtr] and [Xournal++ HTR][xournal] | Local stroke models trained on English IAM-OnDB. On notes by seven writers, Xournal++ reports 28.5% case-insensitive CER with greedy decoding and 27.1% with beam plus word list. | OnlineHTR code is MIT. The Xournal++ card lists MIT for code and weights and flags separate IAM-OnDB terms. Treat both as research references pending data review. |
| [Tesseract][tess] | Local image OCR only. Using it on ink requires rendering. [English and French trained data][tessdata] are available. | Apache-2.0 for the cited engine and trained data. Exclude from trajectory comparisons. |
| [Google ML Kit Digital Ink][mlkit] | Android and iOS stroke API. Offline after model download, [around 20 MB per language on Android][mlpack]. 300+ languages including [French and English][mllang]. | [Google ML Kit terms][mlterms] restrict extraction. Google says inputs and results stay local, while usage and performance metrics go to Google. |
| [Apple Pencil Scribble][apple] | On-device handwriting entry in iPadOS text fields, including [French and English][applelang]. | Apple platform feature under [Apple SDK agreements][appleterms]. Use for an interaction comparison. The cited interface describes live text entry and gives no stored-stroke replay procedure. |
| [Windows Ink][windows] | `InkRecognizerContainer` converts strokes into ranked text candidates using installed language packs. Microsoft [lists French and English recognisers][winlang]. [Enumerate installed recognisers][winget] at runtime. | [Windows platform licence][winterms]. Local installed engine. Verify disconnected operation on the target build before promising offline support. |
| MyScript iink | [Native SDK][mysdk] and [cloud API][myweb] list French and English. The [REST request][myrest] sends stroke coordinates to a server. | [Commercial contracts][myscript] cover native per-device licences or cloud requests. [Native licence management][mylic] documents a 30-day grace period before connectivity becomes mandatory. |
| Browser Handwriting Recognition API | [Chrome documents][chrome] offline stroke recognition on ChromeOS with English text and a gesture model. [Query support][wicg] for the requested language before creating a recogniser. | The [WICG draft][wicg] is under the W3C Community Contributor License Agreement. It is not a W3C standard. Treat the underlying recogniser as platform-specific. |

**Comparison choice.** Use [ML Kit][mlkit] first for an optional mobile
comparison on identical lines in each language, with matching language hints
and no preceding text. Record model downloads and telemetry separately. Use
[Windows Ink][windows] as a second check where the packs exist. Only test
[MyScript cloud][myrest] with explicit consent and permission to transfer
those samples. Keep [browser recognition][chrome] optional even on ChromeOS.
These are proposals for [M4.3][plan], with no SDK or service dependency in M2.

## Public datasets and register links

All IDs below have candidate status in the [surveyed register][registry].
These are leads for [M0.3][plan]. Publication does not establish access,
training or redistribution rights. [Maintainer approval][rules] must precede
any download or use. The last column gives our proposed use after approval.

| Register ID | Published scope | Proposed use |
| --- | --- | --- |
| [`iam-ondb`][id-iam] | [Carbune et al., §4.1][carbune] describe English lines by 221 writers and the standard split. | Closest English line comparison. Report any split or scoring deviations. |
| [`ironoff`][id-iron] | [Viard-Gaudin et al.][iron] describe [paired ink and images][ironabstract]. A [secondary inventory, p. 3][ironlang] lists French and English words. | French word and character checks. A separate French line set is still needed. |
| [`brush`][id-brush] | [Brown's BRUSH page][brown] describes 27,649 stroke samples from 170 writers with sentence and point labels. Its non-commercial conditions extend to trained models. | Review model-release compatibility first. Potential alignment checks. |
| [`deepwriting`][id-deep] | [ETH][eth] describes segmented handwriting from 294 writers including IAM-OnDB material. | Check writer and sample overlap before combining splits. |
| [`unipen`][id-uni] | [Guyon et al.][unipen] describe an online benchmark and exchange format with character, word and sentence segmentation. | Identify the exact subset, languages and distributor before comparison. |
| [`online-khatt`][id-khatt] | [Alwajih et al.][arabic] describe 10,040 Arabic sentences from 623 writers. | Later right-to-left evaluation. |
| [`casia-olhwdb`][id-casia] | [CASIA][casia] separates online Chinese characters (1.x) and text lines (2.x). | Later script coverage. |
| [`mathwriting`][id-math] and [`crohme`][id-crohme] | [MathWriting][math] includes human and synthetic mathematics. [CROHME][crohme] provides formula strokes with LaTeX and MathML. | Region detection in M5.2. Keep these out of prose CER. |

The [register][registry] also lists [`rimes`][id-rimes] as image-only and
[`inkcommons-synthetic`][id-synth] as our planned French/English source.
Keep synthetic results separate and review the source texts under
[the data milestones][plan].

## Proposed baseline and comparisons

This is a design estimate for [M2.1–M3.4][plan]. It creates no new contract
or runtime choice.

1. **Input.** Process a copy of one complete line in Rust. Scale to unit
   height with a fallback for flat or single-point ink. [Resample][resample]
   each stroke at 0.05 units. Emit `(Δx, Δy, stroke_start)` with zero initial
   displacement, following the [Xournal++ representation][xournal]. Keep a
   mapping back to trace and point indices. Call this code from Julia via
   `ccall` as required by [ADR 0002][adr].
2. **Model.** Train in Julia with Flux.jl in `ml/`. Stack three 64-unit
   BiLSTMs and concatenate directions at each layer. Project to at most
   160 classes including CTC blank. Reserve space, both cases, accented French
   letters, œ/Œ, digits, apostrophe, hyphen and punctuation. Check coverage
   against the [M0.6 normalisation rules][eval] before fixing the alphabet.
   Reject or resample infeasible training examples where the step count is
   below the label count plus one blank per adjacent repeated pair, a
   consequence of the [CTC collapse rule][ctc].
3. **Runtime.** Export safetensors and check logits and transcripts against
   Julia. Use pure Rust for inference and decoding on native targets and
   `wasm32-unknown-unknown`. The host supplies bytes. Follow [ADR 0002][adr]
   with no C/C++ runtime, threads, filesystem, network or Python. Leave the
   Rust implementation choice to [M0.7][plan]. [Backward recurrence][carbune] needs
   future input, so test full lines first and measure prefix recomputation
   or a forward-only encoder separately for M3.4.

### Weight budget

Using [Flux's LSTMCell matrices and single bias][flux], one direction with
input width `d` and hidden width `h` has `4h(d + h + 1)` parameters.
For the proposed widths, with no projection inside the cells, our count is

| Component | Calculation | Parameters |
| --- | --- | ---: |
| First bidirectional layer | 2 × 4 × 64 × (3 + 64 + 1) | 34,816 |
| Two upper bidirectional layers | 2 × 2 × 4 × 64 × (128 + 64 + 1) | 197,632 |
| Output matrix and bias | (128 + 1) × 160 | 20,640 |
| **Total** | **253,088 × 4 bytes = 1,012,352 bytes (0.97 MiB)** | **253,088** |

Set a **1 MiB raw FP32 weight budget**. One byte per parameter would take
0.24 MiB before scales, biases at higher precision or other metadata. Treat
[quantisation][gboard] as a subsequent accuracy and latency experiment.
Measure the safetensors header, Wasm binary, activation memory, beam and
language resources separately. No browser timing is implied by this estimate.

### What would change the recommendation?

- **Architecture.** With identical training data, writer splits, seeds,
  alphabet and decoder, compare 3 × 64 points against 3 × 64 curves, then
  5 × 64 curves to separate representation from depth. Compare a compact
  Transformer–CTC at a matched weight budget next. Add convolution as a
  Conformer ablation if local stroke detail is a recurring error. Consider
  an autoregressive decoder if [delayed strokes][carbune] and repeated
  letters still account for substantial errors.
- **Generalisation.** Under [M2.4 and RQ1][plan], compare synthetic-only,
  real-only and mixed training across increasing quantities of approved
  real ink. Track [CER and WER by language and corpus][eval], with word and
  line tests separate. Inspect accent, apostrophe and name errors before
  adopting a dictionary.
- **Deployment.** Compare greedy and beam results on the same saved logits.
  On phone and laptop, report cold load, warm median and p95 milliseconds
  per line by point count, plus peak memory and bytes transferred. Promote
  a larger model only for a reproducible error reduction that fits the
  [M3.3 device budgets][plan].

**Open questions.** Which writer-disjoint French lines can M0.3 clear for
evaluation and release of derived weights? Does a shared alphabet fit 159
nonblank symbols after M0.6? What latency and memory limits should M3.3 set
for completed lines and M3.4 for partial input?

[issue]: https://github.com/InkCommons/inkcommons-recognition/issues/1 "Accessed 2026-12-17"
[plan]: https://github.com/InkCommons/inkcommons-recognition/blob/bf84b08aa96cc2f6422b251ea5acaf8cd1594473/ROADMAP.md "Accessed 2026-12-17"
[adr]: https://github.com/InkCommons/inkcommons-recognition/blob/bf84b08aa96cc2f6422b251ea5acaf8cd1594473/docs/adr/0002-online-recognition-rust-wasm.md "Accessed 2026-12-17"
[arch]: https://github.com/InkCommons/inkcommons-recognition/blob/bf84b08aa96cc2f6422b251ea5acaf8cd1594473/docs/architecture.md "Accessed 2026-12-17"
[eval]: https://github.com/InkCommons/inkcommons-recognition/blob/bf84b08aa96cc2f6422b251ea5acaf8cd1594473/docs/evaluation.md "Accessed 2026-12-17"
[rules]: https://github.com/InkCommons/inkcommons-recognition/blob/bf84b08aa96cc2f6422b251ea5acaf8cd1594473/AGENTS.md "Accessed 2026-12-17"
[registry]: https://github.com/InkCommons/inkcommons-recognition/blob/bf84b08aa96cc2f6422b251ea5acaf8cd1594473/data/datasets.toml "Accessed 2026-12-17"
[ink]: https://github.com/InkCommons/inkcommons-recognition/blob/bf84b08aa96cc2f6422b251ea5acaf8cd1594473/crates/recognizer/src/ink.rs "Accessed 2026-12-17"
[score]: https://github.com/InkCommons/inkcommons-recognition/blob/bf84b08aa96cc2f6422b251ea5acaf8cd1594473/crates/recognizer/src/result.rs "Accessed 2026-12-17"
[resample]: https://github.com/InkCommons/inkcommons-recognition/blob/bf84b08aa96cc2f6422b251ea5acaf8cd1594473/crates/recognizer/src/preprocess.rs "Accessed 2026-12-17"
[carbune]: https://arxiv.org/pdf/1902.10525 "Accessed 2026-12-17"
[journal]: https://link.springer.com/article/10.1007/s10032-020-00350-4 "Accessed 2026-12-17"
[xournal]: https://huggingface.co/PellelNitram/xournalpp-htr-online-htr "Accessed 2026-12-17"
[xsize]: https://huggingface.co/api/models/PellelNitram/xournalpp-htr-online-htr/tree/8617596afc7e01f3052a28d4dd5e1583873089a8 "Accessed 2026-12-17"
[arabic]: https://thesai.org/Downloads/Volume13No5/Paper_102-Transformer_based_Models_for_Arabic_Online_Handwriting.pdf "Accessed 2026-12-17"
[math]: https://arxiv.org/pdf/2404.10690 "Accessed 2026-12-17"
[gboard]: https://research.google/blog/rnn-based-handwriting-recognition-in-gboard/ "Accessed 2026-12-17"
[applecnn]: https://machinelearning.apple.com/research/handwriting "Accessed 2026-12-17"
[transformer]: https://arxiv.org/pdf/1706.03762 "Accessed 2026-12-17"
[conformer]: https://arxiv.org/pdf/2005.08100 "Accessed 2026-12-17"
[inkml]: https://www.w3.org/TR/InkML/ "Accessed 2026-12-17"
[pointer]: https://www.w3.org/TR/pointerevents2/ "Accessed 2026-12-17"
[ctc]: https://www.cs.toronto.edu/~graves/icml_2006.pdf "Accessed 2026-12-17"
[prefix]: https://arxiv.org/pdf/1408.2873 "Accessed 2026-12-17"
[rnnlm]: https://www.isca-archive.org/interspeech_2010/mikolov10_interspeech.pdf "Accessed 2026-12-17"
[confidence]: https://research.ibm.com/publications/confidence-modeling-for-handwriting-recognition-algorithms-and-applications "Accessed 2026-12-17"
[calibration]: https://arxiv.org/pdf/1706.04599 "Accessed 2026-12-17"
[flux]: https://github.com/FluxML/Flux.jl/blob/master/src/layers/recurrent.jl#L362-L374 "Accessed 2026-12-17"
[onlinehtr]: https://github.com/PellelNitram/OnlineHTR "Accessed 2026-12-17"
[tess]: https://github.com/tesseract-ocr/tesseract "Accessed 2026-12-17"
[tessdata]: https://github.com/tesseract-ocr/tessdata "Accessed 2026-12-17"
[mlkit]: https://developers.google.com/ml-kit/vision/digital-ink-recognition "Accessed 2026-12-17"
[mlpack]: https://developers.google.com/ml-kit/vision/digital-ink-recognition/android "Accessed 2026-12-17"
[mllang]: https://developers.google.com/ml-kit/vision/digital-ink-recognition/base-models "Accessed 2026-12-17"
[mlterms]: https://developers.google.com/ml-kit/terms "Accessed 2026-12-17"
[apple]: https://www.apple.com/newsroom/2020/06/ipados-14-introduces-new-features-designed-specifically-for-ipad/ "Accessed 2026-12-17"
[applelang]: https://www.apple.com/ios/feature-availability/#apple-pencil-scribble "Accessed 2026-12-17"
[appleterms]: https://developer.apple.com/support/terms/ "Accessed 2026-12-17"
[windows]: https://learn.microsoft.com/en-us/windows/apps/design/input/convert-ink-to-text "Accessed 2026-12-17"
[winlang]: https://learn.microsoft.com/en-us/windows/win32/tablet/using-the-recognizers-collection "Accessed 2026-12-17"
[winget]: https://learn.microsoft.com/en-us/uwp/api/windows.ui.input.inking.inkrecognizercontainer.getrecognizers "Accessed 2026-12-17"
[winterms]: https://www.microsoft.com/content/dam/microsoft/usetm/documents/windows/11/oem-%28pre-installed%29/UseTerms_OEM_Windows_11_English.pdf "Accessed 2026-12-17"
[myscript]: https://developer.myscript.com/pricing/ "Accessed 2026-12-17"
[mylic]: https://developer.myscript.com/support/on-device/on-device-license-management/ "Accessed 2026-12-17"
[mysdk]: https://developer.myscript.com/docs/sdk/4.5/recognition-capabilities/text-languages/ "Accessed 2026-12-17"
[myweb]: https://developer.myscript.com/docs/cloud/4.5/recognition-capabilities/text-languages/ "Accessed 2026-12-17"
[myrest]: https://developer.myscript.com/docs/cloud/4.5/rest/architecture/ "Accessed 2026-12-17"
[wicg]: https://wicg.github.io/handwriting-recognition/ "Accessed 2026-12-17"
[chrome]: https://developer.chrome.com/docs/web-platform/handwriting-recognition "Accessed 2026-12-17"
[iron]: https://doi.org/10.1109/ICDAR.1999.791823 "Accessed 2026-12-17"
[ironabstract]: https://eurekamag.com/research/108/249/108249358.php "Accessed 2026-12-17"
[ironlang]: https://www.scitepress.org/PublishedPapers/2020/88043/88043.pdf#page=3 "Accessed 2026-12-17"
[brown]: https://dsd.cs.brown.edu/ "Accessed 2026-12-17"
[eth]: https://ait.ethz.ch/deepwriting "Accessed 2026-12-17"
[unipen]: https://www.ai.rug.nl/~lambert/papers/unipen-icpr-1994.pdf "Accessed 2026-12-17"
[crohme]: https://www.cs.rit.edu/~dprl/software.html "Accessed 2026-12-17"
[casia]: https://www.nlpr.ia.ac.cn/databases/handwriting/Download.html "Accessed 2026-12-17"
[id-iron]: https://github.com/InkCommons/inkcommons-recognition/blob/bf84b08aa96cc2f6422b251ea5acaf8cd1594473/data/datasets.toml#L15 "Accessed 2026-12-17"
[id-iam]: https://github.com/InkCommons/inkcommons-recognition/blob/bf84b08aa96cc2f6422b251ea5acaf8cd1594473/data/datasets.toml#L25 "Accessed 2026-12-17"
[id-brush]: https://github.com/InkCommons/inkcommons-recognition/blob/bf84b08aa96cc2f6422b251ea5acaf8cd1594473/data/datasets.toml#L35 "Accessed 2026-12-17"
[id-deep]: https://github.com/InkCommons/inkcommons-recognition/blob/bf84b08aa96cc2f6422b251ea5acaf8cd1594473/data/datasets.toml#L45 "Accessed 2026-12-17"
[id-uni]: https://github.com/InkCommons/inkcommons-recognition/blob/bf84b08aa96cc2f6422b251ea5acaf8cd1594473/data/datasets.toml#L55 "Accessed 2026-12-17"
[id-math]: https://github.com/InkCommons/inkcommons-recognition/blob/bf84b08aa96cc2f6422b251ea5acaf8cd1594473/data/datasets.toml#L65 "Accessed 2026-12-17"
[id-crohme]: https://github.com/InkCommons/inkcommons-recognition/blob/bf84b08aa96cc2f6422b251ea5acaf8cd1594473/data/datasets.toml#L75 "Accessed 2026-12-17"
[id-rimes]: https://github.com/InkCommons/inkcommons-recognition/blob/bf84b08aa96cc2f6422b251ea5acaf8cd1594473/data/datasets.toml#L85 "Accessed 2026-12-17"
[id-casia]: https://github.com/InkCommons/inkcommons-recognition/blob/bf84b08aa96cc2f6422b251ea5acaf8cd1594473/data/datasets.toml#L95 "Accessed 2026-12-17"
[id-khatt]: https://github.com/InkCommons/inkcommons-recognition/blob/bf84b08aa96cc2f6422b251ea5acaf8cd1594473/data/datasets.toml#L105 "Accessed 2026-12-17"
[id-synth]: https://github.com/InkCommons/inkcommons-recognition/blob/bf84b08aa96cc2f6422b251ea5acaf8cd1594473/data/datasets.toml#L115 "Accessed 2026-12-17"
