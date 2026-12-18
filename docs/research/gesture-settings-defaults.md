# Default gesture settings for school replays

Task M5.3f · accessed 2026-12-18 · [school replay](../spec/school-replay.md) ·
[gesture report](../spec/gesture-report.md) · [ADR 0030](../adr/0030-gesture-settings.md)

The model gesture can now vary when the dots, t bars and accents are
written, which hand writes, the direction of the t bar, the hand position
and the desk angles. This note records what official French guidance says
about each choice and which default each hand preset uses. Quotes are
verbatim. Page numbers are those of the PDF, which match the printed folio
for every page cited here. Points that no source settles are marked
**uncertain**.

## Sources

All are national Éduscol publications unless marked otherwise. The
`/document/N/download` links redirect to `eduscol.education.gouv.fr`.

| Key | Document | Issuer, date |
| --- | --- | --- |
| A | [« Le geste d'écriture : principes et points de vigilance »](https://eduscol.education.fr/document/13807/download) | MENJS, July 2020 |
| B | [« Écriture cursive – Principes pour concevoir son enseignement »](https://eduscol.education.fr/document/13804/download) | MENJS, July 2020 |
| C | [« Écriture cursive – Séquence 1 – La boucle – Lettres i, u, t »](https://eduscol.education.fr/document/13840/download) | MENJS, July 2020 |
| D | [« Modèles d'écriture scolaire – Document d'accompagnement »](https://eduscol.education.fr/document/15805/download) | DGESCO, 2013 |
| E | [« L'écriture à l'école maternelle – Les enfants gauchers »](https://eduscol.education.fr/document/13567/download) | MENESR, September 2015 |
| F | [« L'écriture à l'école maternelle »](https://eduscol.education.fr/document/13561/download) | MENESR, September 2015 |
| G | [« Les préalables à l'apprentissage de l'écriture cursive »](https://eduscol.education.fr/document/14377/download) (cycle 2) | MENJ, November 2018 |
| H | [« La mise en œuvre de l'enseignement de l'écriture cursive »](https://eduscol.education.fr/document/14380/download) (cycle 2) | MENJ, November 2018 |
| I | [Livret d'accompagnement de programme, Français CP](https://eduscol.education.fr/document/66051/download) | MEN, 2025 |
| J | [Livret d'accompagnement, langage oral et écrit, « À partir de 4 ans »](https://eduscol.education.fr/document/68989/download) | MEN, 2025 |
| K | [Same series, « À partir de 5 ans »](https://eduscol.education.fr/document/69031/download) | MEN, 2025 |
| L | [« Le langage à l'école maternelle »](https://portail-ressources-education-dsden74.web.ac-grenoble.fr/sites/default/files/archives-peda/maternelle74/IMG/pdf/LangageMaternelle_web_182488.pdf), copy hosted by an académie | MEN / CNDP, 2011 (2006 text) |
| M | Guide « Pour enseigner la lecture et l'écriture au CP », [archived official file](https://web.archive.org/web/20200322093458id_/https://cache.media.eduscol.education.fr/file/Actualites/23/2/Lecture_ecriture_versionWEB_939232.pdf) | MENJ, 2019 edition |
| N | Guide « Pour préparer l'apprentissage de la lecture et de l'écriture à l'école maternelle », [archived official file](https://web.archive.org/web/20201004081313id_/https://cache.media.eduscol.education.fr/file/maternelle/41/4/Guide_phonologie_1172414.pdf) | MENJ, 2019 |

The two guides (M, N) returned HTTP 403 from Éduscol on the access date.
We read the archived copies of the official files.

## When to add dots, t bars and accents

Current national guidance puts them **after the whole word**.

- A, p. 3, among « 4 règles de conduite d'écriture »: « Barre du t, point
  sur le i, signes diacritiques → après l'écriture entière du mot ».
- K, p. 24: « Après l'écriture entière du mot : il est conseillé de faire
  les accents, points, ou barres (sur t, i, j) une fois le mot tracé, pour
  maintenir la fluidité. » The wording is advice (« il est conseillé »).
- I, p. 24: « les barres du t, les points sur les i et les cédilles qui
  sont tracées en fin de mot ». I, p. 25, works through « petit »: write
  the word « sans lever le crayon […] puis d'ajouter les barres des « t »
  et le point du « i » ».
- C, p. 2: « le point sur le i et la barre du t, à placer à la fin de
  l'écriture ».

Older texts say « en fin de lettre », which can be read as right after
the letter: H, p. 4, « les points, les barres et les accents se mettant
en fin de lettre », and L, p. 203. D (2013) is silent in its text. Its
ductus charts on pp. 22 and 31 show isolated letters only, so they cannot
show timing within a word. We follow the newer and more explicit rule
(A, I, K) for every current school model, including the 2013 models A
and B: the guidance concerns school teaching, whatever the letter model. Writing a mark right after its letter remains a legitimate
choice, and the report never flags it (see below).

## Direction of the t bar

- D, p. 22 (Écriture A) and p. 31 (Écriture B): the ductus arrow on the
  t bar points from left to right. There is no accompanying text. This
  comes from a visual reading of the charts at high resolution.
- J, p. 28: « Le geste d'écriture est identique pour les élèves droitiers
  ou gauchers. La différenciation se porte sur l'orientation du support ».
- No source we found recommends a right-to-left bar for left-handers.

**InkCommons choice where sources are silent.** The default `auto`
crosses the t from left to right for both hands, following J and the
ductus of D. Left-handers push the pen (E, p. 3: « doivent « pousser »
leur outil »), and some cross from the right. No source recommends or
forbids this, so `right-to-left` stays an explicit option and the report
accepts either direction unless a direction was chosen. Our `auto`
differs from Cursive's `Crossbar::Auto`, which reverses the bar for a
left hand.

## Left-handed writers

- **Paper tilt to the right, along the forearm.** E, p. 3: « il suffit
  d'incliner la feuille vers la droite dans l'axe du bras afin de faciliter
  la position de la main sous la ligne d'écriture ». G, p. 2: « on
  l'incitera à incliner sa feuille vers la droite (contrairement aux
  droitiers qui l'inclineront vers la gauche) ». A, p. 2: « Gaucher :
  feuille légèrement inclinée à droite ». D, p. 7: « Cette possibilité de
  pouvoir incliner sa feuille est la solution la plus adaptée pour les
  scripteurs gauchers. »
- **Hand below the line, not hooked.** D, p. 7: « il n'y a pas de raison
  pour que l'enfant gaucher ne place pas sa main dans une position correcte
  avec sa main et son poignet en dessous de la ligne d'écriture à l'image
  du droitier. » E, p. 3 warns against « la position fatigante de la main
  en pronation (main placée au-dessus de la ligne d'écriture, poignet
  « cassé ») ». F, p. 17 asks for the same position whether the child is
  « droitier ou gaucher ».
- **Seating.** E, p. 3: « Ne pas le placer à la droite d'un droitier ».
  G, p. 2: « on veillera à ne pas le placer à la droite d'un droitier ».
  N, p. 46: « l'installer à la gauche d'un droitier ».
- **Adaptation is expected.** L, p. 195: « L'important est d'aider l'enfant
  gaucher à trouver le meilleur système de compensation. »

No source gives a tilt angle, a sheet position relative to the body, a
light direction or a grip distance. Seating and lighting do not affect
the replay.

## Right-handed writers

A, p. 2: « Droitier : feuille légèrement inclinée à gauche ». G, p. 5:
« le cahier doit être légèrement incliné vers la gauche pour le droitier,
vers la droite pour le gaucher ». L, p. 189: « modérément penchée à gauche
dans l'axe de l'avant-bras ». No source gives an angle. The 10° in D is
the slant of the letters, not the tilt of the paper.

## Defaults

Omitted settings take these values. All presets except the two 2013
models reproduce their earlier output exactly. Cursive's `paperRotation` and `penAngle` are clockwise
degrees and change only the synthetic pressure and the schematic pen.

| Preset | Accents | i and j dots | t bars | Basis |
| --- | --- | --- | --- | --- |
| `ecole` | word | word | word | A p. 3, I pp. 24–25, K p. 24 |
| `eduscol-2013-a` | word | word | word | D is silent. A, I and K apply to school teaching |
| `eduscol-2013-b` | word | word | word | D is silent. A, I and K apply to school teaching |
| `traditionnelle` | lift | lift | lift | Historical model. Period practice unknown, not researched |
| `anglaise-1900` | lift | lift | lift | Historical model. Period practice unknown, not researched |
| `connected`, `everyday`, `anglaise`, `ronde`, `manuscript` | lift | lift | lift | Not school models. No recommendation applies |

| Writer setting | Right-handed (default) | Left-handed | Basis |
| --- | --- | --- | --- |
| `handedness` | `right` | `left` | Chosen by the user |
| `position` | `below` | `below` | D p. 7, E p. 3, F p. 17 |
| `crossbar` | `auto` (left to right) | `auto` (left to right) | D pp. 22, 31, J p. 28. Right to left is an explicit option, see above |
| `paperRotation` | 0 | 0 | Direction only in A, E, G. **No angle in any source** |
| `penAngle` | 0 | 0 | No source |

`lift` means at the next pen lift. Within a word without lifts it equals
`word`. They differ in Écriture A and `traditionnelle`, which lift before
round letters (a, c, d, g, o, q) and x, and in Écriture B after f, g, j
and y. There a `lift` model adds the waiting marks mid-word. Cursive's own
2013 presets still use `lift`. The replay and report pass `word`
explicitly, so the engine and the synthetic training corpora, which call
Cursive directly, are unchanged. The crossbars of F, Z, Æ and Œ cannot be
rescheduled and keep the next lift in the 2013 models.

The tilt directions translate to a negative `paperRotation` (counter-
clockwise) for right-handers and a positive one for left-handers. The
sources give no magnitude, so the default stays at 0 and a user can set
an angle explicitly.

The i dot includes j. Accents cover every other mark Cursive schedules,
including cedillas and the diaeresis or circumflex on i. The crossbars of
F, Z, Æ and Œ and the first bar of an ornate A always keep the preset's
timing.

## Legitimate variants in the report

The gesture report compares each letter separately, in capture order
within the letter. Writing a mark after its letter, at the next lift or
after the word therefore changes no letter's strokes, and raises no
finding. A test checks this for every hand, every timing and both hands.
Under the default `auto` crossbar a reversed t bar is an accepted
variant, for either hand. Its match keeps `reversed: true` as information
but produces no `strokeDirection` finding. An explicit `left-to-right` or `right-to-left` crossbar makes the
other direction a finding again. The binding rule in D, p. 22 is the
ductus of each letter: « La conformité au ductus doit être respectée. »
The report still flags reversed body strokes and marks drawn before their
letter's body.

## Limits

- The Éduscol videos linked from A were not reviewed.
- Seating, lighting, the position of the copy model and the grip are not
  modelled.
- The defaults reflect French national guidance only. Académie documents
  sometimes differ, for example on where to place the copy model.
