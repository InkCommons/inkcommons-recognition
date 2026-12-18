//! Optional writer and mark settings shared by the replay and the report.
//! Omitted fields take the hand preset's defaults. See
//! docs/research/gesture-settings-defaults.md for the recommendations.
use inkcommons_cursive::{
    Crossbar, FrenchHand, HandPosition, Handedness, MarkSchedule, MarkTiming, Writer,
};
use std::fmt::Write as _;

/// When to return to a letter for its dot, bar or accent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Deserialize, serde::Serialize),
    serde(rename_all = "kebab-case")
)]
pub enum Timing {
    /// Right after the letter's body.
    Letter,
    /// At the next pen lift.
    Lift,
    /// After the whole word.
    Word,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Deserialize, serde::Serialize),
    serde(rename_all = "kebab-case")
)]
pub enum Side {
    Right,
    Left,
}

/// Schematic hand position relative to the line, for the animated pen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Deserialize, serde::Serialize),
    serde(rename_all = "kebab-case")
)]
pub enum Position {
    Below,
    Beside,
    Above,
}

/// Direction of the t bar. `Auto` follows the recommended ductus, left to
/// right for both hands, and the report accepts either direction. An
/// explicit direction is drawn as chosen and the report flags the other.
/// Unlike Cursive's `Crossbar::Auto`, it never reverses the bar by hand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Deserialize, serde::Serialize),
    serde(rename_all = "kebab-case")
)]
pub enum Bar {
    Auto,
    LeftToRight,
    RightToLeft,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Deserialize, serde::Serialize),
    serde(default, deny_unknown_fields, rename_all = "camelCase")
)]
pub struct Marks {
    pub accents: Option<Timing>,
    pub dots: Option<Timing>,
    pub t_bars: Option<Timing>,
}

/// Both angles are clockwise degrees, as in Cursive's `Writer`. They
/// change only pressure and the schematic pen, never X, Y or timing.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Deserialize, serde::Serialize),
    serde(default, deny_unknown_fields, rename_all = "camelCase")
)]
pub struct WriterSettings {
    pub handedness: Option<Side>,
    pub position: Option<Position>,
    pub crossbar: Option<Bar>,
    pub paper_rotation: Option<f64>,
    pub pen_angle: Option<f64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Deserialize, serde::Serialize),
    serde(default, deny_unknown_fields, rename_all = "camelCase")
)]
pub struct Settings {
    pub marks: Marks,
    pub writer: WriterSettings,
}

impl Timing {
    fn name(self) -> &'static str {
        match self {
            Self::Letter => "letter",
            Self::Lift => "lift",
            Self::Word => "word",
        }
    }

    fn cursive(self) -> MarkTiming {
        match self {
            Self::Letter => MarkTiming::Letter,
            Self::Lift => MarkTiming::Lift,
            Self::Word => MarkTiming::Word,
        }
    }
}

impl Settings {
    /// True when no field is set. The replay then records no settings.
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// Fill every omitted field with the preset's default, following
    /// docs/research/gesture-settings-defaults.md. Current school models
    /// (`ecole`, `eduscol-2013-a`, `eduscol-2013-b`) add marks after the
    /// word, as Éduscol 2020 and 2025 recommend. The historical and other
    /// hands keep Cursive's next-lift timing. Both hands write with the
    /// hand below the line and cross the t from left to right.
    pub fn resolve(&self, hand: FrenchHand) -> Self {
        let inherited = match hand {
            FrenchHand::Ecole | FrenchHand::Eduscol2013A | FrenchHand::Eduscol2013B => Timing::Word,
            _ => Timing::Lift,
        };
        let m = self.marks;
        let w = self.writer;
        Self {
            marks: Marks {
                accents: Some(m.accents.unwrap_or(inherited)),
                dots: Some(m.dots.unwrap_or(inherited)),
                t_bars: Some(m.t_bars.unwrap_or(inherited)),
            },
            writer: WriterSettings {
                handedness: Some(w.handedness.unwrap_or(Side::Right)),
                position: Some(w.position.unwrap_or(Position::Below)),
                crossbar: Some(w.crossbar.unwrap_or(Bar::Auto)),
                paper_rotation: Some(w.paper_rotation.unwrap_or(0.)),
                pen_angle: Some(w.pen_angle.unwrap_or(0.)),
            },
        }
    }

    /// Explicit timing for every category. Where it equals Cursive's own
    /// preset timing the output is unchanged. The crossbars of F, Z, Æ and
    /// Œ and the first bar of an ornate A always keep Cursive's preset
    /// timing (the next lift for the 2013 models).
    pub(crate) fn schedule(&self, hand: FrenchHand) -> MarkSchedule {
        let m = self.resolve(hand).marks;
        MarkSchedule {
            accents: m.accents.map(Timing::cursive),
            dots: m.dots.map(Timing::cursive),
            t_bars: m.t_bars.map(Timing::cursive),
        }
    }

    pub(crate) fn writer(&self) -> Writer {
        let w = self.writer;
        let mut writer = Writer::default();
        if let Some(side) = w.handedness {
            writer.handedness = match side {
                Side::Right => Handedness::Right,
                Side::Left => Handedness::Left,
            };
        }
        if let Some(position) = w.position {
            writer.position = match position {
                Position::Below => HandPosition::Below,
                Position::Beside => HandPosition::Beside,
                Position::Above => HandPosition::Above,
            };
        }
        // Cursive's own Auto would reverse the bar for a left hand.
        writer.crossbar = Crossbar::LeftToRight;
        if let Some(bar) = w.crossbar {
            writer.crossbar = match bar {
                Bar::Auto => Crossbar::LeftToRight,
                Bar::LeftToRight => Crossbar::LeftToRight,
                Bar::RightToLeft => Crossbar::RightToLeft,
            };
        }
        writer.paper_rotation = w.paper_rotation.unwrap_or(writer.paper_rotation);
        writer.pen_angle = w.pen_angle.unwrap_or(writer.pen_angle);
        writer
    }

    /// Whether the report accepts either direction of a lowercase t bar.
    pub(crate) fn either_t_bar(&self) -> bool {
        matches!(self.writer.crossbar, None | Some(Bar::Auto))
    }

    /// Canonical JSON of the resolved settings, for InkML and manifests.
    pub fn resolved_json(&self, hand: FrenchHand) -> String {
        let r = self.resolve(hand);
        let (m, w) = (r.marks, r.writer);
        let name = |t: Option<Timing>| t.map_or("null", Timing::name);
        let mut out = String::new();
        write!(
            out,
            r#"{{"marks":{{"accents":"{}","dots":"{}","tBars":"{}"}},"writer":{{"handedness":"{}","position":"{}","crossbar":"{}","paperRotation":{},"penAngle":{}}}}}"#,
            name(m.accents),
            name(m.dots),
            name(m.t_bars),
            match w.handedness {
                Some(Side::Left) => "left",
                _ => "right",
            },
            match w.position {
                Some(Position::Beside) => "beside",
                Some(Position::Above) => "above",
                _ => "below",
            },
            match w.crossbar {
                Some(Bar::LeftToRight) => "left-to-right",
                Some(Bar::RightToLeft) => "right-to-left",
                _ => "auto",
            },
            number(w.paper_rotation.unwrap_or(0.)),
            number(w.pen_angle.unwrap_or(0.)),
        )
        .unwrap();
        out
    }
}

// Debug keeps a fraction (0.0), like serde_json. Non-finite angles never
// reach here because Cursive rejects them first.
fn number(v: f64) -> String {
    if v.is_finite() {
        format!("{v:?}")
    } else {
        "null".into()
    }
}
