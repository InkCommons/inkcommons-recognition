# M8.1 · Online handwritten mathematical expression recognition

[M8.1 · Issue #101][issue] · **All sources accessed 2026-12-18.** Each link
cites the statement or table row beside it. Results are the authors' own.
This is a desk study: we downloaded no dataset and built or ran no engine.
HAL refused automated access, so we read archived copies of the same HAL
deposits. A dash in a table means the cited source gives no value.

**Recommendation.** Keep the structural direction of [ADR 0022][adr].
Published structural online systems use small classifiers and an explicit
parser, and every symbol they output is a set of strokes. Neural sequence
models score higher on CROHME, but those with published sizes have 4.7M to
35M parameters, output LaTeX tokens and lose the symbol to stroke link. For
real ink, the only commercially usable lead we found is HWRT and Detexify:
isolated symbols under the ODbL. We register both as candidates. No real
expression corpus with commercial terms was found, so synthetic formulas
(M8.5) and volunteer formulas (M8.14) remain the only sources of
expression-level training and test data.

## Scope

[ADR 0022][adr] puts online maths recognition in scope behind the maths
regions of [page analysis][page]. It asks for a structural recogniser
(segmentation, symbol classes, spatial relations, global parse to a symbol
label graph), Rust that builds for WebAssembly, synthetic data first and
models that allow commercial use. `crohme` and `mathwriting` are rejected in
the [register][register], so we only cite published numbers about them. The
[current text model][preview] has 248,702 float32 parameters in a
996,776-byte safetensors file. We use it as the size reference.

## Approaches

### Structural pipelines

These systems take strokes as primitives. They build symbols from stroke
groups, classify them, score spatial relations, then choose one global
structure.

| System | Segmentation and symbols | Relations | Global parse | Source |
| --- | --- | --- | --- | --- |
| Seshat (Valencia) | Stroke groups scored by a GMM with 5 mixtures over 4 features. Two BLSTMs (online, 7 inputs; offline, 9 inputs), 100 LSTM blocks per direction, 101 outputs | One GMM per class over 9 bounding box features, 5 mixtures. Relations: right, below, subscript, superscript, inside, mroot | 2D probabilistic context-free grammar, CYK-style parsing. O(N⁴\|P\|) for N strokes and P productions, O(N³ log N \|P\|) with search constraints | [Álvaro et al., §§4 to 7][seshat-paper] |
| Hu and Zanibbi, MST parser (RIT) | Line-of-sight stroke graph. Random forest labels edges merge or split. Separate symbol classifier | Random forest, 7 classes (none, Right, Sub, Sup, Above, Below, Inside), Parzen shape context and geometric features | Edmonds maximum spanning tree. O(N³) as implemented, O(N²) with the Gabow et al. variant | [Hu and Zanibbi, §III][hu-mst] |
| QD-GGA (RIT) | Strokes of a line-of-sight graph, rendered at symbol height 64 px. One multi-task CNN scores merge, symbol and relation | Same CNN, per-edge attention mask | Edmonds maximum spanning tree. 13,854,478 CNN parameters | [Mahdavi and Zanibbi, §3][qdgga] |
| TUAT (CROHME 2023 entry) | Deep BLSTM jointly classifies symbols and relations | Same BLSTM | 2D context-free grammar | [CROHME 2023, §5][c23] |
| Global context (TUAT) | BLSTM with CTC over strokes, 3 layers of 128 cells | - | Context-free grammar | [Nguyen, Truong et al.][global] |
| G2G | Stroke graph from line-of-sight and temporal edges. Graph attention encoder, sub-graph attention gives explicit symbol segmentation | Graph convolution decoder | Decoder outputs the symbol graph | [Wu et al.][g2g] |
| EGAT | Stroke-level node and edge classification with an edge-weighted graph attention network | Edge classification | - | [Xie et al.][egat] |
| MyScript | Grammar plus neural classifiers (2014), grammar plus a CTC-trained BLSTM (2019) | - | Grammar | [CROHME 2014, §III][c14], [CROHME 2019, §V][c19] |

### Encoder-decoder models

These models map an image, or a point sequence for TAP, to a LaTeX token
sequence. An attention decoder emits one token at a time.

| Model | Input | Encoder and decoder | Source |
| --- | --- | --- | --- |
| WAP | Offline image plus 8 directional pattern images computed from the trajectory | Convolutional encoder, attention decoder | [Zhang et al. 2017, table 1][wap] |
| TAP | **Online** point sequence | GRU "tracker" encoder over points, attention GRU decoder. Best reported result fuses TAP, WAP and a GRU language model | [Zhang, Du and Dai 2019, tables II to V][tap] |
| DWAP (DenseWAP) | Offline | DenseNet encoder, multi-scale attention | [Zhang, Du and Dai 2018][dwap] |
| BTTR | Offline, rendered from InkML | DenseNet encoder, Transformer decoder trained in both directions | [Zhao et al. 2021, tables 1 and 2][bttr] |
| CoMER | Offline | BTTR with attention refinement for coverage | [Zhao and Gao 2022, table 2][comer] |
| SAN | Offline | Syntax-aware tree decoding | [Yuan et al. 2022, tables 2 and 3][san] |
| ICAL | Offline | CoMER-style model with an implicit character branch | [Zhu et al. 2024, tables 1 and 5][ical] |
| PosFormer | Offline | Adds a position forest auxiliary task (69K parameters, removed at inference) | [Guan et al. 2024, table 1, appendix B][posformer] |
| TAMER | Offline | Joint tree structure prediction | [Zhu et al. 2024, table 1, appendix table 4][tamer] |
| MathWriting CTC Transformer | **Online** ink | Transformer encoder with CTC, no decoder | [Gervais et al., §5.2, table 6][mathwriting] |
| MathWriting PaLI and PaLIGemma | Ink points plus image (PaLI), image rendered with speed information (PaLIGemma) | Fine-tuned vision-language models | [Gervais et al., §5.2, table 6][mathwriting] |
| Sunia (CROHME 2023 winner) | Bitmap or sequence of offsets and pen-up flags | CNN and BLSTM encoder, attention decoder, ensembles, LL(1) grammar inside beam search | [CROHME 2023, §5][c23] |

**Online versus offline.** Most recent encoder-decoder papers render the
CROHME ink to images. TAP, the MathWriting CTC Transformer and Sunia's
online model read the trajectory. In CROHME 2023 the runner-up "YP OCR"
rendered InkML to images even in the online task ([§5][c23]). An offline
score on CROHME therefore says nothing about stroke order.

## Published results

ExpRate is the share of test expressions recognised exactly. The ≤1 and
≤2 columns allow one or two errors. The error unit differs by source:
symbol and relation errors on label graphs (CROHME reports, BTTR, CoMER),
LaTeX tokens (ICAL, TAMER) or MathML symbols (WAP, TAP, DWAP). From 2019
on, CROHME scores symbol label graphs, which ignore stroke segmentation
([CROHME 2019, §III][c19]). Compare rows only within one column definition.

### Online input

| System | Test set | ExpRate | ≤1 | ≤2 | Size | Notes | Source |
| --- | --- | ---: | ---: | ---: | --- | --- | --- |
| MyScript | CROHME 2014 | 62.68 | 72.31 | 75.15 | - | Different training set | [CROHME 2014, table IX][c14], [IJDAR, §4.3][crohme-ijdar] |
| Seshat | CROHME 2014 | 37.22 | 44.22 | 47.26 | About 107k weights per BLSTM (our count, §7.3.1) | Best system trained on competition data ([README][seshat]) | [CROHME 2014, table IX][c14] |
| Hu and Zanibbi MST | CROHME 2014 | 26.88 | - | - | - | No grammar | [Hu and Zanibbi, table II][hu-mst] |
| TUAT | CROHME 2014 | 25.66 | 33.16 | 35.90 | - | Structural | [CROHME 2014, table IX][c14] |
| QD-GGA | CROHME 2014 | 32.04 | 45.06 | 55.23 | 13.85M | Strokes rendered per node | [Mahdavi and Zanibbi, table 4][qdgga] |
| TAP, single model | CROHME 2014 | 50.41 | - | - | - | | [Zhang, Du and Dai 2019, table II][tap] |
| TAP + WAP + language model | CROHME 2014 | 61.16 | 75.46 | 77.69 | - | 9 models, also uses images | [Zhang, Du and Dai 2019, tables III to V][tap] |
| G2G | CROHME 2014 | 54.46 | - | - | - | No augmentation or ensemble | [Wu et al., table 4][g2g] |
| TUAT relation tree | CROHME 2014 | 44.12 | - | - | - | BLSTM predicts the symbol relation tree | [arXiv 2105.06084, abstract][relation-tree] |
| MyScript | CROHME 2016 | 67.65 | 75.59 | 79.86 | - | Private set of about 30,000 formulae | [CROHME 2016, §II, table III][c16] |
| Wiris | CROHME 2016 | 49.61 | 60.42 | 64.69 | - | Probabilistic grammar | [CROHME 2016, table III][c16] |
| TUAT | CROHME 2016 | 43.94 | 50.91 | 53.70 | - | CNN and LSTM symbols, CYK parsing | [CROHME 2016, table III][c16] |
| QD-GGA | CROHME 2016 | 32.84 | 46.88 | 59.12 | 13.85M | | [Mahdavi and Zanibbi, table 4][qdgga] |
| TAP, 3-model ensemble | CROHME 2016 | 50.22 | - | - | - | No single-model value given | [Zhang, Du and Dai 2019, table III][tap] |
| G2G | CROHME 2016 | 52.05 | - | - | - | | [Wu et al., table 4][g2g] |
| Global context | CROHME 2016 | 53.44 | - | - | - | Structure rate 76.02 | [Nguyen, Truong et al., table 3][global] |
| EGAT | CROHME 2016 | 56.67 | - | - | - | | [Xie et al., table 5][egat] |
| USTC-iFLYTEK | CROHME 2019 | 80.73 | 88.99 | 90.74 | - | Encoder-decoder, official data only | [CROHME 2019, table II, §V][c19] |
| Samsung R&D 1 | CROHME 2019 | 79.82 | 87.82 | 89.15 | - | Multi-task RNN plus PCFG with CYK | [CROHME 2019, table II, §V][c19] |
| MyScript | CROHME 2019 | 79.15 | 86.82 | 89.82 | - | Grammar plus BLSTM, combined with their generic engine | [CROHME 2019, table II, §V][c19] |
| TUAT | CROHME 2019 | 39.95 | 52.21 | 56.54 | - | | [CROHME 2019, table II][c19] |
| QD-GGA | CROHME 2019 | 40.65 | 60.01 | 64.96 | 13.85M | Structure rate 60.22 | [Mahdavi and Zanibbi, table 5][qdgga] |
| Global context | CROHME 2019 | 52.38 | - | - | - | Structure rate 72.64 | [Nguyen, Truong et al., table 3][global] |
| EGAT | CROHME 2019 | 60.72 | 71.14 | 76.73 | - | Structure rate 83.74 | [Xie et al., table 6][egat] |
| Sunia | CROHME 2019 | 88.24 | 93.08 | 93.99 | - | Ensemble, synthetic augmentation | [CROHME 2023, table 3][c23] |
| Sunia | CROHME 2023 | 82.34 | 90.26 | 92.47 | - | Ensemble, LL(1) grammar in beam search | [CROHME 2023, table 2][c23] |
| YP OCR | CROHME 2023 | 72.55 | 83.57 | 86.22 | - | Renders InkML to images | [CROHME 2023, table 2, §5][c23] |
| TUAT | CROHME 2023 | 41.10 | 54.52 | 60.04 | - | BLSTM plus 2D CFG | [CROHME 2023, table 2][c23] |
| DPRL RIT (QD-GGA) | CROHME 2023 | 38.19 | 53.39 | 58.39 | - | 25.9 ms per formula on two GPUs | [CROHME 2023, table 2, §5][c23] |
| MathWriting CTC Transformer | MathWriting test | 60 | 72 | - | 35M | CER 5.49. Without synthetic data, CER 6.2 | [Gervais et al., tables 6 and 7][mathwriting] |
| PaLI | MathWriting test | 64 | 73 | - | 700M | Ink points plus image | [Gervais et al., table 6][mathwriting] |

For MathWriting, the ≤1 column is the column labelled "≤1 dist" in
[table 6][mathwriting]: the share of outputs within edit distance 1 of the
reference.

### Offline input, for reference

| System | Test set | ExpRate | ≤1 | ≤2 | Size | Notes | Source |
| --- | --- | ---: | ---: | ---: | --- | --- | --- |
| WAP, single model | CROHME 2014 | 40.4 | 56.1 | 59.9 | - | Retrained by Zhang et al. 2020 | [Tree decoder, table 1][treedec] |
| DWAP, single model | CROHME 2014 / 2016 / 2019 | 43.0 / 40.1 / 41.7 | 57.8 / 54.3 / 55.5 | 61.9 / 57.8 / 59.3 | 4.7M | Size from PosFormer | [Tree decoder, table 1][treedec], [PosFormer, appendix table 2][posformer] |
| BTTR | CROHME 2014 / 2016 / 2019 | 53.96 / 52.31 / 52.96 | 66.02 / 63.90 / 65.97 | 70.28 / 68.61 / 69.14 | 6.5M | Single model, size from SAN | [Zhao et al., table 1][bttr], [SAN, table 3][san] |
| CoMER | CROHME 2014 / 2016 / 2019 | 59.33 / 59.81 / 62.97 | 71.70 / 74.37 / 77.40 | 75.66 / 80.30 / 81.40 | 6.39M | Scale augmentation, size from ICAL | [Zhao and Gao, table 2][comer], [ICAL, table 5][ical] |
| SAN | CROHME 2014 / 2016 / 2019 | 56.2 / 53.6 / 53.5 | 72.6 / 69.6 / 69.3 | 79.2 / 76.8 / 70.1 | 8.9M | No augmentation | [Yuan et al., tables 2 and 3][san] |
| ICAL | CROHME 2014 / 2016 / 2019 | 60.63 / 58.79 / 60.51 | 75.99 / 76.06 / 78.00 | 82.80 / 83.38 / 84.63 | 7.37M | Mean of 5 seeds, no augmentation | [Zhu et al., tables 1 and 5][ical] |
| PosFormer | CROHME 2014 / 2016 / 2019 | 60.45 / 60.94 / 62.22 | 77.28 / 76.72 / 79.40 | 83.68 / 83.87 / 86.57 | 6.4M | No augmentation | [Guan et al., table 1, appendix table 2][posformer] |
| TAMER | CROHME 2014 / 2016 / 2019 | 61.23 / 60.26 / 61.97 | 76.77 / 76.91 / 78.97 | 83.25 / 84.05 / 85.80 | 8.23M | Mean of 5 seeds, no augmentation | [Zhu et al., table 1, appendix table 4][tamer] |
| Sunia | CROHME 2023 | 70.81 | 81.74 | 86.13 | - | Offline task winner | [CROHME 2023, table 2][c23] |
| PaLIGemma | MathWriting test | 69 | 77 | - | 3B | Image with speed information | [Gervais et al., table 6][mathwriting] |
| Google Cloud OCR | MathWriting test | 53 | 68 | - | - | Not trained on MathWriting | [Gervais et al., table 6][mathwriting] |

None of CoMER, ICAL, TAMER or PosFormer reports CROHME 2023 or MathWriting
results in the cited versions. Later papers quote TAP at 48.47 on CROHME
2014 and DenseWAP-MSA on CROHME 2019, but those values do not appear in the
TAP or DWAP papers, so we leave them out.

**Interpretation.** On CROHME 2014 and 2016, single online structural or
graph models (G2G 54.46 and 52.05, EGAT 56.67 on 2016) sit a few points
below single offline encoder-decoders (PosFormer 60.45 and 60.94). The
large gaps come from extra data and ensembles: MyScript used a private
set, and the CROHME 2019 and 2023 winners used ensembles and synthetic
augmentation. QD-GGA and TUAT, the structural entries of 2023, reach about
40%. The DPRL team reports that its segmentation and symbol rates improved
"while relationships require more work" ([CROHME 2023 §5][c23]).
**Our reading** for RQ10: single models that keep stroke links span 26%
(MST without grammar) to 61% (EGAT on 2019) on CROHME, and the graph
models close most of the gap to offline encoder-decoders. InkCommons is
never measured on CROHME ([ADR 0022][adr]), so this comparison stays
indirect.

## Symbol to stroke link

| Approach | Symbol to stroke link | Per-symbol correction | Evidence |
| --- | --- | --- | --- |
| 2D grammar over strokes (Seshat, TUAT, Wiris, MyScript) | Yes. Each terminal is a hypothesis over a set of strokes | Yes. Fix one symbol class or grouping and re-parse with that constraint | [Seshat §5][seshat-paper]. MyScript JIIX math nodes list the ink items that compose them when stroke export is on ([JIIX reference][jiix]) |
| Spanning tree over a stroke graph (Hu, QD-GGA, LPGA) | Yes. Symbols are connected components of merge edges | Yes. Edit one node or edge, re-run the tree | [Hu and Zanibbi §III][hu-mst], [QD-GGA §3][qdgga] |
| Graph neural networks on strokes (G2G, EGAT) | Yes. Explicit segmentation of the stroke graph | Possible, by fixing node or edge labels | [G2G][g2g], [EGAT][egat] |
| CTC over strokes plus grammar (Global context) | Approximate. CTC aligns labels to positions in the stroke sequence | Possible through the alignment | [Nguyen, Truong et al.][global] |
| Image encoder-decoder (WAP to TAMER, PaLIGemma) | No. Output is LaTeX tokens. Attention gives soft image regions, not stroke sets | Only by editing LaTeX | [CROHME 2019 §III][c19]: these systems "do not output information about stroke segmentation or the location of symbols in the input" |
| Online encoder-decoder (TAP, MathWriting CTC, Sunia) | No explicit link. Attention or CTC alignment over points could be mapped back, but the papers do not evaluate it | Not reported | [TAP][tap], [Gervais et al.][mathwriting] |
| Mathpix strokes API | Not documented | Not documented | [Mathpix strokes guide][mathpix] |

## Rust and WebAssembly feasibility

The [rules][agents] require pure Rust without C or C++, threads, file system
or network at recognition time. Seshat itself needs Boost, Xerces-C and an
embedded RNNLIB ([README][seshat]), and it is GPLv3, so it cannot be
linked or ported. A new implementation must start from the papers.

| Component | Published reference | Size | Estimate for InkCommons (ours) |
| --- | --- | --- | --- |
| Symbol classifier | Seshat online BLSTM: 7 inputs, 100 blocks per direction, 101 outputs ([§7.3.1][seshat-paper]). Repository file `ON.blstm` is 2,355,818 bytes of text ([repository][seshat]) | About 107k weights by our count | A 2 × 64 BiLSTM over 3 point features with about 110 classes has 147,822 parameters by the [Flux formula][online-survey] `4h(d + h + 1)` per direction. About 0.6 MB float32 |
| Isolated symbol MLP | HWRT: 167:500:500:369 MLP, top-1 error 17.52%, top-3 4.04% on 369 classes ([thesis §6.7, table 6.16][hwrt-thesis]) | 519,369 weights by our count | Useful baseline for M8.7 on approved symbol data |
| Segmentation | Seshat: GMM, 5 mixtures, 4 features, file 879 bytes. Hu: random forest, 50 trees, depth 40 ([LOS paper][hu-los]) | Bytes to kilobytes | Score stroke pairs with a small MLP or the shared BiLSTM |
| Relation classifier | Seshat: GMM per relation, 9 features, file 5,688 bytes. Hu: random forest, 7 classes | Kilobytes | A 9:64:64:7 MLP has 5,255 parameters |
| Grammar | Seshat `mathexp.gram`, 24,511 bytes | Kilobytes | Write our own grammar for the M8.3 subset. Do not copy the GPL file |
| Parser | CYK: O(N³ log N \|P\|) after constraints. Edmonds: O(N³), O(N²) with Gabow et al. | No weights | Both are short, dependency-free algorithms. Seshat sets `MaxStrokes 4` in `Config/CONFIG`, which we read as a per-symbol cap |
| Encoder-decoder, for comparison | 4.7M (DWAP) to 8.9M (SAN), 35M (MathWriting CTC), 13.85M (QD-GGA) | 19 to 36 MB, 140 MB and 55 MB at 4 bytes per parameter | About 19 to 140 times the current text model |

**Latency is not published.** The Seshat paper gives no runtime. QD-GGA
reports 25.9 ms per formula on two GPUs ([CROHME 2023 §5][c23]). LPGA, on
typeset images, reports 1.38 to 1.62 s per sample ([LPGA][lpga]). M8.10
must measure a single-threaded WebAssembly budget itself.

**Our estimate.** A structural recogniser with a shared stroke BiLSTM,
two small heads and a CYK or Edmonds parser fits in about 150k to 250k
parameters, under 1 MB, in the same range as the text model. The parse
cost grows with the cube of stroke count. Limiting symbol hypotheses to
spatial neighbours and at most 4 strokes, as Seshat and line-of-sight
graphs do, keeps it bounded for one formula.

## Open engines and their licences

Comparison tools only, run outside the repository as [ADR 0022][adr] says.

| Engine or tool | Licence | Stroke-level output | Source |
| --- | --- | --- | --- |
| Seshat | GPL-3.0, C++, last push 2020-08-07 | Parses stroke hypotheses. Writes InkML, LaTeX and a DOT derivation tree | [Repository][seshat], [licence][seshat-licence] |
| DPRL CROHME 2014 system | GPL-3.0 | Label graph files | [Repository][dprl2014] |
| LGAP and QD-GGA parser | AGPL-3.0 | Stroke-level label graphs | [GitLab][lgap] |
| LgEval and CROHMELib | CC BY-NC-SA 3.0, "No commercial use is permitted" | Evaluation tools | [LgEval][lgeval], [CROHMELib][crohmelib] |
| BTTR | MIT | No | [Repository][bttr-repo] |
| CoMER, ICAL, TAMER, SAN, WAP, TAP | No licence file, so no reuse grant | No | [CoMER][comer-repo], [ICAL][ical-repo], [TAMER][tamer-repo], [SAN][san-repo], [WAP][wap-repo], [TAP][tap-repo] |
| PosFormer | No licence file. README says "only free for academic research purposes" | No | [Repository][posformer-repo] |
| hwrt (isolated symbols) | MIT | One symbol per recording | [Repository][hwrt-code] |
| Detexify (isolated symbols) | MIT | One symbol per recording | [Repository][detexify] |
| MyScript iink | Commercial | Yes, through JIIX items | [JIIX reference][jiix] |
| Mathpix strokes | Commercial API | Not documented | [Guide][mathpix] |
| Google ML Kit Digital Ink | Platform terms. No maths model in the base model list | Not applicable | [Base models][mlkit] |

**Note on metrics.** LgEval is non-commercial, so M8.4 must reimplement the
label graph metrics in Rust from their published definitions, as the
roadmap already plans. The `.lg` format (node, edge, object and relation
lines) is documented in the [LgEval README][lgeval].

## Output formats

**Layout** formats say where symbols are. **Meaning** formats say what the
formula denotes ([ADR 0022 §5][adr]).

| Format | Version and status | Carries | Licence | Source |
| --- | --- | --- | --- | --- |
| LaTeX maths | No versioned maths grammar. Defined by TeX macros, hence the M8.3 canonical subset | Layout | LaTeX: LPPL 1.3c | [LPPL][lppl] |
| Presentation MathML | MathML 4 Working Draft of 17 December 2026. MathML 3.0 second edition (10 April 2014) is still the latest Recommendation | Layout. §3.1: elements "describe the layout structure of mathematical notation" | W3C Software and Document License 2023 | [MathML 4][mathml4], [draft][mathml4-wd], [MathML 3][mathml3], [licence][w3c-licence] |
| MathML Core | Candidate Recommendation Snapshot, 24 June 2025. Presentation subset for browsers. Its element list has no Content MathML | Layout | W3C Software and Document License 2023 | [MathML Core][core] |
| Content MathML | Part of MathML 4 (§4) | Meaning: "the underlying mathematical meaning of an expression, rather than any particular notation" (§4.1.1) | W3C | [MathML 4 §4.1.1][mathml4-content] |
| Strict Content MathML | MathML 4 §4.1.5. Only `apply`, `bind` and `csymbol` with a Content Dictionary | Meaning. "An XML encoding of OpenMath Objects", in "one-to-one correspondence" (appendix F) | W3C | [§4.1.5][mathml4-strict], [appendix F][mathml4-p2s] |
| OpenMath | OpenMath 2.0 revision 2, July 2019 | Meaning. Encodes "the meaning of an object ... rather than just a visual representation" | Standard: copyright notice, no licence stated. Content Dictionaries: OpenMath licence in each CD (verbatim copies, derived CDs under a new name) | [Standard][openmath], [arith1][arith1] |
| OpenMath Content Dictionaries | 218 CDs, about 1600 symbols. arith1 v3, relation1 v3, calculus1 v5, limit1 v3, transc1 v3, nums1 v4 | Meaning | As above. The [CD repository][om-cds] has no licence file | [CD index][om-cd] |
| MathJSON | No version number on the spec page. Documentation moved from cortexjs.io to epsil.dev | Meaning. "Not intended to be suitable as a visual representation" | Compute Engine MIT, MathLive MIT | [MathJSON][mathjson], [Compute Engine][compute-engine], [MathLive][mathlive] |

**Browser support.** Chrome 109 shipped MathML Core, stable on
2023-01-10 ([Chrome 109 beta][chrome109], [Chromium schedule][chromedash]).
MDN data lists `<math>` from Firefox 4 and Safari 5.1 ([MDN][mdn-math]).

**Strict Content MathML and OpenMath.** MathML 4 maps `csymbol` to `OMS`,
`apply` to `OMA`, `bind` to `OMBIND`, `ci` to `OMV` and `cn` to `OMI` or
`OMF` ([§4.1.5][mathml4-strict]). The default Content Dictionary base is
`http://www.openmath.org/cd` ([§4.2.3][mathml4-csymbol]). The CD and symbol
name pair, such as `arith1#plus`, is therefore the shared key that M8.13
needs. The CD information in MathML 4 is "informative, not normative"
([§4.1.6][mathml4-cds]). MathML 4 also adds an `intent` attribute that puts
meaning hints on presentation markup ([§3.1][mathml4-pres]).

### Conversion tools

| Tool | Converts | Licence | Version | Source |
| --- | --- | --- | --- | --- |
| MathJax | Displays LaTeX, MathML and AsciiMath | Apache-2.0 | 4.0.0 on 2025-08-04, latest 4.1.3 | [Repository][mathjax] |
| KaTeX | TeX to HTML, MathML or both | MIT | 0.19.1 | [Repository][katex], [options][katex-options] |
| Temml | LaTeX to MathML Core | MIT | 0.14.1 | [Repository][temml] |
| LaTeXML | TeX and LaTeX to XML, HTML and MathML | Public domain (NIST work), LICENSE compares it to CC0 | - | [Repository][latexml] |
| texmath | TeX maths, Presentation MathML and OMML in both directions | GPL-2 | 0.13.5 | [Repository][texmath] |
| Compute Engine | LaTeX to MathJSON and back | MIT | 0.224.0 on npm | [Repository][compute-engine], [LaTeX syntax guide][ce-latex] |
| MathLive | Editor, exports LaTeX, MathML, ASCIIMath, Typst, MathJSON | MIT | 0.111.4 on npm | [Repository][mathlive] |
| `math-core` (Rust) | LaTeX to MathML Core | MIT | 0.9.1 | [Repository][math-core] |
| `pulldown-latex` (Rust) | LaTeX to MathML | MIT | 0.8.0 | [Repository][pulldown-latex] |
| `latex2mathml` (Rust) | LaTeX to MathML | MIT | 0.2.3, last updated 2020 | [Repository][latex2mathml] |
| `openmath` (Rust) | OpenMath objects | GPL-3.0-or-later | 0.1.7 | [crates.io][openmath-crate] |
| OpenMath XSLT | OpenMath to Presentation or Content MathML | Not checked: links point to an SVN server | - | [OpenMath software][om-software] |

We found no maintained tool that turns Presentation MathML into Content
MathML or OpenMath. That supports [ADR 0022][adr]: semantic export is
generated from the label graph, not from LaTeX. The Rust converters are
MIT and could serve as test oracles for M8.3, but the ADR plans the LaTeX
and MathML projections inside our own code, which keeps the recogniser free
of new dependencies.

## Licence audit of real maths ink

Searches covered the sources below, Zenodo, Kaggle and the Hugging Face Hub
(queries "inkml", "handwritten-math", "math-ink", "detexify", "crohme"). We
found **no online expression corpus that allows commercial use.**

| Source | Content | Terms as published | Commercial use | Register |
| --- | --- | --- | --- | --- |
| [HWRT][hwrt-zenodo] (Zenodo 50022, 2015) | Online isolated symbols: 166,898 recordings, 369 classes ([thesis §3.1][hwrt-thesis]). 91.93% from Detexify, the rest from write-math.com | ODbL 1.0 on the deposit | ODbL §3.1 "explicitly include commercial use", with duties below | `hwrt`, candidate |
| [Detexify data][detexify-data] | Online isolated symbols labelled by LaTeX command. The repository gives no count. Its [example query][detexify-example] shows a view with 342,410 rows | ODbL, text in the repository | As above | `detexify-data`, candidate |
| [HASYv2][hasy-zenodo] | Offline 32 × 32 images of the same HWRT recordings, 168,233 instances, 369 classes ([paper][hasy-paper]) | ODbL 1.0 on the deposit | As above | Not registered: images only, HWRT keeps the trajectories |
| [Aida Calculus][aida] | 100,000 synthetic offline images of limit expressions, with LaTeX, boxes and masks | CDLA-Sharing-1.0 on Kaggle. §3.5: no restriction on Results | Allowed | Not registered: synthetic images, not real ink |
| [MathBrush corpus][mathbrush] | Online expressions from 20 participants, SCG ink with stroke-level symbol labels | Request by email with "planned uses". No licence | Unknown | Not registered |
| HAMEX ([paper][hamex]) | 4,350 online expressions, 58 writers, with French audio | No licence found. "No longer publicly available" ([2025 report][hamex-gone]) | Unknown | Not registered |
| MfrDB ([DOI][mfrdb]) | Online formulae, Czech Technical University, 2012 | No distribution or licence found | Unknown | Not registered |
| ExpressMatch ([project][expressmatch]) | Online expressions annotated by matching | Code and data on Google Code, now closed. No licence found | Unknown | Not registered |
| CROHME 2011 to 2014 mirror on [Kaggle][kaggle-hme] | Merges MathBrush, HAMEX, MfrDB, ExpressMatch and KAIST data | CC BY-NC-SA 4.0 | Prohibited | Not registered |
| `crohme` 2023, `mathwriting` | Expressions | CC BY-NC-SA | Prohibited | Rejected |
| IAMonDo, Kondate, CASIA-onDo | Formulae inside mixed pages | Non-commercial, fee or research only ([page survey][page]) | Prohibited or paid | As in the page survey |
| `uji-penchars-2` | Isolated characters, digits and some symbols | CC BY 4.0, already registered | Allowed | Reviewing |

### What the ODbL means for a trained model

The ODbL licenses the database, not its contents ([§2.4][odbl]). HWRT and
Detexify state no separate licence for the individual drawings. Whether a
single drawn symbol carries its own copyright is a legal question for the
maintainer.

| Act | ODbL rule | Consequence for InkCommons (our reading) |
| --- | --- | --- |
| Train a model | A trained model is not defined by the ODbL. The OSMF guideline treats models trained on OSM extracts as Produced Works and predictions as outside the ODbL, unless the model can recreate substantial data ([OSMF guideline][osmf]) | Treat weights as a Produced Work. This guideline is for OpenStreetMap only, so it is evidence, not a ruling |
| Publish the model | §4.3: a publicly used Produced Work needs a notice that it contains information from the database, under the ODbL | Put the notice in the model card and the package |
| Convert or filter the data (InkML shards, cleaned labels) | §1, §4.4 b: an adaptation is a Derivative Database. §4.4 c: it counts as publicly used if a Produced Work made from it is publicly used | Any converted HWRT corpus behind a published model must be offered under the ODbL |
| Share the changes | §4.6: offer the whole Derivative Database or "the method of making the alterations" | Our seeded conversion code and manifests can satisfy §4.6 b |
| Mix with synthetic ink | §4.4 d: no added contents incompatible with the ODbL. §4.5 a: a Collective Database need not be ODbL | Keep HWRT shards separate from synthetic shards. MIT synthetic data stays MIT |
| Keep data internal | §4.5 c: internal use is not public | No share-alike for internal experiments |

**Data quality caveats.** All Detexify recordings share user ID 16925 and
write-math.com used 477 user IDs that do not map to people ([HASY paper][hasy-paper]).
Writer-independent splits are therefore impossible. Users drew with a mouse
or a finger in a browser ([thesis §3.1][hwrt-thesis]), not with a pen.
The CSV files carry user agent strings ([Zenodo record][hwrt-zenodo]),
which are personal data under the [data policy][policy].

## Recommendations for InkCommons

1. **Keep the structural direction of ADR 0022.** No surveyed
   encoder-decoder fits the size budget or keeps stroke links. Graph
   models over strokes (G2G, EGAT) are the closest learned alternative and
   keep the link. Their size and runtime are not published. Propose them
   in a new ADR only if a grammar-based model stalls on relation errors
   and a graph model fits the same browser budget.
2. **Target about 250k parameters.** One stroke BiLSTM with symbol,
   segmentation and relation heads, plus a CYK parser over a hand-written
   grammar for the M8.3 subset. Edmonds' algorithm is the simpler fallback
   when no grammar rule applies.
3. **Synthetic first, then HWRT symbols.** M8.7 trains on synthetic
   symbols. If the maintainer approves `hwrt`, use it to test and adapt the
   isolated symbol classifier only, reported separately and without writer
   independence claims. Keep converted shards apart from synthetic shards
   and publish the conversion code for ODbL §4.6.
4. **Volunteer formulas (M8.14) are the only real expression source** with
   commercial terms in view. Ask for per-symbol confirmation so the label
   graph has stroke-level truth.
5. **Reimplement label graph metrics** (M8.4) from published definitions.
   LgEval is non-commercial.
6. **Formats.** Make the label graph, canonical LaTeX and Presentation
   MathML that stays inside MathML Core mandatory in M8.2. Reserve an
   optional semantic field keyed by OpenMath CD and symbol names, with
   MathJSON and Strict Content MathML spellings generated in Rust (M8.13).

## Open questions

- Does the maintainer accept the ODbL duties (notice, share-alike on
  converted data, §4.6 offer) for `hwrt` and `detexify-data`, and the lack
  of a separate grant for the drawings themselves?
- Would the MathBrush authors grant written commercial terms? The register
  avoids depending on former rights holders, so we did not ask.
- Which symbol classes overlap between HWRT's 369 LaTeX commands and the
  M8.3 vocabulary? HWRT keeps visually identical classes apart (for example
  `\sum` and `\Sigma`, [HASY §II][hasy-paper]).
- What single-threaded WebAssembly latency does CYK parsing reach for 30 to
  60 strokes? No source reports it.
- What were the runtime and parameter counts of G2G and EGAT? Their papers
  do not state them.

## What we could not verify

- The licence of the OpenMath XSLT stylesheets, served from an SVN host.
- Whether the MyScript 2014 training data was private. The 2014 report
  only says it was collected in several countries. The 2016 report states a
  private set.
- Detexify's current sample count. The Google Drive folder was not opened.
- Code licences for G2G and EGAT. No repository was found.

[issue]: https://github.com/InkCommons/inkcommons-recognition/issues/101 "Accessed 2026-12-18"
[adr]: ../adr/0022-mathematical-expressions-scope.md
[page]: page-analysis-survey.md
[online-survey]: online-hwr-survey.md#weight-budget
[preview]: ../models/m2.5-research-preview.md#model-and-reproducibility
[register]: ../../data/datasets.toml
[policy]: ../data-policy.md
[agents]: ../../AGENTS.md
[c14]: https://hal.science/hal-01070712/document "Accessed 2026-12-18"
[c16]: https://hal.science/hal-01374346/document "Accessed 2026-12-18"
[c19]: https://www.cs.rit.edu/~rlaz/files/CROHME+TFD%e2%80%932019.pdf "Accessed 2026-12-18"
[c23]: https://hal.science/hal-04264727/document "Accessed 2026-12-18"
[crohme-ijdar]: https://www.cs.rit.edu/~rlaz/files/CROHME_revision.pdf "Accessed 2026-12-18"
[seshat-paper]: https://riunet.upv.es/bitstream/handle/10251/82650/PR15.pdf?sequence=3 "Accessed 2026-12-18"
[seshat]: https://github.com/falvaro/seshat "Accessed 2026-12-18"
[seshat-licence]: https://github.com/falvaro/seshat/blob/master/LICENSE "Accessed 2026-12-18"
[hu-mst]: https://www.cs.rit.edu/~rlaz/files/icfhr2016_mst_final.pdf "Accessed 2026-12-18"
[hu-los]: https://www.cs.rit.edu/~rlaz/files/icfhr2016_los_final.pdf "Accessed 2026-12-18"
[qdgga]: https://openaccess.thecvf.com/content_CVPRW_2020/papers/w34/Mahdavi_Visual_Parsing_With_Query-Driven_Global_Graph_Attention_QD-GGA_Preliminary_Results_CVPRW_2020_paper.pdf "Accessed 2026-12-18"
[lpga]: https://par.nsf.gov/servlets/purl/10124326 "Accessed 2026-12-18"
[lgap]: https://gitlab.com/dprl/lgap-parser "Accessed 2026-12-18"
[lgeval]: https://gitlab.com/dprl/lgeval "Accessed 2026-12-18"
[crohmelib]: https://gitlab.com/dprl/crohmelib "Accessed 2026-12-18"
[dprl2014]: https://github.com/DPRL/CROHME_2014 "Accessed 2026-12-18"
[g2g]: https://ojs.aaai.org/index.php/AAAI/article/view/16399 "Accessed 2026-12-18"
[egat]: https://arxiv.org/pdf/2410.18555v1 "Accessed 2026-12-18"
[relation-tree]: https://arxiv.org/pdf/2105.06084 "Accessed 2026-12-18"
[global]: https://arxiv.org/pdf/2105.10156 "Accessed 2026-12-18"
[wap]: https://sprateam-ustc.github.io/Publications/PR17-1.pdf "Accessed 2026-12-18"
[tap]: https://sprateam-ustc.github.io/Publications/zhangjinashutrans.pdf "Accessed 2026-12-18"
[dwap]: https://arxiv.org/pdf/1801.03530 "Accessed 2026-12-18"
[treedec]: https://proceedings.mlr.press/v119/zhang20g/zhang20g.pdf "Accessed 2026-12-18"
[bttr]: https://arxiv.org/pdf/2105.02412 "Accessed 2026-12-18"
[comer]: https://arxiv.org/pdf/2207.04410 "Accessed 2026-12-18"
[san]: https://openaccess.thecvf.com/content/CVPR2022/papers/Yuan_Syntax-Aware_Network_for_Handwritten_Mathematical_Expression_Recognition_CVPR_2022_paper.pdf "Accessed 2026-12-18"
[ical]: https://arxiv.org/pdf/2405.09032 "Accessed 2026-12-18"
[posformer]: https://arxiv.org/pdf/2407.07764 "Accessed 2026-12-18"
[tamer]: https://arxiv.org/pdf/2408.08578 "Accessed 2026-12-18"
[mathwriting]: https://arxiv.org/html/2404.10690v2 "Accessed 2026-12-18"
[bttr-repo]: https://github.com/Green-Wood/BTTR "Accessed 2026-12-18"
[comer-repo]: https://github.com/Green-Wood/CoMER "Accessed 2026-12-18"
[ical-repo]: https://github.com/qingzhenduyu/ICAL "Accessed 2026-12-18"
[tamer-repo]: https://github.com/qingzhenduyu/TAMER "Accessed 2026-12-18"
[san-repo]: https://github.com/tal-tech/SAN "Accessed 2026-12-18"
[wap-repo]: https://github.com/JianshuZhang/WAP "Accessed 2026-12-18"
[tap-repo]: https://github.com/JianshuZhang/TAP "Accessed 2026-12-18"
[posformer-repo]: https://github.com/SJTU-DeepVisionLab/PosFormer "Accessed 2026-12-18"
[hwrt-code]: https://github.com/MartinThoma/hwrt "Accessed 2026-12-18"
[detexify]: https://github.com/kirel/detexify "Accessed 2026-12-18"
[jiix]: https://developer.myscript.com/docs/sdk/4.6/reference/jiix/ "Accessed 2026-12-18"
[mathpix]: https://docs.mathpix.com/guides/strokes "Accessed 2026-12-18"
[mlkit]: https://developers.google.com/ml-kit/vision/digital-ink-recognition/base-models "Accessed 2026-12-18"
[lppl]: https://www.latex-project.org/lppl/ "Accessed 2026-12-18"
[mathml4]: https://www.w3.org/TR/mathml4/ "Accessed 2026-12-18"
[mathml4-wd]: https://www.w3.org/TR/2026/WD-mathml4-20261217/ "Accessed 2026-12-18"
[mathml4-pres]: https://www.w3.org/TR/mathml4/#presm_intro "Accessed 2026-12-18"
[mathml4-content]: https://www.w3.org/TR/mathml4/#contm_purpose "Accessed 2026-12-18"
[mathml4-strict]: https://www.w3.org/TR/mathml4/#contm_strict "Accessed 2026-12-18"
[mathml4-cds]: https://www.w3.org/TR/mathml4/#contm_cds "Accessed 2026-12-18"
[mathml4-csymbol]: https://www.w3.org/TR/mathml4/#contm_csymbol_sec "Accessed 2026-12-18"
[mathml4-p2s]: https://www.w3.org/TR/mathml4/#contm_p2s "Accessed 2026-12-18"
[mathml3]: https://www.w3.org/TR/MathML/ "Accessed 2026-12-18"
[core]: https://www.w3.org/TR/mathml-core/ "Accessed 2026-12-18"
[w3c-licence]: https://www.w3.org/copyright/software-license-2023/ "Accessed 2026-12-18"
[chrome109]: https://developer.chrome.com/blog/chrome-109-beta "Accessed 2026-12-18"
[chromedash]: https://chromiumdash.appspot.com/fetch_milestone_schedule?mstone=109 "Accessed 2026-12-18"
[mdn-math]: https://developer.mozilla.org/docs/Web/MathML/Reference/Element/math "Accessed 2026-12-18"
[openmath]: https://openmath.org/standard/om20-2019-07-01/ "Accessed 2026-12-18"
[om-cd]: https://openmath.org/cd/ "Accessed 2026-12-18"
[arith1]: https://openmath.org/cd/arith1.ocd "Accessed 2026-12-18"
[om-cds]: https://github.com/OpenMath/CDs "Accessed 2026-12-18"
[om-software]: https://openmath.org/software/ "Accessed 2026-12-18"
[mathjson]: https://epsil.dev/math-json/ "Accessed 2026-12-18"
[compute-engine]: https://github.com/cortex-js/compute-engine "Accessed 2026-12-18"
[ce-latex]: https://epsil.dev/compute-engine/guides/latex-syntax/ "Accessed 2026-12-18"
[mathlive]: https://github.com/arnog/mathlive "Accessed 2026-12-18"
[mathjax]: https://github.com/mathjax/MathJax-src "Accessed 2026-12-18"
[katex]: https://github.com/KaTeX/KaTeX "Accessed 2026-12-18"
[katex-options]: https://katex.org/docs/options "Accessed 2026-12-18"
[temml]: https://github.com/ronkok/Temml "Accessed 2026-12-18"
[latexml]: https://github.com/brucemiller/LaTeXML "Accessed 2026-12-18"
[texmath]: https://github.com/jgm/texmath "Accessed 2026-12-18"
[math-core]: https://github.com/tmke8/math-core "Accessed 2026-12-18"
[pulldown-latex]: https://github.com/Carlosted/pulldown-latex "Accessed 2026-12-18"
[latex2mathml]: https://github.com/osanshouo/latex2mathml "Accessed 2026-12-18"
[openmath-crate]: https://crates.io/crates/openmath "Accessed 2026-12-18"
[hwrt-zenodo]: https://zenodo.org/records/50022 "Accessed 2026-12-18"
[hwrt-thesis]: https://arxiv.org/pdf/1511.09030 "Accessed 2026-12-18"
[detexify-data]: https://github.com/kirel/detexify-data "Accessed 2026-12-18"
[detexify-example]: https://github.com/kirel/detexify-data/blob/master/example.json "Accessed 2026-12-18"
[odbl]: https://opendatacommons.org/licenses/odbl/1-0/ "Accessed 2026-12-18"
[osmf]: https://osmfoundation.org/wiki/Licence/Attribution_Guidelines "Accessed 2026-12-18"
[hasy-zenodo]: https://zenodo.org/records/259444 "Accessed 2026-12-18"
[hasy-paper]: https://arxiv.org/pdf/1701.08380 "Accessed 2026-12-18"
[aida]: https://www.kaggle.com/datasets/aidapearson/ocr-data "Accessed 2026-12-18"
[mathbrush]: https://www.scg.uwaterloo.ca/mathbrush/publications/corpus.pdf "Accessed 2026-12-18"
[hamex]: https://hal.science/hal-00615210 "Accessed 2026-12-18"
[hamex-gone]: https://arxiv.org/pdf/2506.11086 "Accessed 2026-12-18"
[mfrdb]: https://doi.org/10.1109/ICFHR.2012.231 "Accessed 2026-12-18"
[expressmatch]: https://www.ime.usp.br/~nina/research/expressmath/expressmath.html "Accessed 2026-12-18"
[kaggle-hme]: https://www.kaggle.com/datasets/rtatman/handwritten-mathematical-expressions "Accessed 2026-12-18"
