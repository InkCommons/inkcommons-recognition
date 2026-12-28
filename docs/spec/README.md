# Specifications

| Spec | Task | Status |
| --- | --- | --- |
| [Recognition result contract v1](recognition-result.md) | M0.4 | proposed |
| [Recognition result contract v2](recognition-result-v2.md) | M7.2 | proposed |
| [InkML annotation profile v1 and v2](inkml-profile.md) | M0.5, ADR 0040 | proposed |
| [Maths result v1](math-result.md) | M8.2 | accepted |
| [BiLSTM-CTC model format v1](model-format.md) | M3.1, M3.2 | proposed |

[Gesture report v5](gesture-report.md) is a separate local M5.3 prototype.
The [maths vocabulary, LaTeX subset and label graphs v1](math-vocabulary.md) (M8.3) are internal formats for maths generation, metrics and recognition, not shared contracts.
[Delayed marks v1](delayed-marks.md) (M2.6) specifies the stroke reordering inside the recogniser. It changes no shared contract.
The [recognition debug object v1](recognition-debug.md) (M4.5) is a diagnostic companion to result v1 for debug views. It is not a shared contract.

The specifications in the table are shared with `inkcommons-core`. They change only through an ADR and a version bump.
