//! Où un calque se pose : l'ancre, point du bloc de texte, et la position,
//! point de l'image en fractions de sa largeur et de sa hauteur.

use rmcp::schemars;
use serde::Deserialize;
use serde_json::{Value, json};
use svarog_timeline::{Anchor, Ratio};

use crate::error::adapter::{EXCLUSIVE_PARAMS, INVALID_POSITION};
use crate::error::{ToolError, tool_error};

use super::look::PlacementParams;

/// Point du bloc de texte posé sur la position : trois lignes (haut,
/// milieu, bas) par trois colonnes (gauche, centre, droite).
#[derive(Debug, Clone, Copy, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(in crate::tools::text_layer) enum AnchorParams {
    /// Coin haut gauche du bloc.
    TopLeft,
    /// Milieu du bord haut.
    TopCenter,
    /// Coin haut droit.
    TopRight,
    /// Milieu du bord gauche.
    CenterLeft,
    /// Centre du bloc.
    Center,
    /// Milieu du bord droit.
    CenterRight,
    /// Coin bas gauche.
    BottomLeft,
    /// Milieu du bord bas : un tiers inférieur, posé en `y: "9/10"`.
    BottomCenter,
    /// Coin bas droit.
    BottomRight,
}

/// Point de l'image où l'ancre se pose.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in crate::tools::text_layer) struct PositionParams {
    /// Fraction de la largeur de l'image, `"num/den"` de `"0/1"` (bord
    /// gauche) à `"1/1"` (bord droit) : `"1/2"` au milieu.
    x: String,
    /// Fraction de la hauteur de l'image, `"num/den"` de `"0/1"` (bord
    /// haut) à `"1/1"` (bord bas) : `"9/10"` près du bas.
    y: String,
}

impl AnchorParams {
    /// L'ancre du domaine.
    pub(in crate::tools::text_layer) const fn anchor(self) -> Anchor {
        match self {
            Self::TopLeft => Anchor::TopLeft,
            Self::TopCenter => Anchor::TopCenter,
            Self::TopRight => Anchor::TopRight,
            Self::CenterLeft => Anchor::CenterLeft,
            Self::Center => Anchor::Center,
            Self::CenterRight => Anchor::CenterRight,
            Self::BottomLeft => Anchor::BottomLeft,
            Self::BottomCenter => Anchor::BottomCenter,
            Self::BottomRight => Anchor::BottomRight,
        }
    }
}

impl PositionParams {
    /// Les deux fractions, lues par la grammaire du domaine.
    ///
    /// Qu'elles tombent dans l'image, c'est le domaine qui le juge, à
    /// l'écriture (`position_out_of_image`) : une fraction bien écrite
    /// au-delà de `1/1` n'est pas une faute de forme.
    ///
    /// # Errors
    ///
    /// `invalid_position` si une coordonnée n'est pas une fraction que le
    /// domaine lit, avec le nom du paramètre fautif en détails.
    pub(in crate::tools::text_layer) fn position(self) -> Result<(Ratio, Ratio), ToolError> {
        Ok((
            fraction(self.x, "position.x")?,
            fraction(self.y, "position.y")?,
        ))
    }
}

/// Une coordonnée, par la désérialisation du domaine : celle qui lit le
/// fichier de projet, sans second analyseur à la frontière.
fn fraction(text: String, parameter: &'static str) -> Result<Ratio, ToolError> {
    serde_json::from_value(Value::String(text)).map_err(|refusal| {
        tool_error(INVALID_POSITION, format!("{parameter} : {refusal}"))
            .with_details(json!({ "parameter": parameter }))
    })
}

/// L'ancre et la position qu'un appel nomme, chacune facultative.
type Placed = (Option<Anchor>, Option<(Ratio, Ratio)>);

/// L'ancre et la position d'un appel : celles d'un placement nommé, ou
/// celles nommées une à une.
///
/// # Errors
///
/// `exclusive_params` si un placement vient avec une ancre ou une position
/// — l'un des deux serait ignoré ; `invalid_position` sur une coordonnée.
pub(in crate::tools::text_layer) fn placed(
    placement: Option<PlacementParams>,
    anchor: Option<AnchorParams>,
    position: Option<PositionParams>,
) -> Result<Placed, ToolError> {
    let Some(placement) = placement else {
        return Ok((
            anchor.map(AnchorParams::anchor),
            position.map(PositionParams::position).transpose()?,
        ));
    };
    if anchor.is_some() || position.is_some() {
        return Err(tool_error(
            EXCLUSIVE_PARAMS,
            "placement : pose l'ancre et la position, sans elles",
        )
        .with_details(json!({ "parameter": "placement" })));
    }
    let (anchor, position) = placement.placement().place();
    Ok((Some(anchor), Some(position)))
}
