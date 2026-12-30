# Schemas

[Recognition result v1](recognition-result.v1.json) uses JSON Schema draft
2020-12. See the [examples](examples/) and the [specification](../docs/spec/recognition-result.md)
for semantic checks and source ink bounds.

[InkML profile v1](inkml-profile.v1.json) describes the JSON inside the
`inkcommons-profile` annotation. Resolve its references with the result schema
above. The [profile specification](../docs/spec/inkml-profile.md) defines the
surrounding XML, including plain-text metadata, and shows a complete example.
Its `$defs/direction` lists the four tokens of the plain `direction`
annotation (ADR 0040), which sits beside the JSON object, not in it.
[InkML profile v2](inkml-profile.v2.json) is the same object with version 2:
inside a `traceGroup`, `truth`, `language`, `direction` and `source` then
describe that group only (ADR 0040). Its [valid and invalid
examples](examples/inkml-profile.v2/) are whole InkML files, since the rules
are on the XML around the object.

[Recognition result v2](recognition-result.v2.json) covers standalone ink,
image and mixed results. See the [v2 specification](../docs/spec/recognition-result-v2.md)
for geometry checks and v1 promotion. The InkML profile still references v1.

[Maths result v1](math-result.v1.json) describes one recognition of one maths
region, and [the `inkcommons-math` annotation v1](inkml-math-annotation.v1.json)
stores maths regions with their reference graph and result in InkML. Both
resolve references with the result v1 schema. The [maths result
specification](../docs/spec/math-result.md) defines the graph, LaTeX, MathML
and ink checks that a schema cannot express.

[Ruling ids](ruling-ids.json) lists the notebook rulings of the InkCommons
Core catalogue that a capture manifest may name in `guides.ruling` (see the
[contribution protocol](../docs/data/contribution-protocol.md)). It is a
copy: add the ids of new core rulings, never remove or rename one, and keep
`crates/wasm/js/collection.mjs` in step (its test compares the two).

[Style profile v1](style-profile.v1.json) (ADR 0043, approved on
2026-12-24) is the graphometry profile, summary measures and letter, mark,
join, layout, kinematics, pressure and maths models, of one writer (`individual`, personal data, never published) or of at least
5 writers (`population`), defined in ADR 0043 section 3, with an
[illustrative example](examples/style-profile.v1.individual.json) whose
values are invented. It is not the ADR 0042 writer profile, and it is never
written into InkML.
