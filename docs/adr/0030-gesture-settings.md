# 0030 · Writer and mark settings for the school gesture

- Status: accepted (2026-12-24, maintainer decision)
- Date: 2026-12-18
- Task: [M5.3f · #150](https://github.com/InkCommons/inkcommons-recognition/issues/150)

## Context

The [school replay](../spec/school-replay.md) shows one way to write a
line for each hand preset. Teachers asked for the choices they actually
teach: when to add the dots, t bars and accents, and how a left-handed
child writes. The pinned Cursive revision already offers a `MarkSchedule`
and a `Writer` with handedness, hand position, t bar direction and desk
angles. [ADR 0014](0014-gesture-comparison.md) already noted that
legitimate variants include different crossbar directions. The report
still flagged every reversed bar.

## Decision

Add optional `marks` and `writer` settings to the replay and to every
comparison function. Omitted fields take the hand preset's defaults, set by the maintainer to
follow current guidance. The [defaults note](../research/gesture-settings-defaults.md)
gives them with their sources:

- The current school models `ecole`, `eduscol-2013-a` and `eduscol-2013-b`
  add dots, t bars and accents after the word (Éduscol 2020, 2025). The
  historical and other hands keep Cursive's next-lift timing. Only the
  replay and report pass this schedule. Cursive and the training corpora
  are unchanged.
- Both hands cross the t from left to right, since the 2025 guidance
  calls the gesture identical for both. `right-to-left` is an explicit
  option. Our `auto` therefore never reverses the bar by hand, unlike
  Cursive's `Crossbar::Auto`.

Without settings, every preset except the two 2013 models is
byte-identical to the previous output.

The report generates its model with the same settings and records the
resolved values. This makes it [version 3](../spec/gesture-report.md). It
does not treat legitimate choices as errors:

- Mark timing changes the order of letters across the line, never within
  one. The per-letter comparison is unchanged and needs no exception.
- Under the default `auto` crossbar either direction of a lowercase t bar
  is accepted, so a left-hander's bar from the right is not an error. The
  match still records `reversed`. An explicit direction restores the
  finding. This separates the displayed direction from strictness
  without another setting.

When a request sets any field, the replay's InkML records the resolved
settings in a plain `inkcommons-gesture-settings` annotation. Profile v1
leaves other annotation types to their producers, so the profile does
not change. After an immediate mark the replay attributes Cursive's
landing sample to the next letter. This avoids a one-sample stroke on the
marked letter. Presets never schedule immediate marks.

## Consequences

Hosts can offer settings without a new engine release. Rust callers pass
a `Settings` value to `replay`, `compare`, `compare_candidate` and
`compare_text`. Report consumers must accept version 3 and its `settings`
key. The recognition result and InkML profile stay at v1.

The 2013 replays change: words with internal lifts now get their marks
at the end. Sources are silent on the t bar for left-handers and on the
historical models' timing. These defaults are InkCommons choices and the
note marks them as such.
