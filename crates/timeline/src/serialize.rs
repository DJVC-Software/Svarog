//! Forme sérialisée du temps : `"num/den"`, jamais un flottant (ADR 0003).
//!
//! Un [`Timecode`] s'écrit et se relit dans sa base, telle quelle : un `pts`
//! en 1/48000 revient en 1/48000, pas réduit. Un [`TimeRange`] s'écrit par
//! `start` et `duration` — `end` se recalcule — et se relit par
//! [`TimeRange::new`], qui refuse un intervalle vide : un type construit est
//! un type valide, même construit depuis un fichier.
//!
//! Tout passe par `derive` (docs/INGENIERIE.md § 2.2) : les types portent
//! `#[serde(try_from, into)]` vers les deux formes de ce fichier, et la
//! conversion est un `TryFrom` ordinaire, sans `Serializer` ni
//! `Deserializer`. Les collections triées suivent la même règle vers des
//! listes (`lists`), les pistes et la timeline dans leur propre module
//! (`track/serialize.rs`, `timeline/serialize.rs`).

use std::fmt::Display;
use std::num::NonZeroU32;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::error::{Error, ParseError};
use crate::range::TimeRange;
use crate::timecode::Timecode;

mod lists;

/// `"num/den"` : la forme écrite d'un [`Timecode`], d'un
/// [`Ratio`](crate::Ratio) et d'une [`FrameRate`](crate::FrameRate).
///
/// Une valeur n'a qu'une écriture admise, celle que le domaine produit :
/// `+1/2`, `01/2` et `-0/1` sont refusés, comme [`Rgba`](crate::Rgba)
/// refuse `#+f8000cc`.
#[derive(Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(transparent)]
pub(crate) struct RationalText(String);

impl RationalText {
    /// Écrit `num/den`.
    pub(crate) fn new(num: impl Display, den: impl Display) -> Self {
        Self(format!("{num}/{den}"))
    }

    /// Les deux entiers, ou [`ParseError::InvalidRatio`] si le texte n'est pas
    /// `num/den` dans l'écriture canonique de chaque entier.
    pub(crate) fn split<N: FromStr, D: FromStr>(&self) -> Result<(N, D), Error> {
        let invalid = || {
            Error::Parse(ParseError::InvalidRatio {
                text: self.0.clone(),
            })
        };
        let (num, den) = self.0.split_once('/').ok_or_else(invalid)?;
        Ok((
            canonical(num).ok_or_else(invalid)?,
            canonical(den).ok_or_else(invalid)?,
        ))
    }
}

/// Un entier dans la seule écriture que `Display` produit : `str::parse`
/// seul admettrait `+1`, `01` et `-0`, trois écritures d'une même valeur.
fn canonical<T: FromStr>(text: &str) -> Option<T> {
    let digits = text.strip_prefix('-').unwrap_or(text);
    let written_as_display = match digits.as_bytes() {
        [b'0'] => text == "0",
        [b'1'..=b'9', ..] => true,
        _ => false,
    };
    if !written_as_display {
        return None;
    }
    text.parse().ok()
}

impl From<Timecode> for RationalText {
    fn from(time: Timecode) -> Self {
        Self::new(time.num, time.den)
    }
}

impl TryFrom<RationalText> for Timecode {
    type Error = Error;

    fn try_from(text: RationalText) -> Result<Self, Error> {
        let (num, den) = text.split()?;
        let den = NonZeroU32::new(den).ok_or(Error::ZeroDenominator)?;
        Ok(Self { num, den })
    }
}

/// Ce qui s'écrit d'un [`TimeRange`] : ses deux champs, sous le nom du type.
#[derive(Serialize, Deserialize)]
#[serde(rename = "TimeRange", deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub(crate) struct Bounds {
    start: Timecode,
    duration: Timecode,
}

impl From<TimeRange> for Bounds {
    fn from(range: TimeRange) -> Self {
        Self {
            start: range.start,
            duration: range.duration,
        }
    }
}

impl TryFrom<Bounds> for TimeRange {
    type Error = Error;

    fn try_from(bounds: Bounds) -> Result<Self, Error> {
        Self::new(bounds.start, bounds.duration)
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    /// Message de refus du JSON, ou le JSON lui-même s'il passe.
    pub(super) fn refused<T: for<'de> Deserialize<'de>>(json: &str) -> String {
        match serde_json::from_str::<T>(json) {
            Ok(_) => format!("{json} accepté"),
            Err(error) => error.to_string(),
        }
    }

    #[test]
    fn a_timecode_is_written_as_a_fraction_in_its_own_base() -> TestResult {
        let frame = Timecode::new(1, 30)?.rescale(NonZeroU32::try_from(48_000)?)?;
        let json = serde_json::to_string(&frame)?;
        assert_eq!(json, "\"1600/48000\"", "la base n'est pas réduite");
        let read: Timecode = serde_json::from_str(&json)?;
        assert_eq!((read.num(), read.den().get()), (1_600, 48_000));
        assert_eq!(serde_json::to_string(&Timecode::new(-1, 3)?)?, "\"-1/3\"");
        assert_eq!(
            serde_json::from_str::<Timecode>("\"-1/3\"")?,
            Timecode::new(-1, 3)?
        );
        assert_eq!(serde_json::to_string(&Timecode::new(0, 1)?)?, "\"0/1\"");
        assert_eq!(
            serde_json::from_str::<Timecode>("\"0/1\"")?,
            Timecode::new(0, 1)?
        );
        Ok(())
    }

    #[test]
    fn a_timecode_refuses_a_float_a_bare_integer_and_a_zero_denominator() {
        assert_eq!(
            refused::<Timecode>("\"1.5\""),
            "« 1.5 » n'est pas une fraction num/den"
        );
        assert_eq!(
            refused::<Timecode>("\"1/2/3\""),
            "« 1/2/3 » n'est pas une fraction num/den"
        );
        assert_eq!(refused::<Timecode>("\"1/0\""), "dénominateur nul");
        assert!(
            refused::<Timecode>("1").contains("invalid type"),
            "pas un entier nu"
        );
    }

    #[test]
    fn a_timecode_admits_one_spelling_per_value() {
        for text in [
            "+1/2", "1/+2", "01/2", "1/02", "-0/1", "--1/2", " 1/2", "1/2 ",
        ] {
            assert_eq!(
                refused::<Timecode>(&format!("\"{text}\"")),
                format!("« {text} » n'est pas une fraction num/den")
            );
        }
    }

    #[test]
    fn a_range_is_written_by_start_and_duration_and_round_trips() -> TestResult {
        let range = TimeRange::new(Timecode::new(1, 2)?, Timecode::new(3, 1)?)?;
        let json = serde_json::to_string(&range)?;
        assert_eq!(json, r#"{"start":"1/2","duration":"3/1"}"#);
        assert_eq!(serde_json::from_str::<TimeRange>(&json)?, range);
        Ok(())
    }

    #[test]
    fn a_range_refuses_an_empty_duration_and_an_end_field() {
        assert_eq!(
            refused::<TimeRange>(r#"{"start":"1/2","duration":"0/1"}"#),
            "intervalle vide : durée 0/1 s"
        );
        assert!(
            refused::<TimeRange>(r#"{"start":"1/2","duration":"1/1","end":"3/2"}"#)
                .starts_with("unknown field `end`"),
            "la borne de fin se recalcule, elle ne s'écrit pas"
        );
    }
}
