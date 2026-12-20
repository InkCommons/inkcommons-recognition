# Runbook: a writer's request (access, copy, training, erasure)

For the maintainer. Contributions arrive by e-mail
([collection by e-mail](contribution-protocol.md#collection-by-e-mail)) and
are filed with `inkinbox` ([ingest.md](ingest.md#consent-register-and-writers-requests)).
This page lists the operator steps only; what the writer is told is in the
participant notice, reviewed separately.

## At intake

1. Upload the ZIP with the sender's address, the date received and the
   subject (the page's sender fields, or `inkinbox ingest --from …
   --received … --subject …`).
2. Check that the report says the sender was recorded, then delete the
   e-mail.
3. A ZIP filed earlier without these details:
   `inkinbox consent add <SHA-256 of the ZIP> --from … --received … --subject …`.

## When a request arrives

Answer within one month of receiving it. Requests come by reply to the
collection address.

1. **Identify the writer.** The request comes from the same sender
   address as the contribution, or gives the date and subject of the
   contribution e-mail. Do not ask for new handwriting.

   ```sh
   inkinbox request writer@example.org list
   inkinbox request --date 2026-12-19 --subject "[InkCommons] Contribution – words – 2026-12-19" list
   ```

   If several entries match and only some are the writer's, add
   `--entry r-…` to the next commands. If nothing matches, say so in the
   reply and ask for the date and subject.

2. **Do what is asked.**

   | Request | Command |
   | --- | --- |
   | What do you hold about me? | `inkinbox request ADDRESS list` (to read), then `export` |
   | A copy of my data | `inkinbox request ADDRESS export ~/inkcommons-private/requests/<date>` |
   | Stop using my ink for training | `inkinbox request ADDRESS restrict`, check, then `--confirm` |
   | Delete my contribution | `inkinbox request ADDRESS erase`, check, then `--confirm` |

   - `export` writes a new folder, mode 700: the ZIPs as received,
     `access.json` and `samples.tsv`. Send it to the requesting address
     only, then delete the folder.
   - `restrict` and `erase` print what they would do; run them again with
     `--confirm`.
   - `erase` exits with status 3 when it finds copies it did not make
     (for example a kit's work folder): delete them, then run it again
     until it reports the entry reduced.

3. **Work through the checklist** that `restrict` or `erase` prints:
   mailbox (inbox, archive, trash), training runs and frozen manifests,
   copies on the compute machine, backups (reapply before any restore),
   credits file, publications.

4. **Reply** to the writer to confirm what was done, from the collection
   address. Delete the request e-mail once the case is closed.

## Records

- `inkinbox request ADDRESS list` shows the history of each entry
  (recorded, restricted, erasure started, erased) with dates.
- `consent/erasures.jsonl` holds one line per erasure run, with keyed
  hashes and the verification result only.
- After an erasure the entry keeps the proof of consent and withdrawal
  (dates, notice version, choices, scope) and a keyed hash of the address;
  a later request from that address finds it.

## Other requests

| Request | Command |
| --- | --- |
| Change or remove my credit name | `inkinbox request ADDRESS rename "NAME"` or `rename --anonymous`, check, then `--confirm` |
| A detail of my capture was wrong (input method) | `inkinbox registry correct ID --input METHOD --note "…"` |

- `rename` updates the register and the notes next to the captures; the
  received ZIPs keep the original credit in their manifest. Apply the
  change to the credits file at its next version.
- `registry correct` records the correction with its date and note; the
  ZIP stays byte-identical.
- The notice version of an entry recorded without it, or recorded wrong:
  `inkinbox consent notice ENTRY VERSION`.

## Terms

To check the terms:

```sh
inkinbox consent terms             # what is past its term
inkinbox consent terms --confirm   # purge reduced proofs past 5 years
```

Contributions listed as past their term (3 years after the writer's last
contribution) are erased one by one with
`inkinbox request --entry ID erase --reason expiry`, as above.
