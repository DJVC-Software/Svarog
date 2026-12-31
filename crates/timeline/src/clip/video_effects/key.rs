//! L'incrustation d'un clip (SV-447) : une couleur de fond, verte ou
//! bleue le plus souvent, rendue transparente pour laisser voir les pistes
//! du dessous, comme l'« Ultra Key » de Premiere ou le « Chroma Key » de
//! `CapCut`.
//!
//! **La couleur s'écrit `#rrggbb`** : un fond n'a pas d'opacité, et une
//! seule forme évite deux écritures du même vert. La fenêtre la prend à
//! la pipette sur le moniteur.
//!
//! **Les réglages sont fixes** : un fond de tournage ne change pas au fil
//! du plan, et aucun logiciel courant n'anime sa tolérance.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::clip::pose::level;
use crate::error::{Error, ParseError};
use crate::level::Level;

/// Une couleur sans opacité, huit bits par canal, écrite `#rrggbb`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema), schemars(extend("pattern" = r"^#[0-9a-fA-F]{6}$")))]
pub struct Rgb {
    /// Rouge.
    pub r: u8,
    /// Vert.
    pub g: u8,
    /// Bleu.
    pub b: u8,
}

/// L'incrustation d'un clip.
///
/// ```
/// use svarog_timeline::Key;
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let key: Key = serde_json::from_str(r##"{"color": "#00FF00"}"##)?;
/// assert_eq!(key.color.to_string(), "#00ff00");
/// assert_eq!(key.tolerance.value(), 30);
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Key {
    /// La couleur du fond, rendue transparente.
    pub color: Rgb,
    /// Tolérance, en centièmes : jusqu'où une teinte voisine part avec le
    /// fond ; `30` par défaut.
    #[serde(default = "tolerance")]
    pub tolerance: Level<0, 100>,
    /// Adoucissement, en centièmes : la marge où le fond ne part qu'en
    /// partie, pour des bords sans escalier ; `10` par défaut.
    #[serde(default = "softness")]
    pub softness: Level<0, 100>,
    /// Suppression du débordement, en centièmes : le reflet du fond ôté des
    /// bords du sujet ; `50` par défaut, `0` ne touche à rien.
    #[serde(default = "spill")]
    pub spill: Level<0, 100>,
}

impl Key {
    /// Le fond `color`, les réglages par défaut.
    #[must_use]
    pub const fn of(color: Rgb) -> Self {
        Self {
            color,
            tolerance: tolerance(),
            softness: softness(),
            spill: spill(),
        }
    }
}

/// La tolérance d'une incrustation qui ne la dit pas.
const fn tolerance() -> Level<0, 100> {
    level(30)
}

/// L'adoucissement par défaut.
const fn softness() -> Level<0, 100> {
    level(10)
}

/// La suppression du débordement par défaut.
const fn spill() -> Level<0, 100> {
    level(50)
}

impl fmt::Display for Rgb {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }
}

impl FromStr for Rgb {
    type Err = Error;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let invalid = || {
            Error::Parse(ParseError::InvalidColor {
                text: text.to_owned(),
            })
        };
        let digits = text.strip_prefix('#').ok_or_else(invalid)?;
        // Six chiffres, et rien d'autre : `from_str_radix` seul prendrait
        // un `+` en tête.
        if digits.len() != 6 || !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(invalid());
        }
        let packed = u32::from_str_radix(digits, 16).map_err(|_| invalid())?;
        let [_, r, g, b] = packed.to_be_bytes();
        Ok(Self { r, g, b })
    }
}

impl From<Rgb> for String {
    fn from(color: Rgb) -> Self {
        color.to_string()
    }
}

impl TryFrom<String> for Rgb {
    type Error = Error;

    fn try_from(text: String) -> Result<Self, Error> {
        text.parse()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_color_reads_both_cases_and_writes_lowercase() -> Result<(), Error> {
        let color: Rgb = "#0aFf3C".parse()?;
        assert_eq!((color.r, color.g, color.b), (10, 255, 60));
        assert_eq!(color.to_string(), "#0aff3c");
        Ok(())
    }

    #[test]
    fn a_color_with_alpha_or_without_hash_is_refused() {
        for text in ["#00ff00ff", "00ff00", "#+0ff00", "#00ff0g", "#vert!"] {
            assert!(text.parse::<Rgb>().is_err(), "{text}");
        }
    }

    #[test]
    fn a_key_refuses_an_unknown_member() {
        let read = serde_json::from_str::<Key>(r##"{"color": "#00ff00", "hue": 3}"##);
        assert!(read.is_err());
    }
}
