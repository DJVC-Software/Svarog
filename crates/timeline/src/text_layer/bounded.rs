//! Les deux champs d'un calque qui portent une règle : le texte, borné en
//! caractères et sans caractère de commande, et la position, bornée à
//! l'image.
//!
//! La règle vit dans `TryFrom`, que la désérialisation emprunte
//! (`#[serde(try_from)]`) : un fichier ne la contourne pas. Les deux types
//! restent privés au calque, qui les expose par `content`/`set_content` et
//! `position`/`set_position`.
//!
//! C'est la seule frontière où le NUL du contenu se refuse : plus loin, le
//! caractère n'est plus lisible par personne — il ampute le script de
//! filtres que ffmpeg lit, sans passer par son analyseur (SV-212,
//! [`TextError::ControlChar`]).

use serde::{Deserialize, Serialize};

use crate::error::{Error, TextError};
use crate::ratio::Ratio;
use crate::text_layer::TextLayer;

/// Texte d'un calque, au plus [`TextLayer::MAX_CONTENT_CHARS`] caractères,
/// sans caractère de commande autre que le saut de ligne et la tabulation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema), schemars(inline), schemars(extend("maxLength" = TextLayer::MAX_CONTENT_CHARS)))]
// La règle d'`is_refused` en intervalles : la catégorie `Cc` (U+0000–U+001F,
// U+007F–U+009F) moins la tabulation et le saut de ligne. Écrit à la main, le
// motif peut démentir le domaine : `crates/project/tests/schema/content.rs`
// le juge contre le lecteur sur chaque point de code de U+0000 à U+00FF.
#[cfg_attr(feature = "schema", schemars(extend("pattern" = "^[^\\u0000-\\u0008\\u000B-\\u001F\\u007F-\\u009F]*$")))]
#[serde(try_from = "String", into = "String")]
pub(super) struct Content(String);

impl Content {
    pub(super) fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for Content {
    type Error = Error;

    fn try_from(text: String) -> Result<Self, Error> {
        let len = text.chars().count();
        if len > TextLayer::MAX_CONTENT_CHARS {
            return Err(TextError::TooLong { len }.into());
        }
        // Le rang du caractère, jamais son octet : c'est ce qu'un client
        // compte, et la borne de longueur compte déjà des caractères.
        if let Some((rank, refused)) = text.chars().enumerate().find(|(_, c)| is_refused(*c)) {
            return Err(TextError::ControlChar {
                code: refused as u32,
                index: rank + 1,
            }
            .into());
        }
        Ok(Self(text))
    }
}

/// Un caractère de commande (catégorie Unicode `Cc`) autre que le saut de
/// ligne et la tabulation.
///
/// Ces deux-là sont du texte : le premier est mesuré sans danger dans un
/// `drawtext`, le second est un blanc que l'échappement du graphe protège
/// aux deux niveaux. Les autres ne se dessinent pas, et le NUL emporte la
/// suite du script de filtres avec lui.
fn is_refused(c: char) -> bool {
    c.is_control() && c != '\n' && c != '\t'
}

impl From<Content> for String {
    fn from(content: Content) -> Self {
        content.0
    }
}

/// Position d'un calque dans l'image : chaque coordonnée dans `[0, 1]`.
///
/// Sérialisée comme la paire qu'elle enveloppe : `["1/2", "9/10"]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "(Ratio, Ratio)", into = "(Ratio, Ratio)")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub(super) struct Position((Ratio, Ratio));

impl Position {
    /// Le milieu de l'image.
    pub(super) const CENTER: Self = Self((Ratio::HALF, Ratio::HALF));

    pub(super) const fn get(self) -> (Ratio, Ratio) {
        self.0
    }
}

impl TryFrom<(Ratio, Ratio)> for Position {
    type Error = Error;

    fn try_from((x, y): (Ratio, Ratio)) -> Result<Self, Error> {
        // Jamais négatif par construction de `Ratio` : seul le bord opposé
        // reste à juger.
        if !x.is_at_most_one() || !y.is_at_most_one() {
            return Err(Error::PositionOutOfImage { x, y });
        }
        Ok(Self((x, y)))
    }
}

impl From<Position> for (Ratio, Ratio) {
    fn from(position: Position) -> Self {
        position.0
    }
}
