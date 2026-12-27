# Intake of capture ZIPs (`inkinbox`)

Contributions arrive as ZIPs exported from the capture, evaluation, maths
and multi-line pages ([collection by e-mail](contribution-protocol.md#collection-by-e-mail)).
`inkinbox` lets the maintainer file them without an assistant: a command
line tool, `inkinbox ingest`, and the same checks behind a small private
upload page, `inkinbox serve`. The page also lists the filed captures, shows
their ink, runs the current models on them locally and routes samples to a
private evaluation set or the next training pool
([below](#captures-analysis-and-routing)). Both live in
[`crates/inbox`](../../crates/inbox).

Everything stays on the maintainer's machine. The service has no HTTP client,
makes no outbound connection and sends no telemetry. It writes only under the
private root and, for maths and multi-line captures, under the ignored `data/raw/` and
`data/generated/` of a configured recognition checkout. Only the separate
command `inkinbox models fetch` downloads, and only the pinned model files
of the analysis, never anything private.

## How it works

For each ZIP:

1. **Read it safely.** The reader accepts only the store-only ZIP dialect of
   the pages (ADR 0019). It never inflates, decrypts or follows anything.
   It refuses absolute paths, `..`, backslashes and drive letters; any name
   other than `manifest.json`, `refs.tsv`, `word-NNNN.inkml` and
   `formula-NNNN.inkml`; compressed, encrypted, ZIP64 or multi-part
   archives; entries whose local header differs from the central directory;
   gaps, overlaps or trailing data; and CRC mismatches. Size limits: 64 MiB
   per ZIP (`max_upload_mib`), 4 MiB per file and 5002 files. A zip bomb
   fails on the first of these, before anything is written.
2. **Check it.** The manifest is parsed with serde and the InkML with the
   repository's parser (`inkcommons-inkml`). Nothing is executed.
   - **Words** (capture and evaluate pages, `collection.mjs`): manifest v1 or
     v2, list `fr`, `en` or `custom` and its language, device, units,
     `contributor` (credit, name form, uses, training only with evaluation),
     `licence` and a `publishable` flag recomputed from it, `input` method,
     samples against `refs.tsv` and the `corrected` flags, each InkML's truth,
     source and language annotations and stroke count, each sample's
     `pressure` against its ink (without lift points, or with them as written
     before that rule) and `guides`, the `draw` (pool name, version, SHA-256,
     category, seed, unique prompt ids) and each sample's drawn prompt
     (`promptId`, `category` and `outputType`, all or none, in the draw, never
     repeated, the reading's type), each `reading` (text, model, decoding
     settings) and `adaptedReading` (same model and reading type, one adapter
     hash, split `train` or `heldout`), and the `run` summary (count equal to
     the samples, exact ≤ count, valid time, `categories` matching the
     samples), and each sample's optional page language `lang` (`fr` or
     `en`; the text keeps either decimal separator), and the optional
     `writer` profile ([writer-profile.md](writer-profile.md): closed
     lists, every member optional; every capture kind and sessions accept
     it). The rules are those of
     `readCaptureZip` in `collection.mjs`;
     `crates/inbox/tests/data/site/` holds ZIPs written by it
     (`node crates/wasm/js/site-capture-zips.mjs`), and the check script
     verifies they are current.
   - **Maths** ([math-capture.md](math-capture.md)): manifest v1, prompt list
     name, version and SHA-256 against this repository's list (`math-v1` and
     `math-v3` go to the test split, `math-v2` to the dev split, `math-v4` to `math-v7` samples to the split of their prompt, and the
     Evaluate page's `math-eval-v1` to `eval-extra`, never test or dev), the
     licence, uses and input method, each formula's canonical LaTeX against the list
     (the prompt form or its French decimal-comma form, as the optional `lang`
     requires; an optional boolean `model_shown`), `refs.tsv`, the
     InkML annotations of every confirmed formula, and each optional
     `pressure` (against the ink of confirmed formulas), `guides` and
     `reading` (the Evaluate page's maths reading: token errors, token error
     rate and exact recomputed from the LaTeX tokens, model, decoding with
     `latexPrior`). CONSENT.md then counts the readings and exact ones.
   - **Multi-line** ([multiline-capture.md](multiline-capture.md)): manifest
     v1, kind `multiline`, prompt list name, version and SHA-256 against
     `data/prompts/multiline-v1.toml`, the licence, uses and input method,
     each sample's `text` against its prompt's truth, `lines` against the
     prompt's line count (null for a free prompt), `lang` against the session
     language and the prompt's, `refs.tsv` (escaped), the InkML annotations
     of every confirmed sample, and each optional `pressure`, `guides`,
     `strokeLines` (every stroke in exactly one truth line), `startedAt` and
     `endedAt` (with the InkML start timestamp) and `reading`
     (its CER with breaks recomputed from its `text`). Each sample takes the
     split of its prompt: `test` for a test prompt, `valid` (registry `dev`)
     for a dev prompt. The capture's split is `test` when any sample is on a
     test prompt.
   - **Held-out line** ([line-heldout-capture.md](line-heldout-capture.md)):
     manifest v1, kind `line`, prompt list name, version and SHA-256 against
     `data/prompts/line-heldout-v1.toml`, the session `split` (every sample's
     prompt has it), the licence, uses and input method, each sample's
     `text`, `category` and `outputType` against its prompt, `lang`,
     `refs.tsv`, the InkML annotations of every confirmed sample, and each
     optional `pressure`, `guides`, `startedAt` and `endedAt`. The capture's
     split is `valid` (registry `dev`) or `test`. No corpus is fed: these
     captures stay private.
   - **Duplicates:** the SHA-256 of the ZIP is compared with every
     `SHA256SUMS` under `captures/` and the quarantine, and with the log.
3. **Classify it.**

   | Status | When | What happens |
   | --- | --- | --- |
   | accepted | valid, at least one use ticked and CC BY 4.0 accepted (so `publishable` is true; training requires evaluation) | filed under `captures/`, corpora fed |
   | quarantined | valid, but no use ticked (personal export, including every v1 word ZIP), or uses ticked without the licence | kept under `ingest/quarantine/` with a `NOTE.md`; not ingested, the maintainer decides |
   | rejected | invalid, unsafe or duplicate | not stored; the reasons are reported and logged |

4. **File it.** An accepted ZIP is copied, unchanged and never over an
   existing file, to a new folder
   `$INKCOMMONS_PRIVATE/captures/<date>-<kind>-<set>[-n]/` (mode 700, files
   600): `<date>` is the UTC date, `<kind>` `words`, `math`, `multiline` or `line`, `<set>` the
   evaluate run's set (`words`, `numbers`), else the word list (`fr`, `en`,
   `custom`), `v1`/`v2` for maths, `v1` for multi-line captures, or `heldout-v1` for held-out line captures; `-2`, `-3`… if the folder exists. Next
   to it: `SHA256SUMS` and a generated `CONSENT.md` with the writer's credit
   as in the manifest (a named credit stays in this private note only), the
   licence, the uses, the input method and the page's guess, the run summary
   if present, the pressure range while writing (lift points with pressure 0
   left out), the date, who uploaded it, and the line
   *Publication (repository or Hugging Face Hub) needs a separate explicit
   go from the maintainer.*
5. **Feed the corpora.**
   - **Maths:** the steps of `scripts/add-math-capture.sh` in the configured
     `recognition_checkout`: check with Git that `data/raw/` and
     `data/generated/` are ignored, copy the ZIP as
     `data/raw/inkcommons-volunteer-math/<sha256[..16]>.zip` unless the same
     bytes are there, then (with `rebuild_math`, the default) rebuild
     `data/generated/inkcommons-volunteer-math` with
     `inkcorpus convert --format math-capture`. Without a checkout this step
     is skipped and reported.
   - **Multi-line:** the same steps into
     `data/raw/inkcommons-volunteer-multiline/` and
     `data/generated/inkcommons-volunteer-multiline`, with
     `inkcorpus convert --format multiline-capture` (also under
     `rebuild_math`). The report key is `multiline_corpus`. The rebuild fails,
     and says so, until the maintainer approves that register entry; the raw
     copy is kept.
   - **Words:** `ingest/words-index.jsonl` is rebuilt from every accepted
     words ZIP in the log, one row per sample: language, list, set, uses,
     input method, prompt, reference text, stroke count and the reading's
     errors and CER. It also copies the sample's page language, `lang`
     (`fr`, `en`, or null when the ZIP has none); the text keeps the decimal
     separator it was written with. Later evaluations read it; it is never in
     Git.
6. **Report.** One JSON object per ZIP, also appended to `ingest/log.jsonl`:
   `status`, `reasons`, `kind`, `list`, `set`, `split`, `samples`,
   `confirmed`, `uses`, `licence`, `publishable`, `credit` (`anonymous` or
   `named`, never the name), `input`, `guessed`, `run` (`count`, `exact`,
   `cer`), `pressure` (`min`, `max`), `pen_as_mouse_strokes`, `destination`,
   `corpus`, `uploaded_by`, `sha256` and `at`. `pen_as_mouse_strokes`
   counts the strokes the browser reported as `mouse` whose ink has a pen's
   pressure: a value other than 0 and 0.5, the only values a mouse reports
   (Pointer Events). Some pen tablet drivers send mouse events with the pen's
   pressure. The manifest's `pointerTypes` and `input` are filed as uploaded.
7. **Session ZIPs** (`"kind": "session"`, docs/data/session-capture.md,
   ADR 0038).
   - Every run is first checked as the single-run capture it stands for:
     the session's shared keys are added to its manifest. One invalid run
     rejects the whole session, and nothing is filed.
   - Each run is then handled as that single-run ZIP, with its own rules:
     accepted or quarantined, maths test lists read once, multi-line
     evaluation only, corpus feed.
   - Each run goes to its own folder, named `session-<id>-run-NN.zip`, with
     `SESSION.json`. That file holds the session id, the run, its place
     and the run count, the samples the writer removed from it, and the
     uploaded ZIP's name and SHA-256. CONSENT.md (or NOTE.md) says the same
     in a line.
   - The log gets one report per run (with `session`: `id`, `run`, `index`,
     `runs`), then a session report. That report has status `session`, the
     `runs` with their status and destination, and `removed` (`runs`,
     `samples`). It is not counted as a capture.
   - Uploading the same session ZIP again is refused as a duplicate. The
     capture page shows the session and the run's place in its metadata.

```text
$INKCOMMONS_PRIVATE/
  captures/<date>-<kind>-<set>[-n]/   ZIP, SHA256SUMS, CONSENT.md
  ingest/log.jsonl                    every report, oldest first
  ingest/words-index.jsonl            accepted word samples
  ingest/quarantine/<date>-<kind>-<sha16>/   ZIP, SHA256SUMS, NOTE.md
  ingest/tmp/                         uploads until checked, then deleted
  consent/register.json               consent register: sender, date, subject, choices (mode 600)
  consent/erasures.jsonl              one proof per erasure, keyed hashes only
```

## Consent register and writers' requests

The intake log records who uploaded a ZIP (the maintainer), not who sent
it. So that a person can still be linked to their captures once the e-mail
is deleted, the maintainer records the sender in a private
**consent register**, `$INKCOMMONS_PRIVATE/consent/register.json` (folder
mode 700, file mode 600):

- **Page.** Drop or choose ZIPs from one sender. Review the pending list,
  enter the optional sender address, date received and subject, then send.
  The page uses the same details for every listed ZIP and clears the fields
  for the next batch. Cancel to discard the selection before upload.
  The page sends details to `api/consent` in a JSON body with each filed ZIP's
  SHA-256. The reply contains only the entry ID. Check both the upload and
  the sender confirmation before deleting the e-mail.
- **Missing address.** Follow the link in the upload result or open an
  accepted ZIP in *Captures*. Choose *Add sender address*, check the address
  and select *Save address*. For a session, one address covers every filed
  run of the original ZIP. The page shows only whether an address is on file.
  It cannot overwrite one. It preserves any existing date, subject and notice
  and leaves unknown details unset. Raw InkML, unverified ZIPs, ambiguous
  records and restricted or pending erasure entries have no such action.
- **Command line:** `inkinbox ingest --from ADDRESS --received YYYY-MM-DD
  --subject TEXT [--notice V] ZIP...`. A ZIP filed without them gets them
  later with `inkinbox consent add SHA256 --from …` (the SHA-256 of the
  uploaded ZIP, as in its report and `CONSENT.md`).

The address must be a plain ASCII `local@domain.tld` and is stored
lowercase; the date is a calendar date; the subject is one line of at most
300 characters. One entry per uploaded ZIP holds the sender details, the
optional notice version, the ZIP's name and SHA-256, every capture filed
from it (each run of a session, accepted or quarantined, with its folder
and SHA-256, and its writer profile when the manifest has one), the
writer's choices (credit and credit name, uses, licence),
a `restricted` flag and a dated history. A rejected ZIP gets no entry. The
register is never copied to the intake log, the words index, the routing
registry, `CONSENT.md` or a report.

Requests are handled with `inkinbox request`, by sender address or, when
the address is unknown, by `--date` and `--subject` (`--entry ID` narrows
to one entry):

| Command | What it does |
| --- | --- |
| `inkinbox request ADDRESS list` | entries, captures, dates, uses, restriction and history, to the terminal only |
| `inkinbox request ADDRESS export OUT` | a new folder `OUT` (mode 700, files 600): each stored ZIP unchanged, `access.json` (sender details, choices, history, per capture where it is stored, per sample the prompt, reference, times, the page's reading, routes and model readings) and `samples.tsv` |
| `inkinbox request ADDRESS restrict [--confirm]` | mark the entries `restricted`: no capture of theirs goes to training any more |
| `inkinbox request ADDRESS erase [--confirm] [--reason withdrawal\|expiry\|rejected]` | erase, verify, record, reduce the entry |

`restrict` and `erase` only print what they would do unless `--confirm`
is given. Both are idempotent: an entry already restricted or erased is
reported and left alone.

**Erase** runs these steps, in order:

1. marks the entries `restricted`, so training manifests stop selecting
   the captures even if a later step fails;
2. removes each capture or quarantine folder (ZIP, `SHA256SUMS`,
   `CONSENT.md` or `NOTE.md`, `SESSION.json`, `analysis/`). It refuses a
   folder that is a symbolic link or also lists other files in
   `SHA256SUMS`;
3. with `recognition_checkout`, removes the ZIPs with these SHA-256 from
   `data/raw/inkcommons-volunteer-{math,multiline}/`, removes the corpus
   in `data/generated/` built with them and rebuilds it from the remaining
   ZIPs (with `rebuild_math`);
4. rewrites `ingest/log.jsonl` without the rows of these ZIPs (including
   the session row and rejected duplicates), then `ingest/words-index.jsonl`
   without their rows, rebuilt from the log;
5. removes the decisions of these captures from `registry.toml`, and any
   interrupted upload of them left in `ingest/tmp/`;
6. **verifies**: searches every file under the private root (but the
   register) and the checkout's two capture corpora for the SHA-256 values
   and their 16-digit prefixes, the folder names as whole names, the
   session ids, and any file whose SHA-256 is that of a ZIP or of one of
   its InkML files (a copy made by a kit). Every hit is printed;
7. appends one line to `consent/erasures.jsonl` (mode 600): time, author,
   reason, scope `all`, the number of entries, HMAC-SHA-256 of each folder
   name and SHA-256 (keyed with `register_key` from the configuration,
   created on the first erasure), the steps done, `verified` and the
   number of leftovers. No ink, text, name, address or plain id;
8. when verified, reduces each entry to the proof of consent and
   withdrawal: received date, notice version, choices without the name,
   history, the erasure (time, reason, scope, capture count) and the keyed
   hash of the sender address, so a later request from the same address
   still finds it. The address, subject, ZIP and capture list go.

When something is found or a step fails, the command exits with status 3
and the entry keeps its details: erase the leftovers by hand and run it
again. It then prints a checklist of what it cannot reach: the mailbox,
trained models (kept, not recalled), published data, copies
outside the private root (kit work directories, frozen manifests,
compute machine), the credits file when the credit was named, and the
reply to the writer. The operator steps are in [requests.md](requests.md).

**Later changes to an entry or a capture.**

- **Notice version.** `notice` in the configuration provides the upload default.
  The page prefills *notice version*. Adding just the address on a capture
  page later does not assume the current version applied at intake. `--notice V` overrides it on the command line.
  `inkinbox consent notice ENTRY|SHA256 VERSION` sets or corrects it on an
  existing entry and adds a dated `notice` event (`old -> new`) to its
  history.
- **Credit.** `inkinbox request ADDRESS rename NAME` or `rename
  --anonymous` changes the credit in the register and the credit line of
  the `CONSENT.md` (or `NOTE.md`) next to each capture, with the date. The
  received ZIP is never changed, so its `manifest.json` keeps the original
  credit; the command says so. The history gets a `credit` event without
  the name. Dry run without `--confirm`.
- **Terms.** `inkinbox consent terms [--today YYYY-MM-DD]` lists the
  entries whose contribution is more than 3 years after the writer's last
  contribution (same sender address; an entry without an address counts
  alone; the date received, else the day recorded), to erase with
  `inkinbox request --entry ID erase --reason expiry`, and the reduced
  proofs more than 5 years after their erasure. With `--confirm` it purges
  those proofs and the erasure records older than 5 years, and appends a
  line without content (`purge`: counts) to `consent/erasures.jsonl`. It
  never erases a contribution itself.
- **Capture metadata.** `inkinbox registry correct ID --input METHOD
  --note TEXT` records an input method the writer declared after the
  upload, as a dated `[[correction]]` in `registry.toml`
  ([registry.md](registry.md#corrections)), and adds a line to the
  capture's `CONSENT.md`. The ZIP and its manifest stay byte-identical. The
  captures list, the capture page, the words index (`input`,
  `input_recorded`) and the access export show the corrected value with
  the recorded one. An erasure removes the corrections with the decisions.

## Configuration

`inkinbox` reads `$INKCOMMONS_INGEST_CONFIG`, else
`~/.config/inkcommons/ingest.toml`. The private root comes from
`$INKCOMMONS_PRIVATE` or `private_root`; it must be absolute and outside any
Git working tree. Unknown keys are errors. The repository holds no private
path or hostname: they go in this file only.

```toml
# token = "…"   written here by `inkinbox token` or the first `serve`
# register_key = "…"   written here by the first `inkinbox request … erase --confirm`; never change it

private_root = "/path/to/private"                # or $INKCOMMONS_PRIVATE
recognition_checkout = "/path/to/inkcommons-recognition"   # optional, maths and multi-line
rebuild_math = true                              # default; maths and multi-line corpora
notice = "1.3"                                   # optional; notice version recorded in new consent register entries
# Capture ids or folders under captures/ holding the maintainer's own ink:
# evaluation and training allowed privately, never published. Top-level key,
# so before the first [table].
own_captures = []
# No longer used: previews of the maintainer's own ink have no text restriction.
own_names = []

[serve]
bind = "127.0.0.1"           # default; one LAN or gateway address is possible
port = 8737                  # default
auth = "proxy"               # default; "token" for direct use without a proxy
require_token = true         # default: in proxy mode, the token as well as the proxy's headers
trusted_proxies = ["127.0.0.1/32", "::1/128"]   # default
allowed_users = []           # optional allow lists; empty means any authenticated user
allowed_groups = []          # for example ["admin"], read from Remote-Groups
base_path = ""               # "/ingest" if the proxy forwards the prefix unchanged
public_origin = ""           # for example "https://inkcommons.intra.example.org"
max_upload_mib = 64
recent = 20
logout_url = ""              # optional sign-out link of the proxy, see below

[analysis]
model_cache = "/path/to/model-cache"   # pinned model bundles; unset: no analysis
threads = 2                  # default; 1 or 2, more is refused
line_models = ["m2.9-preview", "m2.10-preview"]   # default, words captures
math_model = "m8.17b-math-preview"               # default, maths captures
math_prior = "m8.11c-math-prior"                 # default; "" for none
math_prior_weight = 0.25                         # default, the M8.11c choice
```

**Token.** `inkinbox token` (or the first `inkinbox serve`) writes 32 random
bytes from `/dev/urandom`, in hex, as `token` at the top of the
configuration file and sets the file to mode 600. `inkinbox token --rotate`
replaces it; `inkinbox show-token` prints it. `inkinbox` refuses to start if
the file holding the token is readable by group or others.

## Authentication

- **Proxy mode** (default). The service trusts the identity headers that
  Authelia's forward-auth sets, `Remote-User`, `Remote-Groups`,
  `Remote-Email` (and `Remote-Name`), only when the TCP peer is in
  `trusted_proxies`. A request carrying any of these headers from another
  address is refused with 403. Without a valid `Remote-User` from a trusted
  peer the API answers 401 or 403. If `allowed_users` or `allowed_groups` is
  set, the user must be listed or be in a listed group.
- **Token as a second factor** (`require_token = true`, default). Every API
  request must also carry the token in the `X-Ingest-Token` header; the
  page's login field keeps it in the tab's `sessionStorage`.
  **Trade-off:** behind a Docker reverse proxy the trusted range is usually
  the Docker network, so *any container on that network* can reach the
  service directly, without Authelia, and set `Remote-User` itself. The token
  closes that gap at the cost of typing it once per browser tab. Turn it off
  only if the trusted range holds nothing but the proxy, for example the
  proxy container's fixed address as a `/32`.
- **Token mode** (`auth = "token"`), for direct use without a proxy: the
  token alone. Identity headers from a trusted proxy, if any, only name the
  uploader.
- **Uploaded by.** The authenticated user (`Remote-User`, or `token`, or
  `<login> (cli)` for the command line) is written to the log and to
  `CONSENT.md`.
- **CSRF.** The upload POST needs the per-process CSRF token returned by
  `api/session` in `X-CSRF-Token`, an `Origin` equal to this site (from the
  trusted forwarded headers, `public_origin`, or the `Host`), and, if sent,
  `Sec-Fetch-Site: same-origin`. The body must be `application/zip`, so a
  cross-site form cannot send it without a CORS preflight, which the service
  never answers positively.
- **Cookies.** The service sets none. The proxy's own session cookie is not
  read.
- **Signing out.** If `logout_url` is set, the page header shows a
  "Sign out" link to it, which also forgets the token kept in the tab. It
  must be an absolute `https` URL, or `http` on `localhost`, `127.0.0.1` or
  `[::1]`; anything else stops the service at start. `api/session` returns it
  as `logout_url`. "Forget token" clears the token from the tab without
  leaving the proxy session, to enter another one.

## Base path and proxy headers

The service works at the root of its own hostname or under a sub-path. Page
URLs are relative to a `<base href>` that the service writes:

- from a trusted proxy, `X-Forwarded-Proto`, `X-Forwarded-Host` and
  `X-Forwarded-Prefix` give an absolute base, such as
  `https://inkcommons.intra.example.org/ingest/`; values that are not a plain
  scheme, host or path prefix are ignored;
- from any other peer these headers are ignored and the base is
  `base_path`, `/` by default.

If the proxy strips the prefix, it must send `X-Forwarded-Prefix`; if it
keeps it, set `base_path` to the same prefix.

## Starting it

The maintainer starts the service; nothing installs or starts it
automatically. Default address: `http://127.0.0.1:8737/`, behind the
reverse proxy.

```sh
cargo run --locked --release -p inkcommons-inbox -- token        # once: create the token
cargo run --locked --release -p inkcommons-inbox -- show-token   # to paste in the page
scripts/serve-ingest.sh                                          # serve in the foreground
scripts/serve-ingest.sh --bind 172.20.0.1 --port 8737            # listen on one other address
```

`0.0.0.0` and `::` are refused unless `--allow-any-address` is given.

Command line, without the page:

```sh
cargo run --locked --release -p inkcommons-inbox -- ingest ~/Downloads/inkcommons-*.zip
```

It prints one JSON report per ZIP and exits with status 2 if any ZIP was
rejected.

**systemd user unit.** A template is in
[`crates/inbox/inkinbox.service`](../../crates/inbox/inkinbox.service):

```sh
cargo install --locked --path crates/inbox --root ~/.local
cp crates/inbox/inkinbox.service ~/.config/systemd/user/
systemctl --user daemon-reload
systemctl --user enable --now inkinbox.service
journalctl --user -u inkinbox.service
```

## Captures, analysis and routing

After sign-in the page has two views: **Intake** (upload and recent
ingests) and **Captures**. A folder in the recent list links to its
capture.

### Captures list and capture page

**Captures** lists everything under `captures/`, 20 per page, newest
received first (see [Dates](#dates); any date column sorts, either way).
A capture is named by an id, never by a path: the folder name, followed by `~<key>` when the folder holds several captures (the stem
of each ZIP, or `extracted` for capture files extracted in the folder by
hand before `inkinbox`). A raw InkML folder (see below) is one capture of
one sample. Other folders with only loose InkML are listed as not
readable. The server never opens a name taken from a request: it lists the
folder and picks the matching source. Symbolic links are not followed, a
ZIP listed in `SHA256SUMS` must still match it, and every capture is
checked again with the intake rules before anything in it is shown.

The capture page shows:

- **metadata**: type, list and set (or prompt list and split), licence,
  uses (and whether it is the maintainer's own ink), input method and the
  page's guess, device, language, guides (samples with guides, x-height
  range), pressure range, pointer types (strokes per type as the browser
  reported them, and how many `mouse` strokes had a pen's pressure; the API
  also gives `pointer_strokes_pen_aware`, where those count as `pen`),
  counts (samples, confirmed, strokes), reading
  types, the Evaluate run, whether the SHA-256 was verified, and the
  writer profile ([writer-profile.md](writer-profile.md): its answers,
  "skipped" or "not asked");
- **samples**, 24 per page: the ink rendered as SVG, the prompt, the
  reference when it differs, when it was written (`started_at` to
  `ended_at` in local time, with the duration; also under the title of the
  enlarged view), the reading type, the reading stored in the manifest
  (`reading`, and `adaptedReading` if present) with its CER, the current
  route and the analysis.

The ink comes from `api/ink`, an authenticated endpoint built from the
parsed ink only (numbers, no text from the file). By default it returns one
SVG per sample drawn in `currentColor`; with `format=json` it returns the
view box, the stroke width, the estimated body x-height (`x_height`) and
each stroke as `[x, y, t, p]` points in pen order, `t` in milliseconds from the first point and `p` the pressure (null
when the trace has no such channel), plus `timed` and `pressure` flags. The
page fetches the JSON with the token and draws the ink as inline SVG, so no
ink is ever reachable without the token.

The stroke width follows the writing, not the page or the zoom: 0.07 of
the body x-height, estimated from the ink as half the typical body stroke
height (the median stroke height weighted by ink length, as in
`segment_lines`), so a word and a full page look alike in a card and in
the enlarged view. The pad guides are not used for this: on ruled paper
their x-height describes the ruling, often several times the writing.

The intake page has a **Writer profile coverage** section
(`api/writers`): for each profile member, the number of known writers
(distinct senders in the consent register), uploads (a session counts
once) and samples per answer, with "not stated" and "not asked" as rows
of their own. Accepted captures only; aggregates only, exact counts for
the maintainer. Reports outside the private store merge groups under 5
writers (ADR 0042).

### Dates

The list and the top of the capture page show four dates. Each one is
shown only when a file records it; otherwise the page shows « — », never a
guess.

| Date | Source |
| --- | --- |
| Captured | When the ink was written: the first `startedAt` to the last `endedAt` of the samples (capture pages since 2026-12-19, basis `samples`), else `run.at` of an Evaluate run (the end of the run), or the export stamp in the name of a raw InkML file from the demo page (`inkcommons-YYYY-MM-DDTHH-MM-SS.inkml`, UTC). Older captures without times show « — ». A range is shown when the first and last times fall on different days. Each sample of `/api/capture` also carries its own `started_at` and `ended_at` (UTC, as written). |
| Received | `at` of the accepted intake log entry with the same SHA-256. Folders filed by hand before `inkinbox` have none. |
| Decision | The latest routing decision in the registry for this capture and these bytes: route, split and time. |
| Analysed | `finished` of the analysis results for these bytes. Final test lists (`math-v1`, `math-v3`) show « reserved for the test » instead, even if results were put there by hand. |

**Storage rule.** Every time `inkinbox` writes (intake log `at`, registry
`at`, analysis `started` and `finished`) is UTC, ISO 8601 with `Z`:
`YYYY-MM-DDTHH:MM:SSZ`. The server sends UTC only; the page shows each
date in the browser's time zone with an absolute date (`19 déc. 2026,
16:42`), in a `<time datetime>` holding the UTC value, which is also the
tooltip. The intake list uses the same rule.

**Legacy values** are read tolerantly and never rewritten: a numeric offset
(`+01:00`) is converted to UTC; a value without any offset is assumed to be
UTC already, since every `inkinbox` writer has always written UTC, and is
flagged `assumed_utc` (the tooltip says so). A value that cannot be read is
left out. No migration is needed, so there is no migration command.

### Maths readings

Maths references are typeset, not shown as tokens. The server writes their
presentation MathML with the same code as the site's prompt pages
(`LabelGraph::mathml` in `crates/math`, used by `inkrec math-prompts`), so
no LaTeX library is added. The page rebuilds that MathML from a short list
of presentation elements, with no attribute, and shows it in STIX Two Math,
which `inkinbox` serves itself (`assets/fonts/`, SIL OFL 1.1, provenance and
SHA-256 in `assets/fonts/README.md` and `SHA256SUMS`; CSP `font-src 'self'`,
no CDN). Under each formula, a closed **LaTeX code** shows the LaTeX as
written in the prompt list (for example `\int_{1}^{e} \frac{1}{t}\,dt = 1`)
and the canonical tokens used for scoring. When the LaTeX does not parse,
the code is shown instead. The same applies to the Evaluate page's stored
maths readings and to model readings from the analysis (their LaTeX is the
compacted tokens). Formulas follow the theme and also appear in the large
view.

### Theme

A selector in the header chooses **Auto**, **Light** or **Dark**. Auto
follows the system's `prefers-color-scheme`, also when it changes while the
page is open. The choice is kept in the browser's `localStorage` and set as
`data-theme` on `<html>`. Every colour of the page is a CSS variable of the
light and the dark theme (`assets/app.css`); the ink takes `--ink` on
`--ink-surface`. `tests/theme.rs` checks WCAG AA contrast (4.5:1 for text
and ink, 3:1 for borders and graphics) for each pair in both themes, and
that no colour is written outside the variables.

### Replay

Each sample has a **Replay** button; a click on the ink, or Enter or Space
on it, does the same. The strokes are drawn again in their real order and
timing from the InkML `T` channel, with the pen tip (filled when down,
hollow during a pen-up, with a dashed line to the next stroke). Options,
kept in `localStorage`:

- speed 0.5×, 1×, 2× or 4×;
- **real time** or **compressed**: compressed shortens pen-up pauses to
  0.25 s;
- **pressure width**: the `F` channel modulates the base width by at most
  ±40 %, over the ink's own pressure range (5th to 95th percentile), so a
  tablet that never passes 0.7 still uses the whole span. Without pressure,
  or with a constant one (mouse), every stroke has the base width.

A trace without a time channel is replayed at a uniform speed along its
path, and labelled so. **Replay all** animates every sample of the page from
t = 0 at once, or **in sequence**. **Enlarge** opens a large view with the
replay, a timeline scrubber, an optional overlay numbering the strokes in
pen order, and a table of strokes (start, duration, point count, pen-up
pause before it; a row moves the scrubber to its start). Space plays or
pauses there and Escape closes it. The animation uses
`requestAnimationFrame`. When the system asks for reduced motion, nothing
plays by itself: the large view opens on the final ink.

| Endpoint | Method | Purpose |
| --- | --- | --- |
| `api/captures?page=N` | GET | the list |
| `api/capture?id=ID&page=N` | GET | metadata, a page of samples, routes, analysis summary |
| `api/ink?id=ID&sample=word-0001[&format=json]` | GET | one sample's ink as `image/svg+xml`, or its points with time and pressure as JSON |
| `api/analysis?id=ID` | GET | analysis progress and aggregates |
| `api/analyse?id=ID[&confirm_test=1]` | POST | start an analysis |
| `api/route` | POST | record a routing decision (JSON body) |
| `api/inkml/check` | POST | check a raw InkML file, `{name, inkml}`; returns counts, the truth suggestion and the default input method (`input`) |
| `api/inkml` | POST | file a raw InkML file, `{name, inkml, form}` |
| `api/consent` | POST | record the sender of an uploaded ZIP in the consent register, `{sha256, from, received, subject, notice}` |
| `api/capture/sender` | POST | fill a missing address for a verified capture, `{id, sha256, from}` |

All of them need the same authentication as the upload; the POSTs also
need the CSRF token and this site's `Origin`. Responses never contain a
filesystem path or a contributor's name.

### Raw InkML uploads

The drop zone also takes loose `.inkml` files, for example a multi-line
text written on the demo. Each file is checked on the server, then the page
shows a form for it:

- **expected text**, several lines allowed. It is prefilled from the file's
  `<annotation type="truth">` if there is one, but the demo writes the
  model's reading there, not the truth: check and correct it;
- **type**: text, numbers or formula (LaTeX);
- **lines**: single or multi-line (a single-line text has no line break);
- **language** (`fr`, `en` or `und`) and **input method**, from the same
  list as the site. InkML has no pointer type, so the default comes from the
  pressure (`input` in the check's reply): a pen tablet without screen when
  most strokes have a pen's pressure (a value other than 0 and 0.5, the only
  values a mouse reports), otherwise a stylus on the screen. Check it;
- **owner**: "it's my ink" is ticked by default. The capture then follows
  the `own_captures` rules (private evaluation and training, never
  published), recorded as `"own": true` in its manifest; `ingest.toml` is
  not changed. Otherwise the uses and the licence are chosen as on the
  site: training needs evaluation, and a file with no use is not filed.

The file must be UTF-8 InkML of at most 4 MiB, 5,000 traces and 300,000
points, with channels X and Y and optionally T and F only. A DTD, an
entity declaration or a processing instruction is refused before parsing
(no external entity can be read), and the parser does not allow DTDs.

**File it** creates `captures/<date>-inkml[-n]/` (mode 700) with the InkML
untouched under its plain name (or `ink.inkml`), a generated `manifest.json`
(`"version": 2`, `"source": "raw-inkml"`, kind, language, input, lines,
`own`, contributor uses, licence, and one sample with the expected text as
`prompt` and the file's SHA-256), `CONSENT.md` (without the expected text)
and `SHA256SUMS`, all mode 600. The intake log records it like a ZIP, and the
same file twice is refused as a duplicate. The folder then has the same
page as the others: viewer, replay, analysis and routing. If the InkML no
longer matches its manifest or `SHA256SUMS`, the capture is refused.

A folder filed by hand with one `.inkml` and a `CONSENT.md` but no manifest
is also read. Its manifest is derived in memory, nothing is written: the
expected text comes from `CONSENT.md`, after a label such as "Vérité
terrain", "Texte attendu" or "Expected text" (on the same line after the
colon, or on the following lines up to a blank line or the next
"Label : value" line); a first line that mentions a formula or LaTeX makes
it a maths capture. Its uses are the `own_captures` rules if the folder is
listed there, none otherwise. Without an expected text the sample is shown
but not analysed.

A multi-line text (`"lines": "multi"`) is segmented into lines at analysis
with the recognition's `segment_lines` (`crates/recognizer/src/lines.rs`,
M5.2b): lines top to bottom, late accents and dots attached to their line.
Each line model reads each line's ink. The results keep the segmentation
(the strokes and box of each line) and, per model, the lines' best readings
joined by spaces scored against the whole expected text (lines joined by
spaces), and each line scored against the expected line of the same rank
when the line counts agree. The page draws the numbered line boxes on the
ink (labels in a left gutter, never over the strokes; where neighbouring
boxes overlap, both stop at the middle of the overlap; neighbours
alternate colour and dash), lists the per-line readings with their errors and CER, and says how
many lines were found and expected. Results made before segmentation are
shown as stale. Maths stay one formula.

The enlarged view adds a table with one row per line: the expected line
and each model's reading of it, with its errors and CER. Without an
expected line (the line counts differ), the reading is shown unscored.
Hovering or focusing a row (Tab) highlights that line: its box is drawn
solid and the strokes of the other lines fade. The line numbers in the
results index the strokes of `api/ink`, so the highlight follows the
segmentation exactly. A **line boxes** box hides or shows the boxes.

Multi-line captures (kind `multiline`) are segmented and read the same way,
with the session language. Their expected lines are the truth's lines; a
free prompt has none (the writer chose the breaks). Each sample row of the
capture page also carries `split` (the prompt's, `valid` or `test`),
`lines` (the count shown, null for a free prompt) and `stroke_lines` (the
writer's `strokeLines`, when present) for the viewer. The capture's
manifest carries no split: it always comes from the prompt list, and the
viewer shows it in each sample's details.

### Analysis

**Final test lists are never analysed from the page.** A maths capture on
a test list (`math-v1`, `math-v3`), a `math-v4` or multi-line capture with any sample
on a test prompt, is read once only, for the final report,
by the training agent on the maintainer's signal. Its page shows the ink,
the replay and the references only: **Analyse** is disabled with that
explanation, `api/analyse` refuses it (403, even with `confirm_test=1`), no
stored or cached reading is sent to the page, and `inkinbox analyse`
refuses it unless given `--read-test-once` for that one reading.

**The M8.18d dev list (`math-v7`) is read once too.** Its captures are dev
data, yet the M8.18d selection reads them once, after training, so that no
reading of them guides the training: the page and `api/analyse` treat them
as a final test list (with their own explanation), and `inkinbox analyse`
needs `--read-test-once` for that one reading.

**The diagnostic list (`math-v5`) is analysed on its dev samples.** Its
captures hold dev and test prompts; **Analyse** (and `inkinbox analyse`)
reads the confirmed dev samples only, without the test warning, and adds
per category, step and vocabulary tables (`by_category`, `by_step`,
`by_vocabulary`) to the aggregates. Its test samples are never read from
the page: no reading of them is sent to it, stored or not.

**Analyse** runs the current models on the capture, on this machine:

- **words captures**: the line models of `line_models` (M2.9 and M2.10 by
  default) with the site's decoder and defaults (`crates/wasm`): each
  sample's reading type (from the sample, else from its stored reading),
  the language's character LM for `auto` and `text`, the maths LM for
  `inline-math` and `alphanumeric`, beam 16 for `number`, marks in stroke
  order, four candidates;
- **maths captures**: `math_model` (M8.17b) on confirmed formulas, five
  candidates, compared on canonical LaTeX tokens. With `math_prior` (the
  M8.11c LaTeX token prior), every formula is read twice: without the prior,
  and with n-best rescoring at `math_prior_weight` (reported as
  `m8.17b-math-preview+prior-0.25`). A braced system of equations (a tall
  left brace and two to six equations) reads as one candidate,
  `\begin{cases} … \\ … \end{cases}`, from the best reading of each row
  and scored by its weakest row ([ADR 0052](../adr/0052-math-systems.md),
  the reader of `inkrec math-read --systems`). Any other formula keeps the
  same five candidates and the same results as before. Results analysed
  before this change still count as current: analyse a capture again to
  read its systems.
- **multi-line captures**: the line models, as for a multi-line words
  capture, on each line found by `segment_lines`.

Per sample and model: the top reading with its n-best, strict CER (token
error rate for maths), exact or not, the rank of the reference in the
n-best, and the errors by category (wrong letter or digit, accent lost or
added, case, missing or extra character, wrong, missing or extra token).
The page marks the wrong characters of each reading. Per model: samples,
exact, CER, references found in the n-best, the same by reading type, and
error counts by category.

The analysis runs as a separate process, `inkinbox analyse ID`, started
with `nice -n 19` and at most two worker threads. The page polls its
progress. Results are cached next to the capture, in
`captures/<folder>/analysis/<key>/` (mode 700): `status.json`,
`results.json` and `job.log` (mode 600). They record the ZIP's SHA-256 and
the models' pinned hashes; the page flags results made with other models
or bytes. One analysis per capture runs at a time. A capture that is, or
holds samples routed to, a test split needs an explicit confirmation,
because a test split is read once only.
Changing a model (for example the default maths model, M8.11d to M8.17b on
2026-12-26) only flags earlier results as made with other models: nothing
is analysed again until someone presses Analyse, final test lists stay
refused, and a capture holding test-routed samples still needs the
confirmation. Routing does not depend on the models. Fetch the new bundle
with `inkinbox models fetch` before analysing.

**Models.** The bundles are pinned in `crates/inbox/src/models.rs`: Hub
repository `InkCommons/inkcommons-recognition-preview`, a revision (the
commit of the tag) and the SHA-256 of every file. They live in
`model_cache`, one folder per tag. The service itself never downloads:

```sh
inkinbox models status                        # ready or missing, per bundle
inkinbox models fetch                         # the configured models, with curl, from the pinned revision
inkinbox models fetch m2.8-preview            # one bundle
inkinbox models import m2.9-preview /path/to/model.safetensors /path/to/lm/*.lm ...
```

`fetch` keeps a file only if its SHA-256 is the pinned one. `import` copies
local files into a bundle, each where its SHA-256 is pinned, whatever its
name. Every analysis checks the hashes again before loading. A bundle
pinned without a revision (none at present) can only be imported.

**Local line models.** `inkinbox read-lines ID OUT NAME=DIR...` reads a
one-line capture (words, line held-out) with unpinned local line models,
for a dev selection such as M2.10 (`scripts/m210/README.md`). Each `DIR`
holds `model.safetensors`, `model.alphabet.txt` and `lm/` (`fr-4.lm`,
`en-4.lm`, `math-5.lm`, `fr.lex`, `en.lex`). Every confirmed sample is read
with the site decoder and its prompt's output type, with four decoding
arms in one pass: plain, open lexicon (penalty 5, text output only), test-time
augmentation (default variants, pool 4) and both. `OUT` must be new; it is
written mode 600 and holds the readings, so it stays private. The command
prints counts only. A capture with test prompts needs `--read-test-once`.

### Routing

Per capture or per selected samples, the maintainer can:

- **Evaluate**: add to a private evaluation set, choosing the split
  explicitly: `eval-private`, or the reserved `test` or `dev`. The test
  split is read once only; the page warns and the server requires the
  confirmation.
- **Mark for training**: add to the pool of the next training run. Nothing
  is trained here.
- **Exclude** a bad sample (wrong prompt, accidental stroke), or **clear**
  a route.

The page greys out what the contributor did not allow and the server
refuses it: training needs *training* in `contributor.uses`, evaluation
needs *evaluation*. Maths captures on a test list (`math-v1`, `math-v3`), on `math-v4` to `math-v7` (each sample to its prompt's split) or
the dev list (`math-v2`) can only go to that split and never to training;
captures of the Evaluate page's list (`math-eval-v1`, intake split
`eval-extra`) are evaluated in `eval-private` only, and may be marked for
training when the contributor allowed it. Multi-line captures never go to
training, whatever the contributor ticked; each sample goes to the split
of its prompt (`dev` or `test`), so a capture mixing both is routed in two
decisions. Decisions go
to the private registry `$INKCOMMONS_PRIVATE/registry.toml`, with time,
author and history; its format and the command that reads it are in
[registry.md](registry.md).

A style profile of one writer (ADR 0043) reads training routes only:
`inkinbox graphometry profile --own --out PROFILE.json [--report PROFILE.html]
[--lang fr|en]`, or capture ids instead of `--own`. The prompt text of each training
sample is aligned to its ink with the line model (`--model TAG|DIR`,
default m2.10-preview, or `--no-align`). Alignments the model does not
support are dropped, not guessed. A multi-line sample is aligned line by
line, and only when its ink splits into as many lines as its text; its lines
then count as lines, and the sample as a page for the layout's page
measures (line spacing, margins, line length, x-height drift). Without a
multi-line sample these are unavailable. The files are personal
data, written with mode 600; a path inside a Git working tree is refused
without `--force`. The terminal shows counts and the names of the available
measures only.

### Style profiles

The **Style profiles** view (`#/styles`) lists the writers: the
maintainer's own ink, then each contributor, by consent register entry id
and grouped by sender address. It shows no address and no name.

A contributor's capture may be measured for style only if its consent
register entry has notice 1.2 or later (the first notice that names style
measurement) and training allowed, and the writer has neither withdrawn
training nor been erased (ADR 0043, rule 7). This holds even when training
was allowed under notice 1.0 or 1.1. The maintainer's own captures
(`own_captures`) are exempt.

A writer with no capture that passes is refused, and the page shows the
reason. The same gate applies to `inkinbox graphometry profile` with capture
ids: refused captures are counted by reason and never read.

For an allowed writer, the page offers four actions:

- **Compute the profile** reads that writer's samples routed to training
  only, as `inkinbox graphometry profile` does. It aligns their text to the
  ink with the pinned line model in `[analysis] model_cache`; without it,
  the profile has no letters and the page says so. It writes
  `graphometry/<writer>.json` in the private root (folder mode 700, file
  mode 600).
- **The view** shows the stored profile section by section, as in the v1
  format: frame and input counts, summary measures, letters and
  allographs, marks, joins, layout, kinematics, pressure and tilt, and
  maths. Each summary shows its estimate (mean), the 95 % interval of the
  mean, the sd, a small distribution (5–95 % line, 25–75 % box, median and
  mean; mean ± sd below 20 observations), the coverage, n and the status.
  Unavailable elements are greyed out with their reason (no text-to-ink
  alignment, no time channel, too few observations). Letters are listed
  with n, status, class and allographs, and drawn as mean strokes with a
  light envelope of ±2 sd along each variation mode. Joins are sortable
  tables of letter pairs and letter class pairs with p(connect) and n,
  showing n ≥ 5 by default. The page draws in plain HTML and inline SVG
  (`assets/stats.js`), with no library and no outbound request.
- **Download** saves the stored profile from the page itself, on the
  maintainer's machine. There is no public link.
- **Test generation** writes a text with the pinned Cursive engine, through
  `inkcommons_graphometry::engine`. The engine uses three parts of the
  profile:
  - the letter templates, which are allographs with status ok, with their
    frequencies, mean shapes and modes. An allograph seen at least 5 times
    is drawn in the writer's own strokes and stroke order, even when it is
    built differently from the school letter (a print capital, an
    exclamation mark with a detached dot). The preview lists the characters
    written with the school model;
  - the connection rate per letter pair, from the pair's own entry or else
    from its letter classes. The pen lifts where the writer lifts;
  - the global parameters, fitted so that the engine's own ink matches the
    profile's measures. They are the slant, baseline angle, width, word
    spacing, speed, pauses, variation, baseline jitter, ascender and
    descender proportions, pressure level, loops and lifts before round
    letters. Letter templates keep their own size and width, so the shape
    parameters (proportions, width, size variation) are fitted on the school
    letters alone, and the spacing and timing on the whole line.
  One of the writer's training samples is shown alongside. The preview stays
  in memory and is never stored or exported.
- **Any text length.** The engine lays out at most 128 characters at a
  time, so the text is split at its newlines and wrapped at word
  boundaries to the width of the preview box (60 characters by default). A
  word longer than 128 characters is cut. Each line is laid out with its own
  seed (the seed plus the line index) and the lines are laid out as a page
  with the profile's layout (graphometry `layout`: line spacing, margin
  drift, size drift, baseline bow, word baseline offsets). The page shows
  the values used; each one the profile does not measure is a neutral
  default (four x-heights between flat lines), labelled "default". Next
  to a training sample, a multi-scale table compares the sample and its
  generated page: baseline angle, wander and curvature, word gap, word
  baseline spread and size change along a line (median over the lines),
  and, from two lines, line spacing, left margin, margin drift and x-height
  drift down the page. A third column gives the value the generator used,
  "default" when the profile does not measure it. The
  refusal rules run on the whole text first. A synthetic text of 5,000
  characters (85 lines) takes about 0.7 s in a debug build.
- **Fixed scale.** The preview and the real sample are drawn at the same
  x-height in pixels. The preview grows downwards with the text and is never
  shrunk to fit its box.
- **Same text as a training sample.** The default view, shown when the
  test generation panel opens, and the button of the same name. It draws
  one of the writer's training samples (training-routed only), then its text
  generated in the writer's style with the chosen seed, at the same fixed
  scale. Each press shows the next sample. A table compares them: the mean
  DTW distance per letter in x-heights (graphometry `fidelity::compare`) and
  the slant, ascender and descender ratios, letter width, word gap, letter
  height CV and connection rate of both. The sample's letters are aligned
  with the profile's line model (`m2.10-preview`), in memory. Without that
  model, when the alignment is rejected, or for a sample of several lines,
  the table gives the reason instead. The x-height is not compared: both
  are drawn at the same x-height.
- **Coherence.** Under the preview, one line of measures of the generated
  ink: consecutive letters that overlap beyond 0.05 square x-heights (i-dots, t-bars
  and accents excepted), the coefficient of variation of the x-height, the
  ascender and descender ratios against the profile's, the m and n
  letters whose arch count is wrong, and the character error rate of the
  first eight lines read back by the pinned `m2.9-preview` line model
  (greedy decoding). The read-back needs that bundle in the model cache
  (`inkinbox models fetch m2.9-preview`) and is left out without it. On the
  synthetic writer of the tests the style reads back at a CER of 0.017,
  the school model at 0.003.

### Set of writers

The list has a **Set** column: tick at least two allowed writers whose
profile is computed, then open **Statistics of the selected writers**
(`#/population`). The server applies the style gate to every writer of the
set, as for one writer (notice 1.2 or later with training allowed, or the
maintainer's own captures), reads their stored profiles and pools them in
memory into a population profile (ADR 0043, section 3.11):

- each summary has `within`, the pooled within-writer spread (the
  n-weighted mean and the pooled sd), and `between`, the distribution of
  the per-writer means (mean and sd, quantiles from 20 writers), with a
  95 % interval of the pooled mean by bootstrap over writers;
- each letter is pooled from every writer's most frequent well-measured
  allograph, for the writers whose allograph has the most common number of
  strokes: the shape has the pooled within-writer modes and a
  between-writer model of the per-writer mean shapes (dashed envelope;
  modes from 10 writers);
- an element is `ok` only when at least 5 writers measured it well enough.

The page shows the same sections as for one writer, with the between-writer
spread next to the within-writer spread and the number of writers behind
each element. **Compare one writer with the set** adds, per measure, the
writer's value, its z-score against the between-writer distribution and
its percentile among the writers of the set. The writer may be outside the
set.

Nothing is written on the server, and no per-writer value leaves it. A set
below 5 writers is a preview only. From 5 writers, **Download the
population (private)** asks the server for the export
(`POST api/style/population/export`, refused below 5 writers), in which
every element measured by fewer than 5 writers keeps only its status; the
browser saves it on the maintainer's machine. It is still not published by
the page.

Test generation has no text restriction: any text, names and signature
wording included, for the maintainer's own ink and for every contributor
measured under a notice after 1.2. Notice 1.2 promised that signatures and
names are never generated, so a contributor with captures recorded under
exactly that version keeps a narrow refusal: explicit signature wording
("signature", "signé", "lu et approuvé", "bon pour accord", "paraphe",
"signed", "yours sincerely") and any word of their own names, which covers
a text made only of their name. Other people's names are allowed. The
names are read at request time, never stored in the profile and never
echoed: the credit name and the address local part from the consent
register. Matching ignores case, accents, digits and punctuation, takes
name parts of two letters or more, and skips particles such as "de" or
"van" on their own. The error says which rule applied. The page notes the
exception only for such a writer. The `own_names` setting is no longer
used. Texts have no length limit.

## Security limits

- One request at a time, on one thread. A slow client holds the service
  until it finishes; the proxy in front should buffer uploads and time out
  idle clients. Analyses run in their own processes and do not block it.
- No TLS: the reverse proxy terminates HTTPS. Without a proxy, use
  loopback, or a trusted LAN in token mode, knowing the token then crosses
  the network in clear.
- The checks match the current page formats. A ZIP rewritten by another
  tool (compressed, reordered) is rejected; re-export it from the page.
- Text fields are checked for their form only: the service cannot tell
  whether ink or a credit name contains personal content. The maintainer
  still reviews each accepted folder.
- The maths and multi-line rebuilds run `cargo` in the configured checkout, with fixed
  arguments; nothing from the ZIP reaches a command line.
- Linux only (file modes, `/dev/urandom`). It is not part of the
  WebAssembly build.

## Firewall

The default loopback address needs no firewall rule. If the service listens
on another address, restrict its port to the proxy. On this kind of host
`nftables` is common; inspect the ruleset first and adapt the table and
chain names:

```sh
sudo nft list ruleset
# allow the proxy network only, drop everyone else on the port
sudo nft add rule inet filter input tcp dport 8737 ip saddr != 172.20.0.0/16 drop
```

With `ufw`: `sudo ufw allow from 172.20.0.0/16 to 172.20.0.1 port 8737 proto tcp`
then `sudo ufw deny 8737/tcp`. Do not open the port to the Internet.

## Reverse proxy examples

These examples use the placeholder hostname `inkcommons.intra.example.org`.
They are sketches for review: check them against the current Traefik,
Caddy, nginx and Authelia documentation before use. The real hostname
goes in the proxy's own files and in `public_origin`, never in this
repository.

### Traefik v3, file provider, Docker gateway

Pattern: Traefik runs in Docker on the same host; the service listens on the
Docker network's gateway address (here `172.20.0.1`), or on loopback with a
small relay to that address. Configuration:

```toml
[serve]
bind = "172.20.0.1"
port = 8737
trusted_proxies = ["172.20.0.0/16"]   # better: the Traefik container's fixed address, /32
allowed_groups = ["admin"]
require_token = true
public_origin = "https://inkcommons.intra.example.org"
# Authelia's sign-out page; `rd` brings the browser back here afterwards.
logout_url = "https://auth.intra.example.org/logout?rd=https://inkcommons.intra.example.org/"
```

With a loopback relay the peer is `127.0.0.1`, so the default trusted list
applies, and every container that can reach the relay counts as trusted:
keep `require_token`.

Route, in a file of Traefik's file provider:

```yaml
http:
  routers:
    inkcommons-ingest:
      rule: "Host(`inkcommons.intra.example.org`)"
      entryPoints: [websecure]
      middlewares: [intra-security, authelia@docker]
      service: inkcommons-ingest
      tls: {}            # the wildcard certificate of the intranet domain
  services:
    inkcommons-ingest:
      loadBalancer:
        passHostHeader: true
        servers:
          - url: "http://172.20.0.1:8737"
```

Under a sub-path instead, add a prefix rule and strip it; Traefik then sends
`X-Forwarded-Prefix`:

```yaml
http:
  routers:
    inkcommons-ingest:
      rule: "Host(`tools.intra.example.org`) && PathPrefix(`/ingest`)"
      middlewares: [intra-security, authelia@docker, inkcommons-ingest-strip]
      # entryPoints, service and tls as above
  middlewares:
    inkcommons-ingest-strip:
      stripPrefix:
        prefixes: ["/ingest"]
```

The `authelia` forward-auth middleware must list the identity headers in
`authResponseHeaders`, so that Traefik replaces any value a client sent:

```yaml
# Docker labels of the Authelia container, or the same keys in a file
forwardAuth:
  address: "http://authelia:9091/api/authz/forward-auth"
  trustForwardHeader: true
  authResponseHeaders: [Remote-User, Remote-Groups, Remote-Email, Remote-Name]
```

### Authelia access rule

```yaml
access_control:
  rules:
    - domain: "inkcommons.intra.example.org"
      policy: two_factor
      subject:
        - "group:admin"
```

### Caddy

```caddyfile
inkcommons.intra.example.org {
	request_header -Remote-User
	request_header -Remote-Groups
	request_header -Remote-Email
	request_header -Remote-Name
	forward_auth authelia:9091 {
		uri /api/authz/forward-auth
		copy_headers Remote-User Remote-Groups Remote-Email Remote-Name
	}
	request_body {
		max_size 64MB
	}
	reverse_proxy 127.0.0.1:8737
}
```

Caddy sends `X-Forwarded-Proto` and `X-Forwarded-Host`. For a sub-path, use
`handle_path /ingest/*` around `reverse_proxy` and add
`header_up X-Forwarded-Prefix /ingest` inside it.

### nginx

```nginx
server {
    listen 443 ssl;
    server_name inkcommons.intra.example.org;
    # ssl_certificate …; ssl_certificate_key …;
    client_max_body_size 64m;

    location = /internal/authelia/authz {
        internal;
        proxy_pass http://authelia:9091/api/authz/auth-request;
        proxy_set_header X-Original-Method $request_method;
        proxy_set_header X-Original-URL $scheme://$http_host$request_uri;
        proxy_set_header X-Forwarded-For $remote_addr;
        proxy_set_header Content-Length "";
        proxy_set_header Connection "";
        proxy_pass_request_body off;
    }

    location / {
        auth_request /internal/authelia/authz;
        auth_request_set $user $upstream_http_remote_user;
        auth_request_set $groups $upstream_http_remote_groups;
        auth_request_set $email $upstream_http_remote_email;
        auth_request_set $name $upstream_http_remote_name;
        auth_request_set $redirection_url $upstream_http_location;
        error_page 401 =302 $redirection_url;

        # Set, and so replace, the identity headers.
        proxy_set_header Remote-User $user;
        proxy_set_header Remote-Groups $groups;
        proxy_set_header Remote-Email $email;
        proxy_set_header Remote-Name $name;
        proxy_set_header Host $host;
        proxy_set_header X-Forwarded-Proto $scheme;
        proxy_set_header X-Forwarded-Host $host;
        proxy_pass http://127.0.0.1:8737;
    }
}
```

For a sub-path, use `location /ingest/ { … proxy_pass http://127.0.0.1:8737/; }`
with `proxy_set_header X-Forwarded-Prefix /ingest;`.
