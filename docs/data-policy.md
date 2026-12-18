# Data policy

1. **Licences before data.** A dataset enters `data/datasets.toml` as `candidate`. It may be downloaded for training only when `status = "approved"`, which requires a known licence, an `https` licence URL, a check date and a reviewer. `inkrec check-datasets` enforces this in CI.
2. **Nothing in git.** Raw and generated data go under `data/raw/` and `data/generated/` (ignored) or to the Hugging Face Hub. Only tiny synthetic fixtures are committed.
3. **Handwriting is personal data.** Real ink can identify a writer. Volunteer contributions need consent, anonymisation and withdrawal (task M1.5). Each volunteer chooses anonymous or named credit and whether their ink may also train models ([ADR 0025](adr/0025-contributor-credit-and-uses.md)). Children's handwriting needs an academic partner and an ethics review (task M5.4).
4. **Respect terms.** Research-only or non-commercial corpora may be used for evaluation or research models only if their terms allow it, and models trained on them carry the same restriction in their model card.
5. **Synthetic first.** The InkCommons Cursive engine produces labelled ink with per-character stroke spans under MIT. It is the default training source until real corpora are approved.
