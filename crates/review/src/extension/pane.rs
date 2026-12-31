//! La section `[panel]` du manifeste (SV-498) : un onglet ou une carte que
//! l'extension remplit de blocs déclarés (`blocks.rs`), jugée à la
//! frontière comme le reste du manifeste.
//!
//! **L'extension décrit, la fenêtre dessine** : jamais de code de
//! l'extension dans la fenêtre. Le titre, la lettre et la teinte viennent
//! du manifeste, que l'utilisateur a activé sous son empreinte ; le
//! contenu, de l'outil `panel_render`, en blocs que la fenêtre connaît.

use serde::Deserialize;

use super::manifest::ManifestError;
use super::socket;

/// Le plus long titre admis : il tient dans la ligne des onglets.
const TITLE_MAX: usize = 40;

/// Où le panneau d'une extension se montre, dans le panneau de gauche du
/// montage.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Place {
    /// Un onglet à lui, à côté de Médias et d'Extensions.
    Tab,
    /// Une carte en tête de celle de l'extension, dans l'onglet
    /// Extensions.
    Card,
}

/// Le panneau d'une extension, validé.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pane {
    /// Le titre de l'onglet ou de la carte.
    pub title: String,
    /// La lettre de sa pastille.
    pub glyph: char,
    /// La teinte de sa pastille.
    pub color: [u8; 3],
    /// Où il se montre.
    pub place: Place,
}

/// Ce que la section porte, avant jugement.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Written {
    title: String,
    glyph: String,
    color: String,
    place: Place,
}

impl Written {
    /// Le panneau, si chaque champ suit sa règle.
    pub(super) fn judge(self) -> Result<Pane, ManifestError> {
        let count = self.title.chars().count();
        if self.title.trim().is_empty() || count > TITLE_MAX {
            return Err(ManifestError::Field("panel.title"));
        }
        let mut glyph = self.glyph.chars();
        let (Some(letter), None) = (glyph.next(), glyph.next()) else {
            return Err(ManifestError::Field("panel.glyph"));
        };
        if !letter.is_alphanumeric() {
            return Err(ManifestError::Field("panel.glyph"));
        }
        let color = socket::color(&self.color).ok_or(ManifestError::Field("panel.color"))?;
        Ok(Pane {
            title: self.title,
            glyph: letter,
            color,
            place: self.place,
        })
    }
}
