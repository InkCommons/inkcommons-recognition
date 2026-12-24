<!--
SPDX-FileCopyrightText: 2026 InkCommons contributors
SPDX-License-Identifier: MIT
-->

# Interoperability investigation (initial)

The current report is a versioned experimental JSON object and a JSON Schema;
it is not a new international standard. Original InkML remains authoritative.

| Candidate | Appropriate role | Decision / open work |
| --- | --- | --- |
| [InkML](https://www.w3.org/TR/InkML/) | Source and synthetic ink, contexts and time channels. | Reuse Recognition's parser for the explicitly supported subset; do not rewrite unknown channels with its zero-filling writer. Preserve the original and audit clock references and channel transformations. |
| JSON / JSON Schema | Local small reports and validation contracts. | Experimental stroke report and draft-2020-12 schema available; the schema version is not yet a shared cross-repository contract. |
| JSON Lines / CSV | Streaming or tabular measurements. | Not implemented. Define a row grain and escaping, provenance references, null/status semantics and grouping without collapsing distinct writers or strokes. |
| [Apache Arrow](https://arrow.apache.org/docs/format/Columnar.html) | Language-agnostic columnar in-memory representation and serialization. | Evaluate the official Rust implementation and its Wasm dependency/size budget. Do not equate Arrow IPC with Parquet. |
| [Apache Parquet](https://parquet.apache.org/docs/file-format/) | Persistent analytical columnar storage. | Candidate for native corpus export and DuckDB interoperability, not implemented. Investigate Arrow mapping, metadata retention and streaming resource budgets. |
| [UCUM](https://ucum.org/ucum) / [QUDT](https://qudt.org/) | Machine-readable units and quantities. | `s` and dimensionless `1` are plausible units; `source_unit` and `source_unit/s` are explicit project placeholders, **not** claimed as UCUM codes. Map only verified units and calibration. QUDT mapping and terms remain to review. |
| [W3C PROV-DM](https://www.w3.org/TR/prov-dm/) | Provenance entities, activities and responsible agents. | Candidate vocabulary for source, measurement and generation lineage. Current metadata is not a PROV representation and makes no conformance claim. |

Any future Arrow/Parquet adapter should test exact null vs unavailable reasons,
metric-definition versions, immutable source/trace references, consent and
synthetic/inferred origin across Rust, Julia, Python, R, JavaScript and DuckDB.
No external dataset or third-party implementation has been adopted by this
note. Review each package's version, license and Wasm requirements first.
