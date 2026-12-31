//! L'habillage d'un calque texte (SV-423) : gras, ombre portée, interligne
//! et marge du fond ; les coins arrondis du fond et son contour (SV-427).
//!
//! **Le neutre ne s'écrit pas.** Un calque sans habillage — tout projet
//! d'avant ce ticket — se relit avec [`Finish::default`] et se réécrit sans
//! le champ, à l'octet : `TextStyle` le tait par `skip_serializing_if`.
//!
//! Des pixels de l'image rendue, comme le corps et le contour : ce que
//! `drawtext` lit (`shadowx`, `line_spacing`, `boxborderw`).

use serde::{Deserialize, Serialize};

use crate::color::Rgba;
use crate::text_style::Outline;

/// Gras, ombre, interligne et marge du fond d'un calque texte.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Finish {
    /// Glyphes gras.
    #[serde(skip_serializing_if = "is_false")]
    pub bold: bool,
    /// Ombre portée des glyphes ; `None` sans ombre.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shadow: Option<Shadow>,
    /// Espace ajouté entre deux lignes, en pixels de l'image rendue.
    #[serde(skip_serializing_if = "is_zero")]
    pub line_spacing_px: u16,
    /// Marge du fond autour du bloc de texte, en pixels de l'image rendue ;
    /// sans fond, elle ne dessine rien.
    #[serde(skip_serializing_if = "is_zero")]
    pub box_padding_px: u16,
    /// Rayon des coins du fond, en pixels de l'image rendue ; `0` pour des
    /// coins droits (SV-427). Sans fond, il ne dessine rien.
    #[serde(skip_serializing_if = "is_zero")]
    pub box_radius_px: u16,
    /// Contour du fond, tracé autour de lui, coins arrondis compris ;
    /// `None` sans contour (SV-427). Sans fond, il ne dessine rien.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub box_outline: Option<Outline>,
}

/// Ombre portée : les glyphes répétés dessous, décalés, d'une couleur.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Shadow {
    /// Couleur de l'ombre, opacité comprise.
    pub color: Rgba,
    /// Décalage vers la droite, en pixels de l'image rendue ; négatif vers
    /// la gauche.
    pub offset_x_px: i16,
    /// Décalage vers le bas, en pixels de l'image rendue ; négatif vers le
    /// haut.
    pub offset_y_px: i16,
    /// Flou de l'ombre, en pixels de l'image rendue (SV-478) : `0` pour une
    /// ombre franche ; absent d'un fichier d'avant, `0`.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub blur_px: u16,
}

impl Finish {
    /// Vrai sans gras, sans ombre, sans interligne ni marge : ce qui ne
    /// s'écrit pas au fichier.
    #[must_use]
    pub fn is_plain(&self) -> bool {
        *self == Self::default()
    }
}

// `skip_serializing_if` veut une fonction qui prenne une référence.
#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "signature imposée par serde"
)]
const fn is_false(value: &bool) -> bool {
    !*value
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "signature imposée par serde"
)]
const fn is_zero(value: &u16) -> bool {
    *value == 0
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    #[test]
    fn a_plain_finish_writes_an_empty_object_and_reads_back_from_nothing() -> TestResult {
        assert!(Finish::default().is_plain());
        assert_eq!(serde_json::to_string(&Finish::default())?, "{}");
        assert_eq!(serde_json::from_str::<Finish>("{}")?, Finish::default());
        Ok(())
    }

    #[test]
    fn a_full_finish_names_each_field_and_round_trips() -> TestResult {
        let finish = Finish {
            bold: true,
            shadow: Some(Shadow {
                color: "#00000080".parse()?,
                offset_x_px: 4,
                offset_y_px: -2,
                blur_px: 0,
            }),
            line_spacing_px: 8,
            box_padding_px: 12,
            ..Finish::default()
        };
        let json = serde_json::to_string(&finish)?;
        assert_eq!(
            json,
            concat!(
                r##"{"bold":true,"shadow":{"color":"#00000080","offset_x_px":4,"##,
                r##""offset_y_px":-2},"line_spacing_px":8,"box_padding_px":12}"##
            )
        );
        assert_eq!(serde_json::from_str::<Finish>(&json)?, finish);
        assert!(!finish.is_plain());
        Ok(())
    }

    #[test]
    fn a_rounded_outlined_box_names_its_radius_and_its_outline() -> TestResult {
        let finish = Finish {
            box_radius_px: 28,
            box_outline: Some(Outline {
                color: "#000000ff".parse()?,
                width_px: 7,
            }),
            ..Finish::default()
        };
        let json = serde_json::to_string(&finish)?;
        assert_eq!(
            json,
            r##"{"box_radius_px":28,"box_outline":{"color":"#000000ff","width_px":7}}"##
        );
        assert_eq!(serde_json::from_str::<Finish>(&json)?, finish);
        Ok(())
    }

    #[test]
    fn a_soft_shadow_writes_its_blur_and_a_hard_one_does_not() -> TestResult {
        let soft = Shadow {
            color: "#00000099".parse()?,
            offset_x_px: 3,
            offset_y_px: 3,
            blur_px: 5,
        };
        let json = serde_json::to_string(&soft)?;
        assert!(json.ends_with(r#""offset_y_px":3,"blur_px":5}"#), "{json}");
        assert_eq!(serde_json::from_str::<Shadow>(&json)?, soft);
        let hard = Shadow { blur_px: 0, ..soft };
        assert!(!serde_json::to_string(&hard)?.contains("blur_px"));
        Ok(())
    }

    #[test]
    fn an_unknown_field_is_refused() {
        let refused = serde_json::from_str::<Finish>(r#"{"blur":3}"#);
        assert!(refused.is_err_and(|error| error.to_string().starts_with("unknown field `blur`")));
    }
}
