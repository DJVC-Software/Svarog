//! Le contour d'un calque à la frontière : un objet, ou le mot `"none"`.
//!
//! **La lecture est écrite à la main.** Une énumération `untagged` de
//! `serde` essaie chaque forme tour à tour, et quand aucune ne passe, ne
//! dit que « data did not match any variant » : ni le champ fautif, ni ce
//! qui était attendu, que l'ADR 0007 veut dans le refus `invalid_params`.
//! Ici, la forme JSON choisit la variante — une chaîne se lit comme le
//! mot, un objet comme le contour —, et c'est le refus de cette seule
//! forme qui remonte, celui qui nomme `width_px` ou `noir`. Le schéma, lui,
//! reste dérivé : les deux formes en `anyOf`.

use std::fmt;

use rmcp::schemars;
use serde::de::value::{MapAccessDeserializer, StrDeserializer};
use serde::de::{Error, IntoDeserializer, MapAccess, Visitor};
use serde::{Deserialize, Deserializer};
use svarog_timeline::Outline;

use crate::error::ToolError;

use super::style::color;

/// Un contour, ou le mot qui dit qu'il n'y en a pas.
// `schemars(untagged)` et non `serde(untagged)` : l'attribut ne règle que
// le schéma, qui publie la valeur elle-même, `"none"` ou l'objet ; la
// lecture est celle d'`OutlineVisitor`.
#[derive(Debug, schemars::JsonSchema)]
#[schemars(untagged)]
pub(in crate::tools::text_layer) enum OutlineParam {
    /// Aucun contour.
    Absent(NoneParam),
    /// Un contour tracé autour des glyphes.
    Drawn(OutlineParams),
}

/// Le mot `"none"`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub(in crate::tools::text_layer) enum NoneParam {
    /// Rien : ni contour, ni fond, ni ombre.
    #[serde(rename = "none")]
    Nothing,
}

/// Contour tracé autour des glyphes.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in crate::tools::text_layer) struct OutlineParams {
    /// Couleur du contour, `"#rrggbbaa"`.
    color: String,
    /// Épaisseur du contour, en pixels de l'image rendue.
    width_px: u16,
}

impl<'de> Deserialize<'de> for OutlineParam {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(OutlineVisitor)
    }
}

/// Lit la forme que porte la valeur JSON, et elle seule.
struct OutlineVisitor;

impl<'de> Visitor<'de> for OutlineVisitor {
    type Value = OutlineParam;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("\"none\" ou un contour { color, width_px }")
    }

    fn visit_str<E: Error>(self, text: &str) -> Result<OutlineParam, E> {
        let word: StrDeserializer<'_, E> = text.into_deserializer();
        NoneParam::deserialize(word).map(OutlineParam::Absent)
    }

    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<OutlineParam, A::Error> {
        OutlineParams::deserialize(MapAccessDeserializer::new(map)).map(OutlineParam::Drawn)
    }
}

impl OutlineParam {
    /// Le contour du domaine, ou aucun.
    ///
    /// # Errors
    ///
    /// `invalid_color` sur la couleur du contour, avec le nom du paramètre
    /// fautif.
    pub(super) fn outline(self) -> Result<Option<Outline>, ToolError> {
        self.named("style.outline.color")
    }

    /// Le contour du domaine, ou aucun, sa couleur nommée `parameter` dans
    /// un refus : celui des glyphes ou celui du fond (SV-427).
    ///
    /// # Errors
    ///
    /// `invalid_color` sur la couleur du contour.
    pub(super) fn named(self, parameter: &'static str) -> Result<Option<Outline>, ToolError> {
        match self {
            Self::Absent(NoneParam::Nothing) => Ok(None),
            Self::Drawn(drawn) => Ok(Some(Outline {
                color: color(&drawn.color, parameter)?,
                width_px: drawn.width_px,
            })),
        }
    }
}
