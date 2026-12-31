//! L'ombre d'un calque à la frontière (SV-423) : un objet, ou le mot
//! `"none"`, lus comme le contour (`outline.rs`) — la forme JSON choisit
//! la variante, et c'est le refus de cette seule forme qui remonte.

use std::fmt;

use rmcp::schemars;
use serde::de::value::{MapAccessDeserializer, StrDeserializer};
use serde::de::{Error, IntoDeserializer, MapAccess, Visitor};
use serde::{Deserialize, Deserializer};
use svarog_timeline::Shadow;

use crate::error::ToolError;

use super::outline::NoneParam;
use super::style::color;

/// Une ombre, ou le mot qui dit qu'il n'y en a pas.
#[derive(Debug, schemars::JsonSchema)]
#[schemars(untagged)]
pub(in crate::tools::text_layer) enum ShadowParam {
    /// Aucune ombre.
    Absent(NoneParam),
    /// Une ombre portée sous les glyphes.
    Cast(ShadowParams),
}

/// Ombre portée : les glyphes répétés dessous, décalés, d'une couleur.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in crate::tools::text_layer) struct ShadowParams {
    /// Couleur de l'ombre, `"#rrggbbaa"` : `"#000000cc"` est un noir à 80 %.
    color: String,
    /// Décalage vers la droite, en pixels de l'image rendue ; négatif vers
    /// la gauche.
    offset_x_px: i16,
    /// Décalage vers le bas, en pixels de l'image rendue ; négatif vers le
    /// haut.
    offset_y_px: i16,
    /// Flou de l'ombre, en pixels de l'image rendue : `0` par défaut, une
    /// ombre franche ; les modèles posent une ombre douce.
    #[serde(default)]
    blur_px: u16,
}

impl<'de> Deserialize<'de> for ShadowParam {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(ShadowVisitor)
    }
}

/// Lit la forme que porte la valeur JSON, et elle seule.
struct ShadowVisitor;

impl<'de> Visitor<'de> for ShadowVisitor {
    type Value = ShadowParam;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("\"none\" ou une ombre { color, offset_x_px, offset_y_px, blur_px? }")
    }

    fn visit_str<E: Error>(self, text: &str) -> Result<ShadowParam, E> {
        let word: StrDeserializer<'_, E> = text.into_deserializer();
        NoneParam::deserialize(word).map(ShadowParam::Absent)
    }

    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<ShadowParam, A::Error> {
        ShadowParams::deserialize(MapAccessDeserializer::new(map)).map(ShadowParam::Cast)
    }
}

impl ShadowParam {
    /// L'ombre du domaine, ou aucune.
    ///
    /// # Errors
    ///
    /// `invalid_color` sur la couleur de l'ombre, avec le nom du paramètre
    /// fautif.
    pub(super) fn shadow(self) -> Result<Option<Shadow>, ToolError> {
        match self {
            Self::Absent(NoneParam::Nothing) => Ok(None),
            Self::Cast(cast) => Ok(Some(Shadow {
                color: color(&cast.color, "style.shadow.color")?,
                offset_x_px: cast.offset_x_px,
                offset_y_px: cast.offset_y_px,
                blur_px: cast.blur_px,
            })),
        }
    }
}
