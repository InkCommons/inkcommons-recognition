# M5.2 · From online ink pages to text lines

[Implementation issue #50][issue] · **All sources accessed 2026-12-17.**
Links apply to the statement or table row beside them. Measurements are the
authors’ results. This review used publications, documentation and source
code only.

**Recommendation.** Group strokes by local geometry and writing order in
pure Rust. Keep page membership separate from recognition. A late dot can
belong to an earlier word even after another line has started. Give the
recogniser that entire corrected line in capture order. Use word groups for
selection and evaluation. [ADR 0011][incremental] explains why guessing word
breaks before decoding risks losing context.

## Scope and evidence

[The roadmap][plan] puts M5.2 after M2.4 and limits mathematics to region
detection. [ADR 0002][rust] requires local, online Rust inference, including
WebAssembly. [Proposed ADR 0005][runtime] favours a hand-written BiLSTM
forward pass. The [runtime comparison][bench] measures synthetic lines,
so it gives no page latency estimate.

The [line recogniser][architecture] runs both directions over the input and
decodes with connectionist temporal classification (CTC). In [proposed
ADR 0011][incremental], each request owns one open line. A new accent can
change both the line scale and earlier recurrent states. The [v1 result][v1]
indexes the exact input revision by stroke and half-open point ranges. It
allows gaps and overlapping spans. A final result ends its request.

### What published methods actually group

| Unit and source | Method and reported evidence | Implication for M5.2 (our assessment) |
| --- | --- | --- |
| Stroke · [Namboodiri and Jain, §§3–4][grammar] and [Indermühle et al., §6.1][iam-paper] | The former estimate text likelihood from length and curvature, form words with a finite-state machine and parse layout with a stochastic grammar assuming temporal contiguity. The latter report 91.3% text/non-text trace accuracy with a support vector machine on those two features on IAMonDo. | Use these cheap features as a control. Binary accuracy cannot tell us whether an equation became a drawing. A return to a previous line breaks contiguity. |
| Sequence · [Younas et al., *Sense the pen*][sense] | They compare hand-designed features for classifying a sequence as prose, a mathematical expression or a plot/graph. | Test these alternatives on candidate groups. Classifying a supplied sequence leaves its boundaries on a mixed page unresolved. |
| Symbol · [Shilman, Viola and Chellapilla][symbols] | A spatial proximity graph proposes connected sets of strokes. A recogniser using renderings and stroke features scores symbols and invalid combinations. Dynamic programming selects a partition without requiring temporal order. | Consider nearby marks written far apart in time. Stop at formula regions and avoid enumerating every possible symbol. |
| Line · [Wang and Liu][lines] | For online Chinese sentences they classify an incoming stroke against existing lines using geometry and can update an earlier line. | Test this policy on French accents and English i-dots independently of the Chinese results. |
| Joint stroke and line · [Ye et al., EPAT][epat] | Spatial and temporal edges link strokes. Attention combines node and edge information. Cross-entropy trains text/non-text labels and a metric loss trains line clustering on IAMonDo and Kondate. | A useful learned comparison if early classification mistakes split lines. A three-way head would need new supervision. |
| Contextual stroke · [Liu et al., T-OHS][tohs] | A Transformer encodes time and coarse-to-fine polar spatial relations for stroke classification across documents, diagrams and sketches. | Measure gains on ambiguous marks against the extra computation. Semantic labels alone still leave line membership open. |
| Page · [Fadeeva et al., InkFM, §§3–4 and tables 1, 4][inkfm] | The model uses rendered ink and generates locations and classes at several levels, from words to blocks. On IAMonDo, reported text-line box mean average precision (mAP) is 44.11, rising to 51.05 with low-rank adaptation. | A box can enclose strokes from two lines. Measure which strokes were selected even when boxes agree. |

**Delayed strokes.** [Bilgin Tasdemir and Yanikoglu, table 5][delay]
report a 1.81 percentage point gain in raw English word accuracy from
reinserting delayed marks in their bidirectional LSTM experiment. They also
describe incorrect attachments for displaced i-dots. That experiment tests
word recognition. **Our interpretation** is to test assignment to the right
word and line separately from transcription. Reordering recogniser input
would change the [v1 feature sequence][features]. Deleting marks would
conflict with [ink preservation][rules] and could hide the distinction
between [`ou` and `où`][eval].

### School ruling

[Clairefontaine][paper] calls Seyès *grands carreaux*. [HEMA][sizes]
describes the standard 8 × 8 mm squares, fine horizontals every 2 mm and
the plain 5 × 5 mm *petits carreaux* grid. The [French education ministry
guide, p. 76][school] places writing on the heavier baseline, with guides
above and below for ascenders and descenders. It also describes wider
3 and 2.5 mm spacings for beginners. [Cayer][cayer] distinguishes an
8 mm grid without subdivisions in its own product.

**Design implication.** Ask for dimensions, origin and the page transform
when available. A preset name alone is ambiguous. [Ink coordinates][ink]
use source units and time and pressure are optional. A bare trajectory
does not establish the size of a square in millimetres.

### What editors and SDKs expose

These are documented interfaces. The last column gives our proposed use.
Any external comparison would be opt-in under the [integration policy][architecture].

| Interface | Documented result or interaction | Lesson for an editor |
| --- | --- | --- |
| Windows Ink | Microsoft’s [InkAnalyzer example][windows] calls `AddDataForStrokes`, `AnalyzeAsync` and `FindNodes`, then retrieves stroke IDs. [Node kinds][nodes] include writing regions, paragraphs, lines, words, drawings and unclassified ink. | Offer selection by source strokes and preserve unresolved ink. |
| Apple PencilKit | [PKStrokeRecognizer][pencil] accepts a drawing for on-device recognition of selected strokes, indexing and search. A [search hit][hit] provides the matching stroke IDs and a bounding rectangle in drawing coordinates. | Use IDs to highlight a hit. A search result alone does not specify a page taxonomy. |
| Google ML Kit | [Digital Ink Recognition][google] supports handwriting and sketch classification. The [Android guide][android] returns candidates for supplied ink, recommends natural order and describes optional preceding text and a writing area assumed to hold one line. | Select the line before calling this interface. |
| MyScript iink SDK 4.5 | The [JIIX reference][jiix] distinguishes Raw Content Recognizer elements (Text, Shape, Math, Decoration, Drawing) and optional stroke intervals with `export.jiix.ranges`. Text exports can include lines and words. | Keep type, instance, source intervals and transcription separate. |
| Xournal++ | The [pen tool][pen] can convert a completed stroke into a line segment, circle or rectangle. The separate [HTR plug-in][plugin] exports a searchable PDF. Its [WordDetectorOnline model][word] uses boosted trees to score consecutive stroke pairs and cuts below a threshold. | Compare adjacent-pair grouping against spatial reattachment. Include arrows and underlines, both reported failure cases. |

### Which data could answer which question?

The [register][register] and [contributor rules][rules] require maintainer
approval before download or use, including evaluation. **None of these
entries is approved at the cited revision.** Unregistered sources would
first need an entry and review. Licence summaries below refer only to the
linked releases. The final column describes possible uses after approval.

| Source and register status | Published material and terms | Proposed test or limitation |
| --- | --- | --- |
| [IAMonDo][iamdo] · unregistered | 941 mixed InkML documents with [zones down to words][iam-paper], drawings, diagrams and formulae. Registration requested. [IAM lists non-commercial research][iam-terms]. | Closest joint test of word, line and mixed-content grouping. Verify writer and copied-template separation. |
| [HANDS-kondate-14-09-01][kondate] · unregistered | Online text, line drawings and formulae. [TUAT’s conditions][kondate-use] require a licence fee except for a ten-writer research subset. Copies stay within the licensed organisation. | Check whether the labels and edition match the [EPAT evaluation][epat] before comparing results. |
| [`casia-ondo`][casia-id] · reviewing | [CASIA][casia] reports 2,012 Chinese and English pages with stroke classes and instance IDs, including inline formulae and diagram labels. Academic agreement for the named group, acknowledgement required, no sample sharing, separate paid commercial licence. | Test text inside diagrams and formula boundaries. Confirm the size of the permitted subset. |
| [`iam-ondb`][iam-id] · reviewing | [English whiteboard ink][iam-terms] with forms and lines. [IAM permits non-commercial research and requests registration and citation][iam-use]. | English line control. Distinguish this corpus from IAMonDo. |
| [`ibm-ub-1`][ub1] and [`ibm-ub-2`][ub2] · candidates | [Buffalo][ub] describes English query words and page-labelled summaries, plus French copied lines. Both register entries record unknown terms. | Seek written terms and check whether labels include stroke membership before scoring boundaries. |
| [`unipen`][unipen-id] · reviewing | [Train-R01/V07 conditions][unipen] allow commercial recogniser training with logo obligations, restrict commercial use of raw text and points and forbid manual word segmentation of benchmark 8 tests. | Test automatic word breaks. Follow the specific conditions alongside the CC BY metadata. |
| [`mathwriting`][math-id] · reviewing | [MathWriting 2024][math] provides human and synthetic expression InkML without segmentation. CC BY-NC-SA 4.0, with separate CC BY-SA 4.0 terms for Wikipedia-derived LaTeX. | Expression examples only. Writer overlap makes a writer-independent claim unsafe. |
| [`crohme`][crohme-id] · reviewing | [CROHME 2023 v1][crohme] provides online expressions with traces, MathML, LaTeX and symbol label graphs under CC BY-NC-SA 3.0. | Test stacked symbols and fractions. Neither expression collection alone measures false detections in prose. |
| [Quick, Draw!][quick] · unregistered | Timestamped vector sketches by category, CC BY 4.0. | Drawing examples only. A pasted sketch cannot establish performance on naturally interleaved labels. |
| [`inkcommons-synthetic`][synth-id] · reviewing | The register records an MIT engine and intended MIT synthetic ink, conditional on clearance of prompts and other inputs. | Controlled page composition with exact source labels. Separate generated and human results. |

## Proposed evaluation

For [#50][issue], use the [project protocol][eval] for fixed manifests,
writer-disjoint splits, synthetic base hands, validation-only tuning
and separate reports by corpus,
origin and language. Also hold out page templates and keep all permutations
of a page together. Mark unverifiable splits exploratory. Stratify by ruling,
inline versus displayed mathematics, diagram labels and delay across words
or lines. Record the sample counts in each stratum.

| Question | Proposed measurement |
| --- | --- |
| Where did each stroke go? | Against the three reference classes, count each non-empty stroke once. Publish the confusion matrix including an unresolved prediction column. Report precision, recall and F1 per class, macro-F1 and unresolved fraction. An abstention misses its true class. |
| Which strokes belong together? | Separately for lines, words, drawings and formulae, compare sets of source stroke IDs. Run two tests, exact equality and intersection over union (IoU) ≥ 0.5. For each, match qualifying pairs one-to-one within page and kind, maximising match count then total IoU. Report F1 counting all unmatched predictions and references, including singletons. |
| Which boundaries failed? | Adapt [pairwise cluster evaluation][pairs] to lines and words. Compare all unordered pairs of distinct strokes sharing a group. Extra pairs measure merges, missing pairs measure splits. Report pair F1 alongside exact group F1 so long lines do not mask lost dots. |
| What happened after pen-up? | Replay prefixes including removal and undo. Count delayed marks attached to the correct reference line and word via a labelled host stroke, divided by all delayed marks. Count unresolved marks as misses. Also count false attachments of punctuation, superscripts and drawing dots, revisions per edit and lines recomputed. |
| What did the reader lose? | Run identical weights and final decoding on reference lines and predicted lines. Join each page’s prose in its respective reading order with one space between lines. Retain missing and spurious text in scoring. Report strict and lenient page character and word error rates (CER/WER) and their change against reference grouping. |
| What did it cost? | On native and browser Wasm report page build and edit p50/p95 by stroke and point count, peak memory and module byte increase. Separate grouping from affected-line preview and final decoding, following the [device report][device]. |

For each [F1 score][f1], pool true positives (TP), false positives (FP)
and false negatives (FN) within the split and report
`2 TP / (2 TP + FP + FN)`. Show zero-denominator cases as undefined and
list excluded classes in macro averages. For group IoU use the
[Jaccard index][jaccard], intersection size divided by union size.
This differs from [InkFM’s box mAP][inkfm].
For transcription use [the scorer’s][eval] total scalar or whitespace-token
edits divided by total reference units, including its empty-reference rule.
Strict scores retain accents. Require exact agreement between incremental
and fresh page grouping after each edit, and between finished and batch
recognition on identical line ink per [ADR 0011][incremental].

## Recommendation for the first implementation

**Start with a deterministic spatial graph in Rust and no new weights.**
This is a proposal for [#50][issue]. Keep the page analyser internal and
upstream of [line preprocessing][features]. Borrow spatial and temporal
links from [EPAT][epat] and keep the [hand-written runtime][runtime].
Start with horizontal French and English in an editor-selected column.
Order line bands top to bottom and words left to right. Defer column
detection and arbitrary orientations.

1. **Index immutable ink.** For each stroke keep its source ordinal,
   bounding box, centre, path length, end-to-end distance and total turn.
   Preserve empty ordinals and single-point marks. Estimate local body
   height from the median positive height of nearby non-dot strokes.
   Fall back to the host’s line scale or defer grouping on degenerate ink.
   Use a spatial grid with a fixed neighbour budget plus previous and next
   capture neighbours. Cap bucket scans, break ties by source ordinal and
   flag overflow for review. Avoid a dense page-wide distance matrix.
2. **Propose lines and content jointly.** Fit local baseline bands through
   the lower edges of similarly sized neighbours. Score links by normalised
   baseline residual, horizontal gap, vertical overlap and capture distance.
   Merge strongest links first, checking the refitted band to prevent one
   tall stroke bridging rows. Prefer repeated baseline-aligned runs for
   text, connected contours and long connectors for drawing, and stacked
   runs separated by a bar, raised indices or operator clusters for maths.
   Form drawing and maths regions from connected neighbours of the same
   class. Keep labels inside a diagram eligible for text. Following
   [CASIA][casia], do not infer maths from a lone digit or variable.
   Leave close calls such as a lone minus, underline or fraction bar
   unresolved. Allow a host override.
3. **Use ruling as a soft preference.** Map the host’s grid to ink units.
   Reward alignment to major Seyès baselines. Use minor guides for height
   only. On uniform grids test multiple row spacings and phases against
   observed baselines. Permit skipped rows, drift, rotated paper and margin
   notes. Fall back to fitted bands if alignment is poor. Never create or
   erase traces for the background. Treat hand-drawn rules as ink.
4. **Group words and revisit marks.** Within each line project body boxes
   onto the baseline and sort those projections for layout only. Compare
   gaps in local height units against a validation threshold, adapting to
   the line’s median gap when enough examples exist. Keep apostrophes and
   hyphens as candidates inside a word. Score small detached marks against
   nearby bodies across word and line boundaries using horizontal alignment,
   expected vertical offset and a weak recency preference. Require a clear
   margin over punctuation, drawing and math alternatives. Retain uncertain
   marks for the next edit. Use decoded spaces and [character spans][architecture]
   to refine selection where available. Never decode guessed words separately.
5. **Rebuild affected lines.** Recompute the page partition from scratch
   first and compare membership and geometry by stable host IDs. Build each changed
   text line in original capture order with a local-to-page index map.
   For inline maths, keep both prose fragments in the same logical line,
   omit formula strokes from prose input and retain their region for the
   editor. Measure the gap’s effect on decoding. Use one
   [request per line][incremental], discard
   stale revisions and start a fresh request after finalisation. Translate
   ranges for highlighting through the map. Leave [v1 snapshots][v1] and
   the [InkML profile][profile] unchanged.

**Example test.** Suppose strokes 0 and 1 form two words on line A,
stroke 2 starts line B and stroke 3 dots an `i` in word one. Expect A to
use `[0, 1, 3]`, B to use `[2]` and the first word to own `{0, 3}`.
Line-local stroke 2 in A maps to page stroke 3. Reopen A if finalised.
If the dot was first assigned to B, invalidate B too. Undo must restore
the earlier partition. Preserve the dot’s one-point range `[0, 1)` as in
the [result contract][v1]. Test attachment even if CTC leaves it unaligned.

### Data and decision to proceed

The [fixture generator][fixtures] uses `layout_french_hand` and
`export_inkml` for seeded French and English. The [synthesiser][synth]
and [augmentation code][augment] retain letter indices and pen lifts.
Proposed extensions for [#50][issue] follow.

- Begin with tiny hand-authored synthetic fixtures under `eval/fixtures/`.
  After [data approval][rules], compose Cursive lines from cleared prompts.
  Vary hands, spacing, slope, baseline drift, margins and ruling. Add
  separately generated arrows, boxes, graphs, fractions and superscripts.
  Schedule complete detached strokes immediately, after another word or
  after the next line, assigning consistent synthetic times. Keep source
  labels independent of the grouping rules.
- Record page order, ruling transform, stroke class, region, line, word,
  transcript, host mark association and edit sequence in separate truth
  files. Keep larger outputs under ignored paths with explicit inputs,
  seeds, versions, parameters and hashes per [project rules][rules].
  Seek approved mixed pages with human-verified memberships and naturally
  late marks. The [adult contribution draft][consent] covers word and line
  evaluation only and bars collection under the draft. Children’s ink
  requires [M5.4 and separate review][policy].
- Compare capture-adjacent grouping, spatial links, ruling and mark
  reassignment by adding one step at a time. Include deliberately wrong
  ruling metadata. Keep additions that improve held-out grouping and
  delayed-mark accuracy without worsening strict page CER/WER or exceeding
  the agreed device budget. If maths and drawing remain confused on
  approved pages, test a small learned classifier on the same features
  before graph attention. Follow [ADR 0002][rust] for Julia training,
  shared Rust features, safetensors and parity tests. Leave real-page
  accuracy open until suitable evaluation data are approved.

[issue]: https://github.com/InkCommons/inkcommons-recognition/issues/50 "Accessed 2026-12-17"
[plan]: https://github.com/InkCommons/inkcommons-recognition/blob/b98133c14eaab0dcd59997f4a525491f46de67e2/ROADMAP.md "Accessed 2026-12-17"
[rules]: https://github.com/InkCommons/inkcommons-recognition/blob/b98133c14eaab0dcd59997f4a525491f46de67e2/AGENTS.md "Accessed 2026-12-17"
[architecture]: https://github.com/InkCommons/inkcommons-recognition/blob/b98133c14eaab0dcd59997f4a525491f46de67e2/docs/architecture.md "Accessed 2026-12-17"
[rust]: https://github.com/InkCommons/inkcommons-recognition/blob/b98133c14eaab0dcd59997f4a525491f46de67e2/docs/adr/0002-online-recognition-rust-wasm.md "Accessed 2026-12-17"
[runtime]: https://github.com/InkCommons/inkcommons-recognition/blob/b98133c14eaab0dcd59997f4a525491f46de67e2/docs/adr/0005-inference-runtime.md "Accessed 2026-12-17"
[features]: https://github.com/InkCommons/inkcommons-recognition/blob/b98133c14eaab0dcd59997f4a525491f46de67e2/docs/adr/0007-line-features-v1.md "Accessed 2026-12-17"
[incremental]: https://github.com/InkCommons/inkcommons-recognition/blob/b98133c14eaab0dcd59997f4a525491f46de67e2/docs/adr/0011-incremental-recognition.md "Accessed 2026-12-17"
[bench]: https://github.com/InkCommons/inkcommons-recognition/blob/b98133c14eaab0dcd59997f4a525491f46de67e2/docs/research/rust-runtime-survey.md "Accessed 2026-12-17"
[v1]: https://github.com/InkCommons/inkcommons-recognition/blob/b98133c14eaab0dcd59997f4a525491f46de67e2/docs/spec/recognition-result.md "Accessed 2026-12-17"
[profile]: https://github.com/InkCommons/inkcommons-recognition/blob/b98133c14eaab0dcd59997f4a525491f46de67e2/docs/spec/inkml-profile.md "Accessed 2026-12-17"
[ink]: https://github.com/InkCommons/inkcommons-recognition/blob/b98133c14eaab0dcd59997f4a525491f46de67e2/crates/recognizer/src/ink.rs "Accessed 2026-12-17"
[eval]: https://github.com/InkCommons/inkcommons-recognition/blob/b98133c14eaab0dcd59997f4a525491f46de67e2/docs/evaluation.md "Accessed 2026-12-17"
[device]: https://github.com/InkCommons/inkcommons-recognition/blob/b98133c14eaab0dcd59997f4a525491f46de67e2/eval/reports/m3.3-wasm-budget.md "Accessed 2026-12-17"
[policy]: https://github.com/InkCommons/inkcommons-recognition/blob/b98133c14eaab0dcd59997f4a525491f46de67e2/docs/data-policy.md "Accessed 2026-12-17"
[consent]: https://github.com/InkCommons/inkcommons-recognition/blob/b98133c14eaab0dcd59997f4a525491f46de67e2/docs/data/contribution-protocol.md "Accessed 2026-12-17"
[fixtures]: https://github.com/InkCommons/inkcommons-recognition/blob/b98133c14eaab0dcd59997f4a525491f46de67e2/crates/fixtures/src/main.rs "Accessed 2026-12-17"
[synth]: https://github.com/InkCommons/inkcommons-recognition/blob/b98133c14eaab0dcd59997f4a525491f46de67e2/crates/synth/src/main.rs#L215-L245 "Accessed 2026-12-17"
[augment]: https://github.com/InkCommons/inkcommons-recognition/blob/b98133c14eaab0dcd59997f4a525491f46de67e2/crates/synth/src/augment.rs "Accessed 2026-12-17"
[register]: https://github.com/InkCommons/inkcommons-recognition/blob/b98133c14eaab0dcd59997f4a525491f46de67e2/data/datasets.toml "Accessed 2026-12-17"
[casia-id]: https://github.com/InkCommons/inkcommons-recognition/blob/b98133c14eaab0dcd59997f4a525491f46de67e2/data/datasets.toml#L348-L365 "Accessed 2026-12-17"
[iam-id]: https://github.com/InkCommons/inkcommons-recognition/blob/b98133c14eaab0dcd59997f4a525491f46de67e2/data/datasets.toml#L39-L55 "Accessed 2026-12-17"
[ub1]: https://github.com/InkCommons/inkcommons-recognition/blob/b98133c14eaab0dcd59997f4a525491f46de67e2/data/datasets.toml#L249-L265 "Accessed 2026-12-17"
[ub2]: https://github.com/InkCommons/inkcommons-recognition/blob/b98133c14eaab0dcd59997f4a525491f46de67e2/data/datasets.toml#L268-L284 "Accessed 2026-12-17"
[unipen-id]: https://github.com/InkCommons/inkcommons-recognition/blob/b98133c14eaab0dcd59997f4a525491f46de67e2/data/datasets.toml#L99-L119 "Accessed 2026-12-17"
[math-id]: https://github.com/InkCommons/inkcommons-recognition/blob/b98133c14eaab0dcd59997f4a525491f46de67e2/data/datasets.toml#L122-L142 "Accessed 2026-12-17"
[crohme-id]: https://github.com/InkCommons/inkcommons-recognition/blob/b98133c14eaab0dcd59997f4a525491f46de67e2/data/datasets.toml#L145-L162 "Accessed 2026-12-17"
[synth-id]: https://github.com/InkCommons/inkcommons-recognition/blob/b98133c14eaab0dcd59997f4a525491f46de67e2/data/datasets.toml#L227-L244 "Accessed 2026-12-17"
[grammar]: https://cdn.iiit.ac.in/cdn/cvit.iiit.ac.in/images/ConferencePapers/2004/anoop04robust.pdf "Accessed 2026-12-17"
[iam-paper]: https://www.dfki.de/fileadmin/user_upload/import/5238_das-2010-IAMonDo.pdf "Accessed 2026-12-17"
[sense]: https://www.sciencedirect.com/science/article/pii/S0957417421000294 "Accessed 2026-12-17"
[symbols]: https://rdg.ext.hitachi.co.jp/iwfhr9/AfterWS/IWFHR9-Proceedings/docs/095_x_shilman-Recogn.pdf "Accessed 2026-12-17"
[lines]: https://nlpr.ia.ac.cn/2011papers/gjhy/gh44.pdf "Accessed 2026-12-17"
[epat]: https://www.sciencedirect.com/science/article/pii/S0031320321000467 "Accessed 2026-12-17"
[tohs]: https://www.sciencedirect.com/science/article/pii/S0031320323008282 "Accessed 2026-12-17"
[inkfm]: https://arxiv.org/pdf/2503.23081 "Accessed 2026-12-17"
[delay]: https://myweb.sabanciuniv.edu/berrin/files/2018/12/delayed-2018.pdf "Accessed 2026-12-17"
[paper]: https://www.clairefontaine.com/collection/metric/?filter_spec_reglure=seyes-grands-carreaux "Accessed 2026-12-17"
[sizes]: https://www.hema.com/fr-fr/papeterie/cahiers-carnets/cahiers "Accessed 2026-12-17"
[school]: https://eduscol.education.gouv.fr/sites/default/files/document/guide-pour-enseigner-la-lecture-et-l-ecriture-au-cp-67854.pdf#page=76 "Accessed 2026-12-17"
[cayer]: https://cayer.fr/blog/cahier-seyes-a-quoi-servent-les-lignes/ "Accessed 2026-12-17"
[windows]: https://learn.microsoft.com/en-us/windows/apps/design/input/convert-ink-to-text "Accessed 2026-12-17"
[nodes]: https://learn.microsoft.com/en-us/uwp/api/windows.ui.input.inking.analysis.inkanalysisnodekind "Accessed 2026-12-17"
[pencil]: https://developer.apple.com/documentation/pencilkit/recognizing-handwriting-and-converting-to-text "Accessed 2026-12-17"
[hit]: https://developer.apple.com/documentation/pencilkit/pkstrokerecognizer/searchresult "Accessed 2026-12-17"
[google]: https://developers.google.com/ml-kit/vision/digital-ink-recognition/ "Accessed 2026-12-17"
[android]: https://developers.google.com/ml-kit/vision/digital-ink-recognition/android "Accessed 2026-12-17"
[jiix]: https://developer.myscript.com/docs/sdk/4.5/reference/jiix/ "Accessed 2026-12-17"
[pen]: https://xournalpp.github.io/guide/tools/pen/ "Accessed 2026-12-17"
[plugin]: https://lellep.xyz/xournalpp_htr/user_guide/ "Accessed 2026-12-17"
[word]: https://lellep.xyz/xournalpp_htr/models/word_detector_online/ "Accessed 2026-12-17"
[iamdo]: https://fki.tic.heia-fr.ch/databases/iam-online-document-database "Accessed 2026-12-17"
[iam-terms]: https://fki.tic.heia-fr.ch/databases "Accessed 2026-12-17"
[casia]: https://nlpr.ia.ac.cn/databases/CASIA-onDo/index.html "Accessed 2026-12-17"
[iam-use]: https://fki.tic.heia-fr.ch/databases/download-the-iam-on-line-handwriting-database "Accessed 2026-12-17"
[ub]: https://www.buffalo.edu/cubs/research/datasets.html "Accessed 2026-12-17"
[unipen]: https://zenodo.org/records/1195803 "Accessed 2026-12-17"
[math]: https://github.com/google-research/google-research/blob/master/mathwriting/archive_readme.md "Accessed 2026-12-17"
[crohme]: https://zenodo.org/records/8428035 "Accessed 2026-12-17"
[quick]: https://github.com/googlecreativelab/quickdraw-dataset "Accessed 2026-12-17"
[f1]: https://developers.google.com/machine-learning/crash-course/classification/accuracy-precision-recall "Accessed 2026-12-17"
[pairs]: https://nlp.stanford.edu/IR-book/pdf/irbookonlinereading.pdf#page=396 "Accessed 2026-12-17"
[jaccard]: https://tsapps.nist.gov/publication/get_pdf.cfm?pub_id=824637#page=5 "Accessed 2026-12-17"
[kondate]: https://web.tuat.ac.jp/~nakagawa/database/en/kondate_form.pdf "Accessed 2026-12-17"
[kondate-use]: https://web.tuat.ac.jp/~nakagawa/database/en/kondate_proc.html "Accessed 2026-12-17"
