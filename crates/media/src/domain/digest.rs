//! Un condensé BLAKE3 de 32 octets, écrit en 64 chiffres hexadécimaux.
//!
//! Le type ne sait pas hacher : il porte le résultat et sa forme écrite,
//! pour que `blake3` reste un détail de `fingerprint.rs` et n'apparaisse
//! dans aucune signature publique. Sérialisé, c'est la chaîne hexadécimale,
//! par `derive` avec `#[serde(try_from, into)]` (docs/INGENIERIE.md § 2.2),
//! et une seule écriture est admise, celle que `Display` produit : les
//! minuscules. `AF13…` n'est pas la même chaîne dans un fichier de projet.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

const BYTES: usize = 32;

/// Condensé BLAKE3 d'une suite d'octets.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema), schemars(extend("pattern" = r"^[0-9a-f]{64}$")))]
pub struct Digest([u8; BYTES]);

/// Un texte qui n'est pas 64 chiffres hexadécimaux minuscules.
#[derive(Debug, thiserror::Error)]
#[error("condensé « {text} » : 64 chiffres hexadécimaux minuscules attendus")]
pub struct InvalidDigest {
    /// Texte refusé, tel que reçu.
    pub text: String,
}

impl From<blake3::Hash> for Digest {
    fn from(hash: blake3::Hash) -> Self {
        Self(hash.into())
    }
}

impl AsRef<[u8]> for Digest {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

impl fmt::Display for Digest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for byte in self.0 {
            write!(f, "{byte:02x}")?;
        }
        Ok(())
    }
}

impl fmt::Debug for Digest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

impl FromStr for Digest {
    type Err = InvalidDigest;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let invalid = || InvalidDigest {
            text: text.to_owned(),
        };
        if text.len() != 2 * BYTES {
            return Err(invalid());
        }
        let mut bytes = [0; BYTES];
        for (byte, pair) in bytes.iter_mut().zip(text.as_bytes().chunks(2)) {
            let &[high, low] = pair else {
                return Err(invalid());
            };
            let (high, low) = (
                nibble(high).ok_or_else(invalid)?,
                nibble(low).ok_or_else(invalid)?,
            );
            *byte = (high << 4) | low;
        }
        Ok(Self(bytes))
    }
}

/// Valeur d'un chiffre hexadécimal minuscule ; `None` pour tout autre octet.
const fn nibble(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        _ => None,
    }
}

impl TryFrom<String> for Digest {
    type Error = InvalidDigest;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        text.parse()
    }
}

impl From<Digest> for String {
    fn from(digest: Digest) -> Self {
        digest.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Vecteur de test publié par BLAKE3 : le condensé de l'entrée vide.
    const EMPTY: &str = "af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262";

    #[test]
    fn displays_as_sixty_four_lowercase_hex_digits() -> Result<(), InvalidDigest> {
        let digest = Digest::from(blake3::hash(b""));
        assert_eq!(digest.to_string(), EMPTY);
        assert_eq!(format!("{digest:?}"), EMPTY);
        assert_eq!(EMPTY.parse::<Digest>()?, digest);
        Ok(())
    }

    #[test]
    fn refuses_uppercase_odd_length_and_foreign_characters() {
        for text in [
            EMPTY.to_uppercase(),
            EMPTY[..63].to_owned(),
            format!("{EMPTY}0"),
            EMPTY.replace('a', "g"),
            String::new(),
        ] {
            let refused = text.parse::<Digest>();
            assert!(
                matches!(&refused, Err(InvalidDigest { text: refused }) if *refused == text),
                "{text:?} : {refused:?}"
            );
        }
    }

    #[test]
    fn serializes_as_the_hex_string_and_back() -> Result<(), Box<dyn std::error::Error>> {
        let digest: Digest = EMPTY.parse()?;
        let json = serde_json::to_string(&digest)?;
        assert_eq!(json, format!("\"{EMPTY}\""));
        assert_eq!(serde_json::from_str::<Digest>(&json)?, digest);
        assert!(serde_json::from_str::<Digest>("\"abc\"").is_err());
        Ok(())
    }
}
