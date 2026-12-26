# Routing registry (`registry.toml`)

The maintainer routes filed captures from the private page of
[`inkinbox`](ingest.md#captures-analysis-and-routing): a sample goes to a
private evaluation set, to the pool of the next training run, or is
excluded. The decisions are kept in one private file,
`$INKCOMMONS_PRIVATE/registry.toml` (mode 600). It never goes into a
repository, to the Hugging Face Hub or to any other service. Training and
evaluation kits read it on the maintainer's machine.

"Train" means *marked for the next training run*. Nothing is trained on the
machine that runs `inkinbox`; a run happens elsewhere, later, after the
maintainer's go, and copies only what its own kit allows.

## Format

TOML, version 1. The file is append-only: every decision is a new
`[[decision]]` table, oldest first, so the file is also the history.

```toml
# Routing registry of inkinbox. Private: never in a repository or on the Hub.
version = 1

[[decision]]
at = "2026-12-19T14:02:11Z"        # UTC
by = "maintainer"                  # proxy user, "token", or "<login> (cli)"
capture = "2026-12-19-words-symbols"   # capture id, see below
zip_sha256 = "…64 hex digits…"     # the bytes the decision applies to
kind = "words"                     # words, math, multiline or line
route = "eval"                     # eval, train, exclude or clear
split = "eval-private"             # eval only: eval-private, test or dev
samples = ["word-0001", "word-0002"]
note = "first symbols run"         # optional, one line, at most 200 characters
```

- **Capture id.** The folder under `captures/`, followed by `~<key>` when
  the folder holds several captures: the stem of a ZIP, or `extracted` for
  capture files extracted in the folder itself. No path is ever stored.
- **`zip_sha256`.** SHA-256 of the capture ZIP; for extracted files, of the
  name, length and bytes of each capture file in name order (lengths as
  little-endian `u64`). A decision applies only to those bytes: a changed
  capture has no route.
- **Current route of a sample.** The last decision that names it, for the
  same capture id and `zip_sha256`. `clear` removes the route. A whole
  capture decision lists every sample explicitly.
- **One route per sample.** A sample is either in an evaluation split, in
  the training pool or excluded, never two of them, so evaluation samples
  never leak into training.

## Rules enforced by the page

The page and the server check every decision against the capture:

| Route | Allowed when |
| --- | --- |
| `eval` | the contributor ticked *evaluation* (`contributor.uses.evaluation`); the split is given explicitly |
| `train` | the contributor ticked *training*; not for volunteer words captures (dataset register, below); not for maths captures on a test or dev prompt list, nor for multi-line or held-out line captures, nor for samples whose text is that of a held-out test or dev prompt; not for samples currently in the `test` or `dev` split (clear them first) |
| `exclude`, `clear` | always |

- **Splits.** `eval-private` is the everyday private evaluation set. `test`
  and `dev` are the reserved splits. **A test split is read once only**,
  for a final report: the page shows a warning and the server refuses
  `test` without the explicit confirmation. Analysing a capture that holds
  test samples asks for the same confirmation.
- **Maths prompt lists are splits.** A maths capture on list `math-v1` or
  `math-v3` is test data and one on `math-v2` dev data; on `math-v4`, `math-v5` and `math-v6` each sample goes to the split of its prompt, dev or test (see
  [math-capture.md](math-capture.md)): its only evaluation split is `test`
  or `dev` respectively, and it is never marked for training. A capture of
  the Evaluate page's list `math-eval-v1` (intake split `eval-extra`,
  prompts disjoint from test and dev) is not reserved: its only evaluation
  split is `eval-private`, and it may be marked for training when the
  contributor allowed training (`contributor.uses.training`).
- **Multi-line prompts are splits, per sample.** A multi-line capture
  ([multiline-capture.md](multiline-capture.md)) is evaluation only: never
  marked for training. Each sample goes to the split of its prompt, `dev`
  or `test`; a decision naming samples of both is refused, so a capture
  mixing them is routed in two decisions.
- **Held-out line prompts are splits, per capture.** A held-out line
  capture ([line-heldout-capture.md](line-heldout-capture.md)) is
  evaluation only: never marked for training. Every sample of a capture is
  on a prompt of the capture's split, so its only evaluation split is `dev`
  or `test`.
