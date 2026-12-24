# Record of processing activities (GDPR Art. 30)

Version 1.3 of 2026-12-24,
matching [notice version 1.3](consent-en.md). The Art. 30(5) exemption for
small organisations does not apply, because the collection is not
occasional. This public record holds nothing that the notice and the
[protocol](contribution-protocol.md) do not already publish; hostnames,
paths, the consent register and any writer data stay private.

## Controller

Sébastien Celles, InkCommons maintainer, as a private individual.
Contact: `s.celles+inkcommons@gmail.com`. No data protection officer, no
representative, no joint controller.

## Processing: volunteer handwriting for recognition tests (M1.5)

| Item | Entry |
| --- | --- |
| Purposes | Measure the accuracy of handwriting recognition (evaluation); train recognition models for writers who opt in; for the same writers, measure their handwriting style to generate private synthetic training ink (ADR 0043), never published (for writers who consented under notice 1.2, never their names or signatures); manage consent, choices, credits and rights requests. |
| Lawful basis | Consent, Art. 6(1)(a), for evaluation and training. Legal obligation, Art. 6(1)(c), for proof of consent and handling of requests (Arts. 7(1), 12–22). |
| Data subjects | Adult volunteers, 18 or over, writing in their own hand. No children. |
| Categories of data | Pen strokes (positions, order, timing, pressure where available), start and end times, prompt and transcription, page language, device category, input method and pointer type, paper shown, model readings, choices (uses, licence, credit) and an optional credit name; an optional writer profile (language and country in which the writer learned to write, writing hand: ADR 0042), reported only in groups of at least 5 writers; from the e-mail, the sender address, date and subject. No special categories sought; handwriting is not processed to identify anyone. |
| Recipients | None besides the controller. E-mail transits through the writer's provider and the controller's e-mail provider. Published: anonymous group statistics and the credits list only. |
| Transfers outside the EEA | Only e-mail in transit through the controller's e-mail provider, which may process data outside the EEA under its own safeguards. Storage and processing are in France. |
| Retention | E-mail deleted once filed. Contributions: 3 years after the writer's last contribution, reviewed yearly. Temporary run copies: deleted after each run. Minimal proof of consent and withdrawal: at most 5 years after processing ends. No backup of the private storage, so an erasure leaves no copy behind. |
| Security measures | Storage on the controller's own machines, outside any Git repository, files readable by the owner only; private intake tool reachable only after authentication, with no outbound connection; no ink in Git, issues, CI or the Hugging Face Hub; anonymity review before any publication. |

Review this record when the purposes, data, recipients, places or
retention change, and at the yearly retention review.
