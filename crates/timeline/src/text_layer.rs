//! Calque texte : un titre ou un carton, posé sur une piste `Text`.
//!
//! Un calque est du texte et un style, pas des pixels : c'est ce qui le rend
//! remplaçable — la localisation substitue `content` et garde le reste.
//! `position` est une fraction de la largeur et de la hauteur de l'image, et
//! `anchor` dit quel point du bloc de texte s'y pose : le calque ne dépend
//! pas de la résolution de rendu. Le calque ne connaît pas sa piste : c'est
//! [`Timeline::add_layer`](crate::Timeline::add_layer) qui l'y accroche.

use serde::{Deserialize, Serialize};

use crate::anchor::Anchor;
use crate::error::Error;
use crate::ids::LayerId;
use crate::range::TimeRange;
use crate::ratio::Ratio;
use crate::text_motion::TextMotion;
use crate::text_style::TextStyle;

use self::bounded::{Content, Position};

mod bounded;

/// Calque texte d'une piste [`TrackKind::Text`](crate::TrackKind::Text).
///
/// Tout est public sauf les deux champs qui portent une règle : `content`,
/// borné à [`TextLayer::MAX_CONTENT_CHARS`] caractères, et `position`, dans
/// l'image. Le constructeur, [`TextLayer::set_content`],
/// [`TextLayer::set_position`] et la désérialisation appliquent les mêmes
/// règles.
///
/// ```
/// use svarog_timeline::{
///     Align, Anchor, Error, IdGen, LayerId, Outline, Ratio, Rgba, TextLayer, TextStyle, TimeRange,
///     Timecode,
/// };
///
/// # fn main() -> Result<(), Error> {
/// let mut ids = IdGen::new();
/// // Blanc contouré de noir, sans fond.
/// let style = TextStyle {
///     font_family: "DejaVu Sans".to_owned(),
///     size_px: 48,
///     color: Rgba { r: 255, g: 255, b: 255, a: 255 },
///     outline: Some(Outline { color: Rgba { r: 0, g: 0, b: 0, a: 255 }, width_px: 2 }),
///     background: None,
///     align: Align::Center,
///     finish: svarog_timeline::Finish::default(),
/// };
/// let id: LayerId = ids.fresh()?;
/// let visible = TimeRange::new(Timecode::new(2, 1)?, Timecode::new(3, 1)?)?;
/// let mut lower_third = TextLayer::new(id, visible, "Tiers inférieur", style)?;
/// // Centré par défaut ; un tiers inférieur s'ancre par le bas, aux 9/10 de
/// // la hauteur.
/// assert_eq!(lower_third.position(), (Ratio::HALF, Ratio::HALF));
/// lower_third.anchor = Anchor::BottomCenter;
/// lower_third.set_position(Ratio::HALF, Ratio::new(9, 10)?)?;
/// // Hors de l'image : refus, la position d'avant reste.
/// assert!(lower_third.set_position(Ratio::HALF, Ratio::new(3, 2)?).is_err());
/// assert_eq!(lower_third.position().1, Ratio::new(9, 10)?);
/// // La localisation remplace le texte et garde le reste.
/// lower_third.set_content("Lower third")?;
/// assert_eq!(lower_third.content(), "Lower third");
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct TextLayer {
    /// Identifiant sous lequel le calque est retiré ou modifié.
    pub id: LayerId,
    /// Intervalle de la timeline pendant lequel le calque est visible.
    pub range: TimeRange,
    // Privé : la seule écriture passe par `Content::try_from`, y compris
    // depuis un fichier (`bounded.rs`).
    content: Content,
    /// Police, corps, couleurs, alignement.
    pub style: TextStyle,
    /// Point du bloc de texte posé sur la position.
    pub anchor: Anchor,
    // Privé : la seule écriture passe par `Position::try_from`, y compris
    // depuis un fichier.
    position: Position,
    /// Entrée et sortie animées (SV-427) ; tues au fichier sans geste, et
    /// un projet d'avant se relit immobile.
    #[serde(default, skip_serializing_if = "TextMotion::is_still")]
    pub motion: TextMotion,
}

impl TextLayer {
    /// Longueur maximale de `content`, en caractères : un titre ou un carton,
    /// pas un document.
    pub const MAX_CONTENT_CHARS: usize = 2_000;

    /// Calque centré dans l'image : `anchor` et la position se règlent
    /// ensuite.
    ///
    /// # Errors
    ///
    /// [`TextError::TooLong`](crate::TextError::TooLong) au-delà de
    /// [`TextLayer::MAX_CONTENT_CHARS`] caractères,
    /// [`TextError::ControlChar`](crate::TextError::ControlChar) sur un
    /// caractère de commande autre que `\n` et `\t`.
    pub fn new(
        id: LayerId,
        range: TimeRange,
        content: impl Into<String>,
        style: TextStyle,
    ) -> Result<Self, Error> {
        Ok(Self {
            id,
            range,
            content: Content::try_from(content.into())?,
            style,
            anchor: Anchor::Center,
            position: Position::CENTER,
            motion: TextMotion::default(),
        })
    }

    /// Texte affiché.
    #[must_use]
    pub fn content(&self) -> &str {
        self.content.as_str()
    }

    /// Remplace le texte ; sur refus, l'ancien reste.
    ///
    /// # Errors
    ///
    /// [`TextError::TooLong`](crate::TextError::TooLong) au-delà de
    /// [`TextLayer::MAX_CONTENT_CHARS`] caractères,
    /// [`TextError::ControlChar`](crate::TextError::ControlChar) sur un
    /// caractère de commande autre que `\n` et `\t`.
    pub fn set_content(&mut self, content: impl Into<String>) -> Result<(), Error> {
        self.content = Content::try_from(content.into())?;
        Ok(())
    }

    /// Point de l'image où `anchor` se pose, en fraction de la largeur puis
    /// de la hauteur.
    #[must_use]
    pub const fn position(&self) -> (Ratio, Ratio) {
        self.position.get()
    }

    /// Déplace le calque ; sur refus, l'ancienne position reste.
    ///
    /// # Errors
    ///
    /// [`Error::PositionOutOfImage`] si `x` ou `y` dépasse `1`.
    pub fn set_position(&mut self, x: Ratio, y: Ratio) -> Result<(), Error> {
        self.position = Position::try_from((x, y))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
