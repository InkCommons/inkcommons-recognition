# InkCommons Recognition

Online handwriting recognition for InkCommons: turn pen strokes (InkML) into text, French and English first, while keeping the original ink.

- **Online:** the recogniser reads pen trajectories (points, time, pressure), not images.
- **Rust engine, WebAssembly first:** preprocessing, inference and decoding are pure Rust and build for `wasm32-unknown-unknown`, so the same engine runs natively and in a browser.
- **Julia for machine learning:** training, experiments and analysis live in `ml/`. Weights are exchanged as safetensors.
- **Ink first:** recognised text is an annotation linked to strokes. The ink is never replaced.
- **Licences before data:** no dataset is used before its licence is reviewed in `data/datasets.toml`.

Status: foundations (milestone M0). See [ROADMAP.md](ROADMAP.md).

For [local training with a random or replayable seed](ml/campaigns.md), run `just train-setup` once and then `just train`.

## Layout

| Path | Content |
| --- | --- |
| `crates/recognizer` | Ink types, preprocessing, `Recognizer` trait, result types |
| [`crates/wasm`](crates/wasm/README.md) | Local browser and Node recognition package, ES module and TypeScript declarations |
| `crates/inkml` | InkML reader and writer |
| `crates/eval` | `inkrec` command: CER/WER scoring, dataset manifest checks |
| `crates/fixtures` | Synthetic fixtures from the InkCommons Cursive engine |
| `crates/synth` | `inksynth` generator and [synthetic dataset card](docs/datasets/inkcommons-synthetic.md) |
| `crates/inbox` | `inkinbox`: intake of volunteer capture ZIPs and the private upload page ([docs](docs/data/ingest.md)) |
| `ml/` | Julia package `InkCommonsML` |
| `data/datasets.toml` | Dataset candidates and licence review |
| `data/texts.toml` | Licensed French and English prompts for synthesis |
| `eval/` | Fixtures and evaluation reports |
| `docs/` | Architecture, specifications, research, ADRs, templates |

## Quick start

```sh
# Node.js 24 runs the WebAssembly smoke test.
rustup target add wasm32-unknown-unknown
./scripts/check.sh
cargo run -p inkcommons-eval -- score refs.tsv hyps.tsv
```

## Private intake (maintainer)

Volunteer capture ZIPs are checked, classified (accepted, quarantined or
rejected) and filed in the maintainer's private store by `inkinbox`, from the
command line or a small upload page behind the maintainer's reverse proxy.
Nothing is installed or started automatically. See
[docs/data/ingest.md](docs/data/ingest.md) for the configuration, security
limits, proxy examples and the systemd user unit template.

```sh
cargo run --locked --release -p inkcommons-inbox -- token     # create the upload token (mode 600)
scripts/serve-ingest.sh                                       # serve on 127.0.0.1:8737
cargo run --locked --release -p inkcommons-inbox -- ingest a.zip b.zip
```

## Contributing

Humans and agents follow the same guide: [AGENTS.md](AGENTS.md) and [CONTRIBUTING.md](CONTRIBUTING.md).

## Licence

Code: MIT. Datasets and models have their own licences, recorded in `data/datasets.toml` and in model cards.
