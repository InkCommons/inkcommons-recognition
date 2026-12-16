# 0001 · Repository scope

- Status: accepted
- Date: 2026-12-16

## Context

InkCommons stores handwriting as ink (InkML) and renders school cursive with the InkCommons Cursive engine. Users want to search and reuse what they write, which needs handwriting recognition.

## Decision

Recognition lives in its own repository, `inkcommons-recognition`. It owns datasets policy, models, the recognition engine, evaluation and the result contract. Editors integrate through `inkcommons-core`. The Cursive engine is a data source only and never depends on a model.

## Consequences

- Model and data work does not slow down the editors and the engine.
- Contracts (result schema, InkML profile) must be versioned and shared with `inkcommons-core`.
