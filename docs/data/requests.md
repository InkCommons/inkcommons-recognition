# Runbook: a writer's request (access, copy, training, name, erasure)

For the maintainer. Contributions arrive by e-mail
([collection by e-mail](contribution-protocol.md#collection-by-e-mail)) and
are filed with `inkinbox` ([ingest.md](ingest.md#consent-register-and-writers-requests)).
This page lists the operator steps only; what the writer is told is in the
participant notice, reviewed separately.

## At intake

1. File the ZIP with the sender's address, the date received, the subject
   and the version of the participant notice in force, currently `1.0`:
   `inkinbox ingest --from … --received … --subject … --notice 1.0`.
   The register keeps a notice version only when it is given. The upload
   page has sender fields but no notice field: after filing a ZIP from the
   page, set the version by hand (step 4).
2. Check that the report says the sender was recorded, then delete the
   e-mail.
3. A ZIP filed earlier without any register entry:
   `inkinbox consent add <SHA-256 of the ZIP> --from … --received … --subject … --notice 1.0`.
4. An entry that exists without a notice version: `consent add` refuses a
   ZIP that already has an entry, so edit the register by hand, as in
   [editing the register by hand](#editing-the-register-by-hand): add
   `"notice": "1.0"` to that entry.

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
   | Correct or remove my name | by hand, see [a name to correct or remove](#a-name-to-correct-or-remove) |

   - `export` writes a new folder, mode 700: the ZIPs as received,
     `access.json` and `samples.tsv`. Send it to the requesting address
     only, then delete the folder. `list` and `access.json` include each
     capture's writer profile when it has one (ADR 0042); `erase` removes
     it with the captures.
   - `restrict` and `erase` print what they would do; run them again with
     `--confirm`.
   - `erase` exits with status 3 when it finds copies it did not make
     (for example a kit's work folder): delete them, then run it again
     until it reports the entry reduced.

3. **Work through the checklist** that `restrict` or `erase` prints:
   mailbox (inbox, archive, trash), training runs and frozen manifests,
   copies on the compute machine (the private root has no backup, so the
   checklist's backup line needs no action),
   credits file, publications.

4. **Reply** to the writer to confirm what was done, from the collection
   address. Delete the request e-mail once the case is closed.

## A name to correct or remove

`inkinbox` has no command for this. The credit name chosen at export can
be in these places:

- the register entry, `choices.name` (with `choices.credit` `named`);
- the `CONSENT.md` note next to each capture filed from the ZIP;
- the ZIP as received: its manifest's `contributor` object keeps the name
  as sent. The ZIP is never modified (its SHA-256 identifies it), never
  published and leaves only in an `export` to the writer;
- copies made by `export` (deleted after sending);
- the published credits file, if a version was published since.

Steps:

1. `inkinbox request ADDRESS list` to find the entries (`r-…`).
2. Edit the register by hand (below): set `choices.name` to the corrected
   name, or, to remove it, delete `choices.name` and set
   `choices.credit` to `anonymous`.
3. Correct or remove the name in each capture's `CONSENT.md`.
4. Apply it to the next version of the credits file; earlier published
   versions are not recalled.
5. If the writer wants the name gone from the ZIP as well, the only way is
   to erase the contribution (`erase`); say so in the reply.
6. Reply to confirm.

## Editing the register by hand

`/consent/register.json` is JSON: `version` and a list
of `entries`, each found by its `id`. Stop the service first
(`systemctl --user stop inkinbox`) so nothing writes meanwhile, copy the
file aside, edit only the fields named in this runbook, keep the file mode
600, check that `inkinbox request ADDRESS list` still reads it, then
delete the copy and start the service again. Unknown fields are refused
when the register is read.

## Yearly review

Once a year, and before each training run that uses volunteer ink. The
tool has no command that lists entries past their term: the review is
manual.

1. **Contributions past their term.** For each writer, find the date of
   their last contribution: the latest `received` among the entries with
   the same `sender` in `register.json`. Where it is more than 3 years
   old, run `inkinbox request ADDRESS erase --reason expiry`, check, then
   `--confirm`, and work through its checklist. Erase earlier any
   contribution no longer needed.
2. **Reduced proofs past 5 years.** Entries reduced after an erasure have
   an `erasure` object and no `sender`. Where the end of processing for
   that writer (the erasure date) is more than 5 years old, delete the
   entry by hand ([editing the register by hand](#editing-the-register-by-hand)).
   `inkinbox` never deletes reduced entries itself.
3. **Temporary training copies.** Check that no copy of volunteer ink is
   left on the compute machine or in kit work directories outside the
   private root (these are out of reach of `erase`). Delete any you find.
4. **Quarantine.** Decide on every export left in `ingest/quarantine/`
   for more than 30 days: file it or erase it.
5. **Notice versions.** Check that entries recorded since the last review
   carry a notice version (step 4 of [at intake](#at-intake)).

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
