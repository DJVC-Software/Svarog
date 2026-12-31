//! Couleur d'un calque : quatre canaux de huit bits, écrite `#rrggbbaa`.
//!
//! La forme textuelle est celle des feuilles de style, et `drawtext` la lit
//! à un préfixe près (`0xRRGGBBAA`) : l'agent l'écrit sans table de
//! conversion. L'opacité s'écrit toujours, même pleine, pour qu'une couleur
//! n'ait qu'une seule forme.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::error::{Error, ParseError};

/// Couleur RVB et opacité, huit bits par canal.
///
/// `Display` donne `#rrggbbaa` en minuscules ; `FromStr` accepte les deux
/// casses et rien d'autre que huit chiffres hexadécimaux derrière `#`.
/// Sérialisée sous cette même forme, par les mêmes deux conversions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema), schemars(extend("pattern" = r"^#[0-9a-fA-F]{8}$")))]
pub struct Rgba {
    /// Rouge.
    pub r: u8,
    /// Vert.
    pub g: u8,
    /// Bleu.
    pub b: u8,
    /// Opacité : `0` transparent, `255` opaque.
    pub a: u8,
}

impl fmt::Display for Rgba {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "#{:02x}{:02x}{:02x}{:02x}",
            self.r, self.g, self.b, self.a
        )
    }
}

impl FromStr for Rgba {
    type Err = Error;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let invalid = || {
            Error::Parse(ParseError::InvalidColor {
                text: text.to_owned(),
            })
        };
        let digits = text.strip_prefix('#').ok_or_else(invalid)?;
        // Huit chiffres hexadécimaux, ni plus ni moins : `from_str_radix` seul
        // accepterait un `+` en tête, et découper un texte non ASCII en deux
        // octets ne tomberait pas sur des caractères.
        if digits.len() != 8 || !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(invalid());
        }
        let packed = u32::from_str_radix(digits, 16).map_err(|_| invalid())?;
        let [r, g, b, a] = packed.to_be_bytes();
        Ok(Self { r, g, b, a })
    }
}

impl From<Rgba> for String {
    fn from(color: Rgba) -> Self {
        color.to_string()
    }
}

impl TryFrom<String> for Rgba {
    type Error = Error;

    fn try_from(text: String) -> Result<Self, Error> {
        text.parse()
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    const ORANGE: Rgba = Rgba {
        r: 0xff,
        g: 0x80,
        b: 0x00,
        a: 0xcc,
    };

    #[test]
    fn display_is_a_hash_and_eight_lowercase_hex_digits() {
        assert_eq!(ORANGE.to_string(), "#ff8000cc");
        let black = Rgba {
            r: 0,
            g: 0,
            b: 0,
            a: 0,
        };
        assert_eq!(
            black.to_string(),
            "#00000000",
            "chaque canal sur deux chiffres"
        );
    }

    #[test]
    fn parse_accepts_both_cases_and_returns_to_display() -> TestResult {
        assert_eq!("#ff8000cc".parse::<Rgba>()?, ORANGE);
        assert_eq!("#FF8000CC".parse::<Rgba>()?, ORANGE);
        assert_eq!(ORANGE.to_string().parse::<Rgba>()?, ORANGE);
        Ok(())
    }

    #[test]
    fn parse_refuses_anything_but_a_hash_and_eight_hex_digits() {
        for text in [
            "ff8000cc",
            "#ff8000",
            "#ff8000cc0",
            "#gg8000cc",
            "#+f8000cc",
            "#ff00é0f",
            "",
        ] {
            assert_eq!(
                text.parse::<Rgba>(),
                Err(Error::Parse(ParseError::InvalidColor {
                    text: text.to_owned()
                })),
                "{text:?}"
            );
        }
        assert_eq!(
            "#ff8000".parse::<Rgba>().map_err(|error| error.to_string()),
            Err("« #ff8000 » n'est pas une couleur #rrggbbaa".to_owned())
        );
    }

    #[test]
    fn json_is_the_text_form_and_round_trips() -> TestResult {
        let json = serde_json::to_string(&ORANGE)?;
        assert_eq!(json, "\"#ff8000cc\"");
        assert_eq!(serde_json::from_str::<Rgba>(&json)?, ORANGE);
        Ok(())
    }

    #[test]
    fn json_refuses_an_invalid_colour_with_the_domain_message() {
        let refused = serde_json::from_str::<Rgba>("\"#ff8000\"");
        assert_eq!(
            refused.map_err(|error| error.to_string()),
            Err("« #ff8000 » n'est pas une couleur #rrggbbaa".to_owned())
        );
        assert!(
            serde_json::from_str::<Rgba>("16744448").is_err(),
            "pas un entier"
        );
    }
}
