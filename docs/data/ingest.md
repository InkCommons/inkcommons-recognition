# Intake of capture ZIPs (`inkinbox`)

Contributions arrive as ZIPs exported from the capture, evaluation and maths
pages ([collection by e-mail](contribution-protocol.md#collection-by-e-mail)).
`inkinbox` lets the maintainer file them without an assistant: a command
line tool, `inkinbox ingest`, and the same checks behind a small private
upload page, `inkinbox serve`. Both live in [`crates/inbox`](../../crates/inbox).

Everything stays on the maintainer's machine. The service has no HTTP client,
makes no outbound connection and sends no telemetry. It writes only under the
private root and, for maths, under the ignored `data/raw/` and
`data/generated/` of a configured recognition checkout.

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
     samples). The rules are those of `readCaptureZip` in `collection.mjs`;
     `crates/inbox/tests/data/site/` holds ZIPs written by it
     (`node crates/wasm/js/site-capture-zips.mjs`), and the check script
     verifies they are current.
   - **Maths** ([math-capture.md](math-capture.md)): manifest v1, prompt list
     name, version and SHA-256 against this repository's list (`math-v1` and
     `math-v3` go to the test split, `math-v2` to the dev split, and the
     Evaluate page's `math-eval-v1` to `eval-extra`, never test or dev), the
     licence, uses and input method, each formula's canonical LaTeX against the list, `refs.tsv`, the
     InkML annotations of every confirmed formula, and each optional
     `pressure` (against the ink of confirmed formulas), `guides` and
     `reading` (the Evaluate page's maths reading: token errors, token error
     rate and exact recomputed from the LaTeX tokens, model, decoding with
     `latexPrior`). CONSENT.md then counts the readings and exact ones.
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
   600): `<date>` is the UTC date, `<kind>` `words` or `math`, `<set>` the
   evaluate run's set (`words`, `numbers`), else the word list (`fr`, `en`,
   `custom`), or `v1`/`v2` for maths; `-2`, `-3`… if the folder exists. Next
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
   - **Words:** `ingest/words-index.jsonl` is rebuilt from every accepted
     words ZIP in the log, one row per sample: language, list, set, uses,
     input method, prompt, reference text, stroke count and the reading's
     errors and CER. Later evaluations read it; it is never in Git.
6. **Report.** One JSON object per ZIP, also appended to `ingest/log.jsonl`:
   `status`, `reasons`, `kind`, `list`, `set`, `split`, `samples`,
   `confirmed`, `uses`, `licence`, `publishable`, `credit` (`anonymous` or
   `named`, never the name), `input`, `guessed`, `run` (`count`, `exact`,
   `cer`), `pressure` (`min`, `max`), `destination`, `corpus`,
   `uploaded_by`, `sha256` and `at`.

```text
$INKCOMMONS_PRIVATE/
  captures/<date>-<kind>-<set>[-n]/   ZIP, SHA256SUMS, CONSENT.md
  ingest/log.jsonl                    every report, oldest first
  ingest/words-index.jsonl            accepted word samples
  ingest/quarantine/<date>-<kind>-<sha16>/   ZIP, SHA256SUMS, NOTE.md
  ingest/tmp/                         uploads until checked, then deleted
```

## Configuration

`inkinbox` reads `$INKCOMMONS_INGEST_CONFIG`, else
`~/.config/inkcommons/ingest.toml`. The private root comes from
`$INKCOMMONS_PRIVATE` or `private_root`; it must be absolute and outside any
Git working tree. Unknown keys are errors. The repository holds no private
path or hostname: they go in this file only.

```toml
# token = "…"   written here by `inkinbox token` or the first `serve`

private_root = "/path/to/private"                # or $INKCOMMONS_PRIVATE
recognition_checkout = "/path/to/inkcommons-recognition"   # optional, maths only
rebuild_math = true                              # default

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

## Security limits

- One request at a time, on one thread. A slow client holds the service
  until it finishes; the proxy in front should buffer uploads and time out
  idle clients.
- No TLS: the reverse proxy terminates HTTPS. Without a proxy, use
  loopback, or a trusted LAN in token mode, knowing the token then crosses
  the network in clear.
- The checks match the current page formats. A ZIP rewritten by another
  tool (compressed, reordered) is rejected; re-export it from the page.
- Text fields are checked for their form only: the service cannot tell
  whether ink or a credit name contains personal content. The maintainer
  still reviews each accepted folder.
- The math rebuild runs `cargo` in the configured checkout, with fixed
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
