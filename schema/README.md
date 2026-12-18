# Schemas

[Recognition result v1](recognition-result.v1.json) uses JSON Schema draft
2020-12. See the [examples](examples/) and the [specification](../docs/spec/recognition-result.md)
for semantic checks and source ink bounds.

[InkML profile v1](inkml-profile.v1.json) describes the JSON inside the
`inkcommons-profile` annotation. Resolve its references with the result schema
above. The [profile specification](../docs/spec/inkml-profile.md) defines the
surrounding XML, including plain-text metadata, and shows a complete example.

[Recognition result v2](recognition-result.v2.json) covers standalone ink,
image and mixed results. See the [v2 specification](../docs/spec/recognition-result-v2.md)
for geometry checks and v1 promotion. The InkML profile still references v1.

[Maths result v1](math-result.v1.json) describes one recognition of one maths
region, and [the `inkcommons-math` annotation v1](inkml-math-annotation.v1.json)
stores maths regions with their reference graph and result in InkML. Both
resolve references with the result v1 schema. The [maths result
specification](../docs/spec/math-result.md) defines the graph, LaTeX, MathML
and ink checks that a schema cannot express.
