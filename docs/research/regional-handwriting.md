# Regional differences in handwriting that matter for recognition

Short note behind [ADR 0042](../adr/0042-writer-profile.md): why the writer
profile asks where and in which language a person learned to write, and
which hand they write with. Sources were read on 2026-12-20; anything not
found in a source is marked **unverified**.

## Text: what school teaches first

- **France** teaches a joined cursive hand as the school norm: proposed in
  the last year of pre-school, taught systematically in the first primary
  year, capitals in the second ([Éduscol, cycle 2, 2018][fr-c2], pp. 1–2).
- **England** forms letters separately first, then joins: joined
  handwriting "as soon as they can form letters securely", and "throughout
  their independent writing" by Years 3–4 ([DfE 2014][en-nc]).
- **United States**: the Common Core grade 1 standard asks to "print all
  upper- and lowercase letters" and does not mention cursive
  ([CCSS L.1.1a][ccss]). State laws were not checked.
- **Germany** depends on the Land. Bavaria starts with print, then one of
  two state-approved joined scripts ([LehrplanPLUS][by]). Other Länder
  require a different joined script or print only (secondary source only:
  [de.wikipedia "Ausgangsschrift"][de-wp]).
- Print-style and cursive-style training data transfer badly: systems
  trained on a mostly printed online set "perform significantly worse" on
  predominantly cursive sets ([Carbune et al. 2020][carbune], §5).

So the same letters arrive as separate print shapes or as joined cursive
depending on the country of schooling, and a test set from one country
does not measure the other.

## Digits and maths

- **Digit shapes.** The French school model draws a 1 with a rising lead-in
  stroke, a crossed 7 and an open 4 ([DGESCO 2013][fr-model], pp. 20–21,
  read from the figure). Models trained on US digit sets reach at best
  58.8 % on Swedish handwritten digits ([ARDIS 2019][ardis], abstract;
  historical scans, so era also plays a part). A straight or curved tail
  on 9, a crossed z and a slashed 0 as national norms: **unverified**.
- **Decimal sign.** Both the point and the comma are official; digit
  groups are separated by spaces only ([CGPM 2003, resolution 10][cgpm]).
  ISO 80000-2 itself writes "3,141 592" ([ISO 80000-2:2019][iso2] sample,
  clause 4); the United States recommends the point ([NIST SP 811][nist],
  10.5.2). A reference written "0,5" and a reading "0.5" differ only by
  convention, which the label rules must state.
- **Multiplication.** NIST prefers × between numbers, not a centred dot
  ([NIST SP 811][nist], 10.5.4). A national school preference for the dot:
  **unverified**.
- **Division and ÷.** ÷ means division in most places, but also a range
  (attested for Russian, Polish, Italian) or a minus sign (Scandinavia)
  ([Unicode 10.0][unicode], ch. 6, "Obelus"). Whether ISO 80000-2 advises
  against ÷: **unverified** (beyond the free sample).
- **Intervals.** ISO gives (a, b) and notes that ]a, b[ "is also used"
  ([ISO 80000-2:2019][iso2], table 3). That ]a, b[ is the French school
  form: **unverified** in an official text.
- **Inequalities.** ISO writes ≤; the French upper-secondary programme
  writes ⩽ and ⩾ ([programme de seconde 2019][fr-2nde]).
- **Function names.** tg and ctg as alternatives to tan and cot appear in a
  secondary source only; ISO's rows on tg, sh, ch, lg: **unverified**.

## Handedness

- Right-handers cross t from left to right in 98–100 % of cases;
  left-handers vary, and a share of right-to-left crossings above 36 %
  identified left-handed writing correctly in every flagged case
  ([Šunjić et al. 2024][tcross]). Stroke direction is part of online ink,
  so this shows up in the trace even when the shape looks the same.
- A model trained on right-handed writers only dropped from 90.3 % to
  49.9 % letter accuracy on left-handed writers, and was over-confident
  on them ([Klaß et al. 2022][klass], table 2; sensor pen, not x/y ink).
- Some writers hold a hooked hand above the line ([Levy & Reid 1976][levy]);
  school guidance treats left-handers separately ([DfE 2014][en-nc], Year 1;
  [DGESCO 2013][fr-model], p. 6).

## Language

French adds accented classes that English lacks, and accents remain a
main error source on French handwriting ([Swaileh et al. 2018][swaileh];
[Stuner et al. 2017][stuner]). The language in which a person learned to
write also fixes their first school model, which the questions above
cannot recover from the prompt language.

## What this means for the questions

- Country of schooling, not nationality or residence: the curricula above
  are national or regional and act at primary school.
- Language learned in, separately: the same country teaches in several
  languages, and the language sets accents and letter habits.
- Hand: a published accuracy gap and a visible stroke-direction effect.
- Finer grain (region, school model name) is not asked: groups would stay
  below 5 writers, and the sources do not show a gain at that grain for
  digital ink. Precedent: a public online dataset already records each
  writer's native language ([IAM-OnDB][iamondb]); InkCommons asks about
  schooling instead.

No study found compares modern online-ink recognisers by writer country
or school model directly: **unverified**, and a reason to measure it.

[fr-c2]: https://eduscol.education.gouv.fr/sites/default/files/document/1-ra16c2fra3apprentissage635606pdf-74985.pdf
[en-nc]: https://www.gov.uk/government/publications/national-curriculum-in-england-english-programmes-of-study/national-curriculum-in-england-english-programmes-of-study
[ccss]: https://www.thecorestandards.org/ELA-Literacy/L/1/
[by]: https://www.lehrplanplus.bayern.de/fachprofil/grundschule/deutsch
[de-wp]: https://de.wikipedia.org/wiki/Ausgangsschrift
[carbune]: https://arxiv.org/abs/1902.10525
[fr-model]: https://eduscol.education.fr/document/15805/download
[ardis]: https://doi.org/10.1007/s00521-019-04163-3
[cgpm]: https://www.bipm.org/en/committees/cg/cgpm/22-2003/resolution-10
[iso2]: https://cdn.standards.iteh.ai/samples/23602/89e2d877cbab4426bd935f12ac4d8bf9/ISO-80000-2-2019.pdf
[nist]: https://www.nist.gov/pml/special-publication-811/nist-guide-si-chapter-10-more-printing-and-using-symbols-and-numbers
[unicode]: https://www.unicode.org/versions/Unicode10.0.0/ch06.pdf
[fr-2nde]: https://www.snes.edu/IMG/pdf/maths_annexe_2egt_bo.pdf
[tcross]: https://doi.org/10.1111/1556-4029.15591
[klass]: https://arxiv.org/abs/2206.08640
[levy]: https://doi.org/10.1126/science.968487
[swaileh]: https://arxiv.org/abs/1808.09183
[stuner]: https://arxiv.org/abs/1612.07528
[iamondb]: https://fki.tic.heia-fr.ch/databases/iam-on-line-handwriting-database