- **Held-out texts are sealed in every capture.** A sample whose prompt or
  text equals (up to spaces) the text of a test or dev prompt of a maths
  list, the held-out line list or the multi-line list is never marked for
  training, whatever the kind of capture (custom words list, Evaluate
  session, path step) and whatever the contributor ticked. It may go to
  evaluation. The refusal names the sample and the prompt.
  `registry list --route train` also leaves such samples out, and says
  how many, if an older or hand-edited decision names them.
  The same list keeps these texts out of synthetic training pools
  ([line-heldout-capture.md](line-heldout-capture.md#held-out-texts-in-training-pools)).
- **Volunteer words never train.** A words capture not listed in
  `own_captures` belongs to `inkcommons-volunteer-words-v1`, whose entry in
  `data/datasets.toml` prohibits training (maintainer decision, 2026-12-24:
  commercial processing of this collection's personal data is prohibited,
  and InkCommons models must allow commercial use). Routing it to `train` is
  refused whatever the contributor ticked, and `registry list --route train`
  leaves out, and counts, older train routes of such captures. Evaluation
  stays allowed. The check reads the register compiled into `inkinbox`
  (`manifest::training_refusal`, [data policy](../data-policy.md)).
- **The maintainer's own ink.** Captures listed in `own_captures` in the
  configuration ([ingest.md](ingest.md#configuration)) count as allowing
  evaluation and training, privately. They are never published.
  Only they may join a training pool among words captures: list the
  maintainer's captures there before routing them to `train`.

## Recording from the command line

Decisions are recorded from the page, or with the same rules from the
command line, which writes `by` as `<login> (cli)` (or `--by NAME`):

```sh
inkinbox registry route ID --route train --note "why"                 # every sample of the capture
inkinbox registry route ID --route eval --split eval-private --samples formula-0001,formula-0002
inkinbox registry route ID --route eval --split test --confirm-test   # test is read once only
inkinbox registry route ID --route clear --samples word-0003
```

The command checks the contributor's uses, the reserved splits and the
other rules above, prints the decision as one JSON line (capture, route,
split, sample count, time, author) and exits with an error without writing
anything when a rule refuses it. Never edit `registry.toml` by hand.

## Reading it

```sh
inkinbox registry list                  # one JSON line per routed sample
inkinbox registry list --route train    # the next training pool
inkinbox registry list --route eval     # every private evaluation sample, with its split
```

Each line has `capture`, `zip_sha256`, `sample`, `route`, `split`, `at` and
`by`. A kit resolves the capture id to its folder under
`$INKCOMMONS_PRIVATE/captures/`, checks `zip_sha256`, and reads the sample
`<sample>.inkml` from the ZIP. From Rust, `inkcommons_inbox::registry::load`
and `effective` give the same view.

**Withdrawn training.** `registry list` leaves out the `train` routes of
every capture whose writer withdrew training or asked for erasure
(restricted in the consent register, [requests.md](requests.md)); other
routes stay. `inkinbox registry route --route train` and the page refuse
such a capture. `inkinbox consent restricted` prints the restricted
captures (`place`, `capture`, `zip_sha256`, no personal data), and a kit
that builds a training manifest checks against it and stops when it cannot
run it, as `scripts/m210/writer.sh` does. From Rust,
`registry::effective_for_training` gives the filtered view and fails when
the consent register cannot be read.

## Corrections

A writer may declare a capture detail after the upload, for example the
input method. The received ZIP is never changed; the correction goes to
`registry.toml` as a `[[correction]]` table:

```sh
inkinbox registry correct ID --input pen-tablet --note "declared by the writer by e-mail on 2026-12-20"
```

| Key | Content |
| --- | --- |
| `at`, `by` | UTC time and author |
| `capture`, `zip_sha256` | the capture id and the SHA-256 of its ZIP |
| `field` | `input` |
| `value`, `original` | the corrected value and the one recorded in the manifest |
| `note` | one line, required |

The last correction of a field wins. The capture page, the captures list,
the words index and the access export show the corrected value next to
the recorded one, and a line is added to the capture's `CONSENT.md`.
Readers of decisions only (`m8_11d_exclude.jl`) ignore these tables.
