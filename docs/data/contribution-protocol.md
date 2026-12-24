# M1.5 · Volunteer handwriting for recognition tests

**Status: collection is open by e-mail** since the maintainer decision of
2026-12-19 (see [collection by e-mail](#collection-by-e-mail)). The site
has no server: writers export a ZIP on the capture or evaluation page and
send it themselves. The participant notice is final, version 1.3 of
2026-12-24 (1.0, plus the optional writer profile of ADR 0042 in 1.1, the
style measurement for training of ADR 0043 in 1.2, and in 1.3 the style
measurement sentence without its promise that signatures and names are
never generated), in
[English](consent-en.md) and [French](consent-fr.md); the
two versions are equivalent. The parts of this protocol about a receipt,
an online withdrawal page and an intake server remain a draft for any
future intake with a server. This protocol is not legal advice.

## Scope and responsibility

Build a private, fixed test set of real French and English handwriting to
measure how accurately a recogniser transcribes words and lines. Publish only
aggregates that pass an anonymity review. Training models is allowed only
for writers who tick its separate, optional box (see [credit and
uses](#credit-and-uses)). Exclude commercial processing of personal data,
tuning on the test set, writer identification, profiling, decisions about
people and public release of volunteer ink, whatever the writer ticked.
Profiling here means inferring anything about the person (identity,
health, personality, age or any other trait) from their handwriting; the
style measurement for private synthetic training data described below is
not profiling.
Generating handwriting in a contributor's style is allowed only privately,
as synthetic training data, for a contributor who ticked training under
notice 1.2 or later (ADR 0043). The style measurements and the generated
ink are never published. Style measurement is covered by the training
choice from notice 1.2; captures recorded under an earlier notice are
never style-measured. Notice 1.2 also promised that signatures and names
are never generated: captures recorded under notice 1.2 keep that
promise, and their names and signatures are never generated. Any
other new purpose needs a new review, notice and separate consent before
use. Keep ordinary recognition
local and independent of participation.

Accept only adults aged 18 or over, of legal age where they live, copying
prompts in their own hand. Use voluntary self-declaration. Avoid recruitment
through anyone who can penalise refusal. Stop if age or freedom to choose is
in doubt. Exclude children's ink even with parental permission. M5.4 needs
its own protocol, academic partner and ethics review.

Adults only, in practice:

- **Every entry point says it first.** The capture pages and the
  contributor path state "adults only" before the first prompt, and the
  e-mail body repeats the writer's declaration (see
  [collection by e-mail](#collection-by-e-mail)). Nothing on the site
  targets minors: no child-oriented wording, no school-level recruitment.
- **No recruitment through dependence.** The maintainer does not invite
  their own students, or anyone they grade or supervise, to contribute,
  even adults, since refusal may not feel free. Generic public links are
  fine.
- **The register keeps the notice version.** File each ZIP with
  `--notice 1.3` (or the version in force): the consent register records
  the notice version only when it is given. The declaration itself is the
  act of sending under that notice; the register never stores a date of
  birth or an identity document.
- **If a contribution may come from a minor** (content, writer's message
  or later notice): erase it at once with
  `inkinbox request ADDRESS erase --confirm --reason rejected`
  ([requests runbook](requests.md)), not `restrict`, which only stops
  training. `erase` starts by blocking every use: it marks the entries
  restricted, so no training run selects them, then removes every copy it
  can reach, verifies and records the proof. Work through its checklist
  and reply to the sender without asking for proof of age. Models already trained are not recalled, as
  for any withdrawal; the next training run no longer sees the ink.

Maintainer decisions of 2026-12-19, applied in notice version 1.0:

- **Controller** — Sébastien Celles, the maintainer, as a private
  individual, the only person who determines purposes and means
  (Art. 4(7)). Contact:
  the published collection address of [collection by e-mail](#collection-by-e-mail).
  No postal address is published. No data protection officer: none of the
  cases of Art. 37(1) applies. No representative: the controller is
  established in the EU (Art. 27).
- **Recipients and places** — no one but the controller receives the ink.
  E-mail transits through the writer's provider and the controller's
  e-mail provider (Gmail), which may process data outside the EEA. ZIPs
  and the consent register live on the controller's own server in France.
  Training uses temporary copies on the controller's own compute machine,
  also in France, deleted after each run. No processor contract is needed
  for these machines.
- **Retention** — see [storage, expiry and publication](#storage-expiry-and-publication).
- **No publication of volunteer ink** — see [credit and uses](#credit-and-uses).
- **Rights** — by e-mail, see [withdrawal, deletion and other rights](#withdrawal-deletion-and-other-rights).

Still to do before any intake with a server, with owners, dates and versions:

- **Controller and legal reviewer** — check applicable jurisdictions, age
  assurance, consent and licence choices, biometric risks, the necessity of
  each field, prompt rights, retention, lawful bases, transfers and the two
  notices against the actual system. Check the credit choice and training
  opt-in: public names in a small cohort, retention of names, whether
  trained weights hold personal data that withdrawal should reach, and the
  release terms of models trained on volunteer ink. Complete the DPIA
  screening below.
  Confirm that restricting pseudonymous ink and anonymising only the
  published results meets the [data policy](../data-policy.md). If the
  policy requires anonymous source traces, keep collection closed.
- **Operator** — test refusal, receipt recovery, withdrawal, deletion after
  restore, split checks and report disclosure controls with synthetic data.
  Document the processing and incident response plan. Obtain controller
  sign-off and maintainer dataset approval before any real pilot.

## Permission to process and rights in contributions

Use consent under [GDPR][gdpr] Arts. 4(11), 6(1)(a) and 7 for collection,
quality checks, restricted evaluation and anonymising the results. Follow
[CNIL guidance on consent][consent] and [transparency][notice]. Refusal
only prevents contribution. Do not collect optional fields by default.
Record evidence of the choice and make withdrawal equally easy.
For proof of consent and handling rights requests, document the specific
legal duties under Arts. 7(1) and 12–20 and confirm Art. 6(1)(c) applies
only to the extent necessary. Review any network or security processing
separately before deployment. Consent cannot cover earlier collection.

Handwriting can identify a person. A pseudonymous writer key lets us link
sessions without names. An outsider could still recognise the strokes or
match them to another sample. Treat traces, labels, keys and metadata as
personal data (Arts. 4(1), 4(5), 5 and 25). Under Art. 4(14), check whether
specific technical processing of behavioural characteristics allows or
confirms unique identification. Art. 9(1) specifically covers biometric data
processed to uniquely identify someone. Recognising text alone does not
settle the classification. Never match writers by pen dynamics or infer
health or other sensitive traits. If special categories may be involved,
halt and obtain legal assessment of Art. 9, any applicable exception and
national rules. These forms do not seek an Art. 9 exception.

**Proposed licence for the writer's own contribution** — [CC BY 4.0][by].
It preserves credit and provenance through the credit the writer chooses:
the shared pseudonym “InkCommons volunteers” by default, or a name or
pseudonym of their choice (§3(a)(1)(A)(i)). Writer keys are never published. Where rights exist,
it permits copying, adaptation and sharing, including commercially. When
sharing, retain required credits and notices, link the licence and source
where applicable, mark changes and honour applicable credit removal requests
(§§2–3). Keep the prompt terms separate.

The grant is irrevocable for compliant users. It supplies no GDPR basis or
access entitlement. Our purpose and controls limit evaluation. CC BY itself
allows wider reuse. Explain this before a separate licence choice.

**What the licence is for** (maintainer decision of 2026-12-19). Volunteer
ink is never published, whatever the writer ticks, so no one but the
controller receives it under the licence. The grant covers any rights the
writer may have in the handwriting, so that trained models, scores and
other results can be shared, including commercially. Withdrawal stops the
controller's use of the ink whatever the licence says: consent, not the
licence, is the basis for processing. A public dataset of volunteer ink
would need a new notice and a separate consent.
Counsel must check authorship, third-party and database rights, the limited
waiver or non-assertion in §2(b)(1), collective credit and whether requiring
this grant for entry is proportionate and compatible with free consent. If
unresolved, keep intake closed and reconsider a narrower grant.

## Credit and uses

Maintainer decisions of 2026-12-18, recorded in
[ADR 0025](../adr/0025-contributor-credit-and-uses.md) and its amendment of
2026-12-19, and applied in notice version 1.0.

- **Credit.** The writer picks one option at export. **Anonymous** is
  preselected: credit only under “InkCommons volunteers” and no name is
  stored. **Named** shows a name or pseudonym of their choice in the
  dataset credits. Never require a real name or check it as one. Explain
  that handwriting can identify a person, so “anonymous” means “without
  your name”, not untraceable.
- **Uses.** Both boxes are optional and unticked, and export works with
  neither. With none ticked the ZIP is a personal export, not a
  contribution. Evaluation is the contribution. Training models is an
  extra on top of evaluation, with its own unticked box, available only
  while evaluation is ticked. Refusing it has no other effect.
- **What counts as a contribution.** Only a ZIP with evaluation and the
  CC BY 4.0 licence ticked (`"publishable": true`), sent by e-mail as
  described in [collection by e-mail](#collection-by-e-mail). Personal
  exports, ZIPs without a licence and capture files from before these
  choices (manifest version 1) are never contributions.
- **Changing or withdrawing.** Either choice can change at any time, by
  e-mail as in [collection by e-mail](#collection-by-e-mail). A credit
  change applies to the next published credits file.
  Withdrawing training excludes the ink from every later training run.
  Models already trained keep what they learned: earlier training cannot
  be undone and released weights are not recalled. Withdrawing evaluation
  is a full withdrawal (see below).
- **Publishing names.** Keep names only in the consent register. Publish
  them as a credits file next to the model cards and result reports trained
  or measured on volunteer ink (never next to the ink, which is not
  published), one name per line,
  deduplicated and sorted, never linked to writer keys, samples, languages,
  splits, dates or counts in any public output.
- **Capture files.** The capture page writes both choices in the
  `contributor` object of its ZIP manifest. Intake rejects ZIPs without
  evaluation, moves any name to the register and keeps a manifest without
  it.
- **Licence in capture files.** The CC BY 4.0 grant proposed above is an
  explicit, unticked box on the capture and evaluation pages, required as
  soon as a use is ticked. The manifest records it as
  `"licence": { "id": "CC-BY-4.0", "url": "…", "accepted": true }` with
  `"publishable": true` when evaluation is also allowed
  ([ADR 0025](../adr/0025-contributor-credit-and-uses.md#licence-in-the-capture-zip-manifest)).
  Treat a ZIP without `licence`, or with `publishable` false, as **not
  publishable**: intake rejects it as a contribution, whatever its uses
  say. Personal and adaptation exports never carry a licence.
  `publishable` keeps its format meaning (a contribution with the licence);
  under notice version 1.0 it never allows publishing the ink itself.

## Input method and readings

Maintainer decision of 2026-12-19. Both additions are optional in the
format, so older capture files stay valid.

- **Input method.** Before any export, the capture, evaluation and maths
  pages ask how the ink was written: finger, stylus on the screen (tablet,
  phone, pen display or 2-in-1 laptop), graphics tablet without a screen,
  mouse, trackpad or other. The page preselects a guess from the pointer
  types of the samples and the screen's coarse or fine pointer, and the
  writer confirms or changes it. A hint shows when the choice does not
  match the pointer types recorded, without blocking export. The manifest
  records
  `"input": { "method": "finger | stylus-screen | pen-tablet | mouse | trackpad | other", "detail": "…", "guessed": "…" }`.
  `guessed` is the page's guess, kept to measure how often it is wrong.
  `detail` is present only with `other`: a short free text (at most 64
  characters, same characters as a credit name). The page asks for no
  personal or brand information in it, and intake erases a detail that
  contains either. No device model, make or brand is ever asked for.
  `device` (unspecified, phone, tablet, computer) is kept as before.
- **Older files.** A ZIP without `input` (manifest version 1, or version 2
  written before this field) reads as method `unknown`. Readers never guess
  it afterwards.
- **Readings.** Evaluation ZIPs may keep, for each sample, what the model
  read: `"reading": { "text", "errors", "cer", "model": { "id", "revision" }, "outputType", "decoding" }`,
  where `errors` is the edit distance to the prompt, `cer` is `errors`
  divided by the prompt length, `revision` is the Hugging Face commit of the
  model (or `local` for a model loaded from disk) and `decoding` holds the
  settings of the run (beam width, language model and similar). A
  manifest `run` summarises the session:
  `"run": { "at", "set", "count", "skipped", "exact", "cer", "threshold": { "exact", "cer" }, "low" }`,
  with `at` an ISO 8601 UTC time and `count` equal to the number of
  samples, each carrying a reading. Readings are recognition annotations:
  intake stores them separately from the ink (step 5 below) and they never
  change the reference text.
- **Readings after adaptation.** When the writer adapts the model to the
  run on the evaluate page (the writer head of ADR 0018, rebuilt from the
  run's samples as in ADR 0019, with part of them held out), each sample may
  also keep what the adapted model read:
  `"adaptedReading": { "text", "errors", "cer", "model", "outputType", "decoding", "adapter", "split" }`.
  The first six fields are those of `reading`, with the same `model` and
  `outputType`. `adapter` is the SHA-256 (lowercase hex) of the personal
  adapter file (`.icwa`) that read it, the same for every sample of a ZIP.
  `split` is `train` when the sample trained that adapter and `heldout` when
  it was kept out to measure it: only `heldout` samples measure the
  adaptation. The adapter file is personal and never goes in a ZIP. A sample
  with `adaptedReading` also has `reading`; both are optional.
- **Pressure range.** Each sample records `"pressure": { "min", "max" }`, the
  lowest and highest value of its F channel while writing, next to
  `pointerTypes`. Lift points are left out: points with pressure 0, which a
  PointerEvent reports when no button is pressed (`buttons == 0`), as for the
  pen-up point that ends each stroke. If every point has pressure 0 the range
  is 0 to 0. Readers recompute the range from the ink with this rule, also
  for older ZIPs; a stored range that still includes the lift points (the
  earlier definition) is accepted, and one matching neither is rejected. Equal
  values mean the device reported no pressure or a constant one. With
  `pointerTypes` of `mouse` and a pen input method, that tells a pen reaching
  the browser as a mouse (tablet driver in mouse or relative mode) from real
  mouse input. A pen can also reach the browser as `mouse` with its real
  pressure (values other than 0 and 0.5, the only ones a mouse reports):
  the capture page counts such strokes as a pen for its guess of the input
  method, and the intake counts them as pen strokes reported as mouse.
  `pointerTypes` always keep the browser's raw values. Readers check it
  against the ink; older files have none.
- **Guide geometry.** The writer can set the size of the pad's guides
  (x-height, from 16 to 96 CSS px; the line height follows with fixed
  ratios). Each sample may record the guides it was written on,
  `"guides": { "xHeight", "lineHeight", "baselineY", "unit": "CSS px" }`, in
  exactly the frame of the ink's X and Y: `xHeight` the lowercase height the
  paper rules (from the baseline to the dashed midline for writing lines,
  one square for grid, one interline, a quarter of `paperSize`, for
  Seyès), `lineHeight` one writing line of the pad, `baselineY` the first
  writing line's baseline, a line of the paper (main lines at
  `baselineY + k · paperSize`, a Seyès margin at `margin · paperSize` from
  the left). Ink is never rescaled when the guides change.
  Site exports made before 2026-12-19 (site PR #87) recorded `xHeight` as
  `lineHeight / 3.846`, which followed the pad's height and was too large,
  up to 2.7 times, when the pad was taller than its ruling (full screen).
  For those, readers take the x-height from `paperSize` when present
  (`paperSize`, or `paperSize / 4` for `"seyes"`); `baselineY`,
  `lineHeight`, `paperSize` and the ink are right as recorded. Normalisation and analysis
  may use the field; recognition normalises from the ink and does not need
  it. Optional: older files have none, and readers ignore it if they do not
  use it.
  The guides may also record the paper shown behind the pad, with three
  optional keys: `paper`, one of `"none"`, `"baseline"`, `"lines"` (writing
  lines: baseline and x-height line), `"grid"` or `"seyes"` (Seyès ruling);
  `paperSize`, the spacing of the drawn ruling in CSS px (from 0.001 to
  10000: the lowercase height for baseline and lines, one square for grid,
  one main 8 mm interline for Seyès), only with a `paper` other than
  `"none"`; and `margin`, the Seyès margin in main squares from the left
  edge (integer 0 to 3), only with `"seyes"`. A fourth optional key,
  `ruling`, names the catalogue ruling drawn behind the pad: an id of the
  InkCommons Core notebook rulings catalogue, listed in
  [`schema/ruling-ids.json`](../../schema/ruling-ids.json) (for example
  `"fr-seyes-2"`, `"de-lineatur-1"`, `"cn-tianzige-14"`). It is only valid
  with a `paper` other than `"none"`, which then gives the closest of the
  five papers, so readers that ignore `ruling` still see a sensible paper.
  Writers keep these keys when present and never add them; files without
  them read as before.
- **Drawn prompts.** Runs drawn from the text prompt pools record the
  pool, its hash, the seed and the drawn prompt ids in `draw`, and each
  sample its prompt id, category and reading type
  ([text-prompts.md](text-prompts.md)). The prompts were written by the
  project (CC0 1.0) and every character is in the model alphabet.
- **Page language and decimal separators.** Maintainer decision of
  2026-12-19. The pages show decimal numbers in the language of the page:
  a decimal comma in French (`3,14`, LaTeX `3{,}14`), a decimal point in
  English (`3.14`). French thousands are grouped with a narrow no-break
  space (U+202F), never a comma. The rules:
  - one canonical prompt is stored (prompt pools and formula lists are not
    duplicated per language);
  - the truth exported in the ZIP is exactly the form the page showed;
  - each sample may record the page language, `"lang": "fr" | "en"`;
  - validators, converters and `inkinbox` accept both forms and normalise
    nothing silently; scoring adds a separate separator-insensitive view
    (`separator` rows of `inkrec score`, `separator_*` rows of
    `inkrec score-math`, see [evaluation.md](../evaluation.md)).

  `lang` is the language of the page when the run started, so decimals
  follow it; the prompt list's language (`list` or the manifest
  `language`) only selects the prompts and the decoding languages. A
  French list run on an English page therefore records `"lang": "en"`.
  For words and numbers, `lang` is optional and the reference text keeps
  the comma or the point it was written with, whatever `lang` says. The
  prompt pool rule (which prompts follow the page language) is in
  [`data/prompts/text-v2/README.md`](../../data/prompts/text-v2/README.md).
  For maths formulas, `lang` also decides which form `latex` must have, and
  `model_shown` records whether the writer opened the handwritten version of
  the formula ([math-capture.md](math-capture.md#page-language-decimals-and-the-handwritten-model)).
  Files without these keys stay valid. `lang` goes to the private words
  index of `inkinbox` and, for maths, to the corpus index.
- **Writing times.** Since 2026-12-19 each sample of the word capture
  (manifest version 2, `word-NNNN.inkml`), the maths capture and the
  multi-line capture may record when it was written, right after `lang`
  (after `model_shown` for maths): `"startedAt"`, the first pen-down, and
  `"endedAt"`, the last pen-up (the last point of the last stroke). Both are
  ISO 8601 UTC with milliseconds and `Z`, exactly
  `^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}\.\d{3}Z$` (for example
  `2026-12-19T17:03:23.758Z`), and a real date that reads back unchanged. A
  sample has both or neither, and `startedAt <= endedAt`. With `startedAt`,
  the sample's InkML context ends with
  `<timestamp xml:id="start" timeString="…"/>` holding the same time, from
  which the T channel counts
  ([InkML profile](../spec/inkml-profile.md#capture-context-and-start-time));
  without it there is no timestamp. Files keep UTC; pages show the times in
  the reader's local time. Validators, converters and `inkinbox` check them
  and copy them unchanged (`inkinbox` private words index, maths corpus
  index); older files without them stay valid. The rule is
  `inkcommons_eval::capture_times`.
- **Metadata kept.** Input method, guess and readings go into the restricted
  submission record and, for maths, the converted corpus index (`input`
  column) and manifest (`input_methods` counts). They are used to report
  results by input method and to check the guess. A `detail` text is never
  copied to a corpus.

## Maths formulas (M8.14)

The maths mode of the capture page follows this protocol with three
differences, described in [math-capture.md](math-capture.md): prompts come
from the fixed formula list `data/prompts/math-v1.toml`, its manifest always
writes `licence`, with `accepted` false when the box is unticked, and the
writer confirms each formula as written. As for words, a session counts
only with the CC BY 4.0 box and evaluation both ticked.
Its register entry is `inkcommons-volunteer-math`, and its first set is a
test set only.

## Several lines

The multi-line mode of the capture page (`?set=multiline`) follows the
maths protocol with the prompt list `data/prompts/multiline-v1.toml`, the
kind `multiline` and per-sample confirmation; see
[multiline-capture.md](multiline-capture.md). Its captures are for
evaluation only: dev prompts go to the `valid` split, test prompts to
`test`, and none to training.

## Held-out lines

The held-out line mode of the capture page (`?set=line-heldout`, and
`&split=test` for the test prompts) follows the multi-line protocol with the
prompt list `data/prompts/line-heldout-v1.toml`, the kind `line` and
per-sample confirmation; see
[line-heldout-capture.md](line-heldout-capture.md). The prompts are in no
text prompt pool, so they evaluate a line model trained on word and
Evaluate captures. Its captures are for evaluation only, never training,
and stay private.

## Collection by e-mail

Maintainer decision of 2026-12-19. The website has no server, so
contributions arrive by e-mail at the address the maintainer chose to
publish: **`s.celles+inkcommons@gmail.com`**.

1. **On the page.** The capture page (words and maths) and the evaluation
   page show the consent block of [credit and uses](#credit-and-uses), the
   adults-only paragraph before the first prompt, the name of the notice
   file in the page language with a link to this repository, and the
   CC BY 4.0 box. After an
   export with at least one use and the licence
   ticked, a **Send by e-mail** step opens a `mailto:` link to the address,
   which is also shown as text for writers without a mail client. Without
   a use or the licence, the page says the ZIP is a personal export and
   offers no sending. The site uploads nothing.
2. **The e-mail.** The subject is
   `[InkCommons] Contribution – <kind> – <date>` in every language, where
   `<kind>` is `words`, `maths`, `evaluate words` or `evaluate numbers` and
   `<date>` is the writer's local date, `YYYY-MM-DD`. The prefilled body,
   in the interface language, asks the writer to **attach the downloaded
   ZIP** (a `mailto:` link cannot attach files) and repeats the file name,
   sample count, licence, uses and credit, then the notice version and the
   writer's declaration that they are at least 18, legally an adult where
   they live and sending their own handwriting. Sending the e-mail is the
   affirmative act that confirms this declaration. The ZIP manifest, not
   the body, is authoritative for the choices.
3. **What the writer is told** on the page, in English and French: the
   InkCommons maintainer receives the samples; they are used only for the
   ticked uses, under CC BY 4.0; the ink is never published, only
   anonymous group statistics; to withdraw, reply to the same address, and
   everything is erased except what models already learned and statistics
   already published; e-mail passes through the writer's provider's
   servers and Gmail's. The page names the full notice file.
4. **Intake.** The maintainer checks the ZIP with the capture reader:
   unmodified capture format, `publishable` true and consistent with
   `licence` and `contributor.uses`. Reject anything else, as well as
   e-mails without a ZIP, and reply to say so. Store accepted ZIPs only in
   restricted storage under ignored paths, never in Git, issues, CI or the
   Hub. Move any credit name to the consent register. `inkinbox`
   runs these checks and files the ZIP ([ingest.md](ingest.md)).
   It quarantines personal and unlicensed exports for the maintainer to
   decide instead of discarding them.
5. **Metadata kept.** From the ZIP: InkML traces (X, Y, relative time T,
   pressure F), the prompt and reference text, correction flags, language,
   list, device category, pointer types, the `contributor` object (credit,
   any name, uses) and the `licence` and `publishable` keys. From the
   e-mail, kept only in the consent register and never with the ink: the
   sender address, the date received and the subject, to process
   withdrawal and changes of choice. The e-mail body and any other
   attachment are not kept. The sender address is never published.
6. **Retention.** As in [storage, expiry and publication](#storage-expiry-and-publication):
   3 years after the writer's last contribution, reviewed every year.
   Delete the e-mail itself from the mailbox once the ZIP and register
   entry are filed.
7. **Withdrawal and other requests.** The writer replies to the same
   address, from the same sender address or with the submission date and
   subject to locate it. Handle it as in
   [withdrawal, deletion and other rights](#withdrawal-deletion-and-other-rights).
   Confirm completion by reply. A change of credit or withdrawal of
   training alone works the same way.

## Register the proposed cohort

Use the existing [dataset register](../../data/datasets.toml). This draft
creates no entry or approval.

1. Add a `[[dataset]]` with a unique versioned `id` such as
   `inkcommons-volunteers-v1`, name, HTTPS protocol URL, `mode = "online"`,
   `languages = ["fr", "en"]` and `status = "candidate"`. Use
   `licence = "unknown"` until terms are verified.
2. For `reviewing`, record the agreed licence, HTTPS `licence_url`, actual
   `checked` date, restricted `access`, `writers` and `samples` (“pending
   collection” initially). Document the combined scope in `uses` and
   `notes`. For this proposal use `evaluation = "conditional"`,
   `training = "prohibited"` and `commercial = "prohibited"` for this
   project’s processing of personal data. The words collection
   `inkcommons-volunteer-words-v1` is never used for training (maintainer
   decision, 2026-12-24, recorded in its `training_decision`): InkCommons
   models must allow commercial use, and the training opt-in does not lift
   this. Training pools refuse it ([data policy](../data-policy.md)).
   Explain the separate CC BY grant,
   consent version, prompt terms, retention and prohibition on publication
   of samples. Never include receipts or individual records.
3. Only a maintainer supplies `reviewer` and sets `status = "approved"`.
   Run `cargo run -p inkcommons-eval -- check-datasets data/datasets.toml`.
   No collection, download or use before approval. Recheck status, consent
   and expiry before every run. Update safe counts and the
   [dataset card](../templates/dataset-card.md) at each freeze. Include
   channels, sampling, label unit, recruitment bias and split limitations.

## Collection and evaluation

1. **Prepare prompts.** Pin the revision of [data/texts.toml](../../data/texts.toml)
   and run `cargo run -p inkcommons-eval -- check-texts data/texts.toml`.
   Review the source and underlying book rights for the intended territories.
   The US public-domain label and synthetic training flags alone do not
   clear this use. Preserve MIT notices. For `inkcommons-fr` and
   `inkcommons-en`, take only the final `test` rows of each words or lines
   file after `train` and `valid`. Screen out names, personal, sensitive or
   unsuitable text. Record the approved row list, hashes, selection algorithm,
   seed and versions. Check strict-normalised overlap with training and
   validation prompts across versions before use.
2. **Ask first.** Offer the chosen notice offline with empty boxes and
   equally visible decline and continue actions. Require adult confirmation,
   consent to evaluation and the distinct licence agreement for this cohort.
   Show the credit choice with anonymous preselected and the training box
   unticked. If declined,
   discard locally. Let the writer choose French or English, skip, redo,
   preview and cancel. Send only confirmed samples on explicit submission
   over an encrypted connection. No free writing, signatures, imported
   notes, third-party ink, telemetry or external recognition services.
3. **Minimise capture.** Record stroke order, X/Y coordinates and relative
   time T, with pressure F only where available and enabled. Keep units,
   sampling information, language, word or line label, prompt ID and
   reference text.
   Ask for the input method as described in
   [input method and readings](#input-method-and-readings).
   Offer the optional writer profile of
   [ADR 0042](../adr/0042-writer-profile.md)
   ([format](writer-profile.md)): the language in which the writer learned
   to write, the country where they learned to write (primary school) and
   the hand they write with, to check test coverage and report errors per
   group. Use fixed choices with "prefer not to say" preselected, state the
   purpose next to the questions, and never make an answer a condition of
   contributing. Groups under 5 writers are merged into "other" in any
   report. No age band. Never request real names, nationality, native
   language, origin, school names, dates of birth, current location or
   residence, device IDs or contact details in the dataset. A credit
   name is optional, chosen by the writer and kept only in the register. Disable IP,
   header and payload logging, including at the host.
4. **Issue a private receipt.** Generate a random writer key and an independent
   high-entropy secret using a cryptographic random generator. Never derive
   them from identity, handwriting or experiment seeds. Give the writer the
   secret, submission reference, notice, choices, date and withdrawal
   instructions. Store only a verifier for the secret in a separate
   restricted register linked to the key. Include the adult declaration,
   notice, consent and licence versions, credit choice and any credit name,
   allowed uses, language, optional field choices,
   affirmative actions, timestamp, expiry and sample IDs. Reuse the key via
   the receipt across sessions, devices and languages. Never put secrets in
   URLs, logs or public issues.
5. **Check each submission.** Reject and erase the whole affected sample on
   unexpected identifiers, personal content, invalid traces or a copying
   mismatch. Reject the submission if permission or eligibility is missing.
   Preserve accepted InkML exactly. Store references, corrections and
   recognition annotations separately. Never silently edit or drop strokes.
6. **Freeze the test set.** Follow [evaluation.md](../evaluation.md).
   Assign every writer without the training opt-in to test. Opted-in
   writers stay in test unless a seeded writer-level assignment, recorded in
   the freeze manifest, places them in train or valid. A writer used for
   training never returns to test. Enforce one split for all sessions,
   languages, derivatives and lawfully linked corpora. Check writer and transcript
   overlap before freezing and before training any system being compared.
   Exclude conflicts. If a returning writer lacks a receipt or links cannot
   be verified, keep results exploratory and outside the fixed benchmark.
   Never train or tune on test samples or their transcripts. Train only on
   ink from opted-in writers assigned to train or valid, and recheck their
   choice before every run.
7. **Score privately.** Freeze a restricted, versioned real test manifest
   per language, corpus and unit with sample IDs, writer keys, reference
   version, prompt provenance and exclusions. Keep per-sample outputs private.
   Report strict and lenient CER and WER separately by language and unit,
   apart from synthetic results. Version corrections and deletions and
   rescore all systems compared against the revised manifest.

## Storage, expiry and publication

Ink is stored and processed only in France, on the controller's own server
(ZIPs, consent register, intake index) and, for training runs, as temporary
copies on the controller's own compute machine, deleted after each run.
The one step outside this is e-mail in transit: the writer's provider and
the controller's e-mail provider (Gmail), which may process data outside
the EEA under its own safeguards; the e-mail is deleted once filed. Any
other host or country needs a fresh review under GDPR Chapter V and an
updated notice. Use encrypted, access-controlled storage under ignored
`data/raw/` and `data/generated/` on managed systems. Separate encryption
keys and the consent register from evaluation access. Limit access to authorised staff
and contracted processors, review permissions and audit access. No personal
data in Git, issues, CI, public reports or the Hub. Escalate suspected leaks
immediately to the controller for containment, documentation and notification
assessment under Arts. 32–34.

Retention limits, decided by the maintainer on 2026-12-19 and stated in
notice version 1.0 (Art. 5(1)(e)). They replace the earlier 12-month draft
limit and the “until withdrawal or end of project” rule of the e-mail
channel.

| Record | Limit and reason |
| --- | --- |
| The e-mail in the mailbox | Delete once the ZIP and the register entry are filed. |
| Cancelled or rejected input | Discard immediately on cancellation or rejection, including ZIPs refused at intake. Quarantined personal exports: decide within 30 days, then erase or file. |
| Accepted ink, metadata, references, manifests, scores, choices and credit names | 3 years after the writer's last contribution. A fixed test set needs the same ink to compare models over several releases. Review every year whether each writer's ink is still needed, and erase earlier when it is not or on withdrawal. |
| Temporary copies for training or evaluation runs | Delete at the end of each run and check the deletion. |
| Consent register entry (proof of consent, of choices and of withdrawal) | While the contribution is kept, in full. After erasure, `inkinbox request … erase` reduces it to a minimal entry without ink or name: dates, notice version (when recorded), choices, the erasure and a keyed hash of the sender address. Keep that as long as needed to prove consent or withdrawal, at most 5 years after the end of processing (the French limitation period for civil claims), then erase it by hand at the yearly review: `inkinbox` does not expire reduced entries. |
| Rights correspondence | Delete the e-mails once the request is closed and recorded in the register. |
| Backups | None: the private root (captures, intake records and consent register) has no backup, so an erasure leaves nothing to purge later (maintainer answer of 2026-12-20). If a backup is ever added, update the notice first and reapply every erasure before any restore. |

Before each publication, assess singling out, linkage and inference using
reasonably available information, including differences between releases
([GDPR recital 26][gdpr], [CNIL on anonymisation][anon]). Suppress small
groups, rare combinations and revealing counts. Document the assessment
and withhold results if identification remains plausible. Only genuinely
anonymous aggregate statistics may remain public indefinitely. Volunteer
ink, per-sample readings and per-writer scores are never published.

## Trained weights

Assessment of 2026-12-19, following [EDPB Opinion 28/2024][edpb] on AI
models (adopted 17 December 2024, §§ 29–58). The opinion asks whether,
with means reasonably likely to be used, the likelihood of extracting
personal data of the training writers from the model, directly or through
queries, is insignificant (§ 43). Repeat this assessment before releasing
any model trained on volunteer ink and whenever one of the facts below
changes.

- **What the models do.** The recognition models read pen strokes and
  return text from a fixed alphabet or maths symbol set, with scores.
  They are not designed to return information about the writers who
  trained them (§§ 29–30). The recognition models generate no ink and
  cannot be asked for a writer's sample. Private generation of synthetic
  training ink in a contributor's style is a separate step, described in
  [scope and responsibility](#scope-and-responsibility).
- **What they learn from.** Mostly synthetic ink from the InkCommons
  Cursive engine, with a minority of real ink from writers who ticked
  training. The texts are prompts the project wrote, so the labels hold no
  personal information. Names, sender addresses and free text never reach
  training (§§ 50–51).
- **Size and training.** Small networks (on the order of a megabyte),
  trained with early stopping on a validation split and real ink mixed
  into far larger synthetic data, which limits memorising single samples
  (§ 52). Personal writer adapters (ADR 0018) are built on the writer's own
  device from their own ink, are never sent in a ZIP and are never trained
  or released by the project.
- **Remaining risks.** Membership inference: someone who already holds a
  writer's ink might test whether similar ink was in training, from the
  model's confidence. Model inversion or reconstruction of a recognisable
  sample is not plausible for a model that outputs text. Before the first
  release of a model trained on volunteer ink, run a simple membership
  inference test on held-out against trained volunteer samples and record
  it in the model card (§ 55).
- **Conclusion.** Under these conditions the likelihood of obtaining a
  writer's ink or identity from the weights is judged insignificant, and
  released weights are treated as not containing personal data.
  Withdrawal therefore does not reach models already trained: it excludes
  the ink from every later run. Revisit this if the models become
  generative, are fine-tuned on one writer, or if the share of real ink
  grows large.

## Withdrawal, deletion and other rights

**E-mail channel (notice version 1.0).** Every request is free and goes to
the collection address.

- **Identify the writer** by the sender address of the submission, or by
  the submission date and subject the writer gives. Ask for nothing more
  than needed to locate the right entries; never ask for new handwriting
  to match. If the request comes from another address, reply to the
  original sender address to confirm before disclosing or erasing
  anything (Arts. 11–12).
- **Access and portability** (Arts. 15, 20): `inkinbox request ADDRESS
  export OUT` writes the writer's ZIPs as received (one per run of a
  session), which is the portable format, with `access.json` (register
  details, choices, history, where each capture is stored, and per sample
  the prompt, reference, times, readings and routes) and `samples.tsv`.
- **Rectification** (Art. 16): correct or remove the credit name in the
  register by hand (`inkinbox` has no command for it); it applies to the
  next credits file.
- **Restriction** (Art. 18): `inkinbox request ADDRESS restrict
  --confirm` excludes the ink from every later training run while keeping
  it for evaluation. Pausing all use while a dispute is examined is done by
  hand: route nothing from these captures until it is settled.
- **Withdrawal and erasure** (Arts. 7(3), 17): stop all use at once and
  erase as in [erasure](#erasure).
  Earlier processing stays lawful.
- **What cannot be undone**: models already trained keep what they learned
  (see [trained weights](#trained-weights)) and anonymous statistics
  already published stay online. Say so in the confirmation.
- **Timing**: answer within one month of receipt; up to two more months
  for complex or numerous requests, telling the writer within the first
  month. Explain any refusal with the right to complain to the CNIL or
  another supervisory authority, and to a court (Arts. 12(3)–(4), 77, 79).
- **Record.** `restrict` and `erase` are dated in the entry's history, and
  each erasure leaves a proof in `consent/erasures.jsonl`. Operator steps:
  [requests.md](requests.md).

The points below apply to a future intake with a server and receipts.

1. Offer a free online withdrawal action using the receipt, as easy as
   submission, and a private contact for help or other requests. Allow
   removal of optional details alone. If the receipt is lost, seek only
   proportionate additional evidence, such as a saved submission reference.
   Verify control of the receipt or equivalent evidence before disclosing
   data. A reference alone only locates a record. Never request new
   handwriting for matching. Explain if identification remains impossible
   and allow further evidence (Arts. 11–12).
2. A writer can change the credit or withdraw training alone with the
   receipt. Apply it to the next credits file and every later training
   run, as in [credit and uses](#credit-and-uses).
   On full withdrawal stop consent-based processing immediately. Block pending
   jobs and releases. Locate all sessions via the writer key. Erase without
   undue delay across active stores, derivatives, indexes, caches, exports,
   per-sample reports, consent links and processor copies. Apply the same
   purge at expiry. Verify that no copy remains, confirm completion to
   the writer and record the outcome.
   Document and explain any narrow legal retention exception after review.
   Never assume a research exemption (Art. 17).
3. Notify recipients of correction, restriction or erasure unless impossible
   or disproportionate and identify recipients on request (Art. 19).
   Withdrawal leaves earlier lawful processing intact. Published anonymous
   totals cannot be separated by writer or recalled from others. Models
   already trained on opted-in ink cannot be untrained. Exclude the ink
   from later training and say so in the confirmation. If personal
   data became public, remove controlled copies and take reasonable steps
   under Art. 17(2) where applicable to notify other controllers about links
   and copies. Recovery of all third-party copies cannot be guaranteed.
4. Provide secure access, correction, restriction, erasure and portability
   where applicable (Arts. 15–20). Answer without undue delay and within
   one month of receipt. If complexity or volume requires up to two further
   months, explain the extension within the first month. Explain refusals,
   complaint and judicial remedies within one month. The Art. 21 objection
   to processing under Art. 6(1)(e) or (f) is distinct from withdrawal here.

## Erasure

The maintainer runs `inkinbox request`, as in the runbook
[requests.md](requests.md); the command is described in
[ingest.md](ingest.md#consent-register-and-writers-requests). Every action
is a dry run unless `--confirm` is given.

**When.** A writer withdraws (`--reason withdrawal`); a contribution
reaches the end of its retention, 3 years after the writer's last
contribution or earlier at the yearly review (`--reason expiry`); a
capture is rejected, or a quarantined personal export is not kept
(`--reason rejected`).

**Training only.** `inkinbox request ADDRESS restrict --confirm` marks the
writer's register entries `restricted`: no capture of theirs goes to
training any more. Nothing is erased and evaluation continues.

**Everything.** `inkinbox request ADDRESS erase --confirm --reason …`:

1. marks the entries `restricted` first, so training stops even if a later
   step fails;
2. removes the capture and quarantine folders, each run of a session
   included;
3. removes the copies fed to corpora in the recognition checkout
   (`data/raw/`) and rebuilds the corpora (`data/generated/`) without them;
4. rewrites the intake log and the words index without these ZIPs, and
   removes their routing decisions and any interrupted upload;
5. verifies by searching the private root and the two capture corpora for
   the hashes, folder names, session ids and copies of the files; any
   leftover stops the command (status 3) until it is erased by hand and the
   command run again;
6. appends a proof to `consent/erasures.jsonl`, without content: time,
   author, reason, scope, keyed hashes of the folder names and SHA-256
   values, steps done and the verification result;
7. once verified, reduces each register entry to the proof of consent and
   withdrawal (received date, notice version if it was recorded with
   `--notice`, choices without the name, history, the erasure and a keyed
   hash of the sender address), as in
   [storage, expiry and publication](#storage-expiry-and-publication).

**By hand**, from the checklist the command prints: the mailbox (inbox,
archive, trash), kit work directories and frozen manifests (replaced by a
revised version), temporary copies on the compute machine, the credits file when the credit
was named, then the reply to the writer. The private root has no backup, so
an erasure leaves nothing to purge later. Models already trained and
published anonymous statistics stay, as the notice says.

**Access and portability.** `inkinbox request ADDRESS export OUT` writes,
for each stored ZIP, the ZIP as received (one per run of a session),
`access.json` and `samples.tsv`. Send the folder to the requesting address
only, then delete it.

## Data protection impact assessment (DPIA) screening

Complete before collection and revisit on changes in scale, purpose,
technology, recipients or risk. Record evidence, date, reviewer and reasons
for each answer. This checklist is not a completed DPIA.

- [ ] Map purposes, flows, population, volume, duration and jurisdictions.
      Check Art. 35(3) and the competent authority's mandatory and exemption
      lists. Consult the DPO if designated.
- [ ] Assess each [CNIL criterion][dpia] separately. Check scoring of people,
      significant automated decisions, systematic monitoring, sensitive or
      highly personal data, large scale, dataset matching, vulnerable people,
      innovative technology and exclusion from rights or contracts.
- [ ] In particular assess distinctive pen dynamics, cross-corpus linkage,
      imitation, leaks, rare groups and ability to withdraw. Scoring a
      recogniser differs from scoring a person. Adults can still be vulnerable.
- [ ] Conduct a DPIA before processing if required by a list or likely high
      risk, even with one criterion. Follow the CNIL two-criterion trigger
      where applicable. Document any decision to proceed without a DPIA.
- [ ] For a DPIA describe processing, purposes, necessity, proportionality,
      risks to people, mitigations and residual risk. Seek participants' views where
      appropriate. If high risk persists, consult the competent supervisory
      authority before processing (Arts. 35–36). Keep collection paused
      until the controller resolves outstanding risks and records its decision.

## Primary sources

All sources accessed **2026-12-17**, except the EDPB opinion, accessed
**2026-12-19**.

- [EUR-Lex, Regulation (EU) 2016/679][gdpr], particularly recital 26,
  Arts. 4–7, 9, 11–13, 15–22, 25–28, 30, 32–37, 44–49, 77 and 79.
- [EDPB Opinion 28/2024 on certain data protection aspects related to the
  processing of personal data in the context of AI models][edpb], §§ 29–58.
- CNIL guidance on [consent][consent], [information and transparency][notice],
  [anonymisation][anon], [impact assessments and screening lists][dpia]
  and [complaints](https://www.cnil.fr/fr/plaintes).
- [Creative Commons Attribution 4.0 International, legal code][by], §§2–4 and 6.

[gdpr]: https://eur-lex.europa.eu/eli/reg/2016/679/oj/eng
[consent]: https://www.cnil.fr/fr/les-bases-legales/consentement
[notice]: https://www.cnil.fr/fr/conformite-rgpd-information-des-personnes-et-transparence
[anon]: https://www.cnil.fr/fr/technologies/lanonymisation-de-donnees-personnelles
[dpia]: https://www.cnil.fr/fr/ce-quil-faut-savoir-sur-lanalyse-dimpact-relative-la-protection-des-donnees-aipd
[by]: https://creativecommons.org/licenses/by/4.0/legalcode.en
[edpb]: https://www.edpb.europa.eu/our-work-tools/our-documents/opinion-board-art-64/opinion-282024-certain-data-protection-aspects_en
