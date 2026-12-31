//! Apparence d'un calque texte : police, corps, couleurs, alignement, et
//! son habillage (`finish.rs`) ; les modèles prêts sont dans `preset.rs`.
//!
//! Le style est une donnée du domaine, pas un rendu : le compilateur de
//! filtres (SV-076) le traduit vers `drawtext` — contour en
//! `borderw`/`bordercolor`, fond en `box`/`boxcolor` — et résout la famille de
//! police vers un fichier. Rien ici ne dépend d'une police installée.

use serde::{Deserialize, Serialize};

use crate::color::Rgba;

pub use self::finish::{Finish, Shadow};
pub use self::height::{Bottom, CaptionHeight};
pub use self::karaoke::{Entrance, GroupSize, Karaoke, LineWidth, WordScale};
pub use self::preset::{TextPreset, default_box_padding};

mod finish;
mod height;
mod karaoke;
mod preset;

/// Apparence d'un calque texte.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct TextStyle {
    /// Famille de police telle que le système la nomme (`DejaVu Sans`) ; sa
    /// résolution vers un fichier appartient au rendu.
    pub font_family: String,
    /// Corps du texte, en pixels de l'image rendue.
    pub size_px: u16,
    /// Couleur des glyphes.
    pub color: Rgba,
    /// Contour des glyphes ; `None` sans contour.
    pub outline: Option<Outline>,
    /// Fond du bloc de texte ; `None` pour un texte posé à même l'image.
    pub background: Option<Rgba>,
    /// Alignement des lignes d'un texte multiligne dans son bloc.
    pub align: Align,
    /// Gras, ombre, interligne et marge du fond (SV-423) ; neutre, il ne
    /// s'écrit pas, et un style d'avant se relit neutre.
    #[serde(default, skip_serializing_if = "Finish::is_plain")]
    pub finish: Finish,
}

/// Contour tracé autour des glyphes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Outline {
    /// Couleur du contour.
    pub color: Rgba,
    /// Épaisseur du contour, en pixels de l'image rendue.
    pub width_px: u16,
}

/// Alignement des lignes d'un texte multiligne dans son bloc.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum Align {
    /// Lignes alignées à gauche.
    Left,
    /// Lignes centrées.
    Center,
    /// Lignes alignées à droite.
    Right,
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    /// Blanc contouré de noir, sans fond : le titre le plus courant.
    fn outlined_white() -> TextStyle {
        TextStyle {
            font_family: "DejaVu Sans".to_owned(),
            size_px: 48,
            color: Rgba {
                r: 255,
                g: 255,
                b: 255,
                a: 255,
            },
            outline: Some(Outline {
                color: Rgba {
                    r: 0,
                    g: 0,
                    b: 0,
                    a: 255,
                },
                width_px: 2,
            }),
            background: None,
            align: Align::Center,
            finish: Finish::default(),
        }
    }

    #[test]
    fn json_names_every_field_and_round_trips() -> TestResult {
        let style = outlined_white();
        let json = serde_json::to_string(&style)?;
        assert_eq!(
            json,
            concat!(
                r##"{"font_family":"DejaVu Sans","size_px":48,"color":"#ffffffff","##,
                r##""outline":{"color":"#000000ff","width_px":2},"background":null,"##,
                r##""align":"Center"}"##
            )
        );
        assert_eq!(serde_json::from_str::<TextStyle>(&json)?, style);
        Ok(())
    }

    #[test]
    fn json_accepts_absent_options_and_refuses_an_unknown_field() -> TestResult {
        let bare =
            r##"{"font_family":"DejaVu Sans","size_px":48,"color":"#ffffffff","align":"Left"}"##;
        let style: TextStyle = serde_json::from_str(bare)?;
        assert_eq!((style.outline, style.background), (None, None));
        assert_eq!(style.align, Align::Left);
        let refused = serde_json::from_str::<TextStyle>(
            r##"{"font_family":"DejaVu Sans","size_px":48,"color":"#ffffffff","align":"Left","bold":true}"##,
        );
        assert!(
            refused
                .map_err(|error| error.to_string())
                .is_err_and(|message| message.starts_with("unknown field `bold`")),
            "un champ inconnu n'est pas ignoré en silence"
        );
        Ok(())
    }

    #[test]
    fn a_finished_style_writes_its_finish_and_reads_it_back() -> TestResult {
        let mut style = outlined_white();
        style.finish.bold = true;
        let json = serde_json::to_string(&style)?;
        assert!(
            json.ends_with(r#""align":"Center","finish":{"bold":true}}"#),
            "{json}"
        );
        assert_eq!(serde_json::from_str::<TextStyle>(&json)?, style);
        Ok(())
    }
}
