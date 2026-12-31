//! Les champs `key` et `mask` de `set_clip` (SV-447) : le fond d'un clip
//! rendu transparent, et la forme hors de laquelle son image l'est.
//!
//! **Chacun est un réglage**, écrit en un pas (`Editor::set_video_effects`
//! les porte avec les effets de l'image) : la règle « un seul réglage par
//! appel » (`setting.rs`) refuse qu'un appel nomme `key` et `mask`, ou
//! l'un d'eux et `effects`.
//!
//! **`null` retire.** Une incrustation s'écrit entière, sa couleur
//! exigée ; un masque dit toujours sa forme, et garde, comme la
//! transformation, chaque autre membre absent — celui qu'on pose sur un
//! clip qui n'en a pas part du masque centré.

use rmcp::schemars;
use serde::{Deserialize, Deserializer};
use serde_json::json;
use svarog_timeline::{Key, Level, Mask, Rgb, Shape, Share};

use crate::error::adapter::INVALID_PARAMS;
use crate::error::{ToolError, tool_error};

use super::keyed::{Member, MemberParam, animated};
use super::setting::ClipSetting;

/// Une incrustation, ou `null` pour la retirer.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in crate::tools::timeline::edit) struct KeyParams {
    /// La couleur du fond rendue transparente, `#rrggbb` : `#00ff00` pour
    /// un fond vert.
    #[schemars(with = "String", regex(pattern = r"^#[0-9a-fA-F]{6}$"))]
    color: String,
    /// Tolérance, de `0` à `100` : jusqu'où une teinte voisine part avec
    /// le fond ; `30` absente.
    #[serde(default)]
    #[schemars(range(min = 0, max = 100))]
    tolerance: Option<i32>,
    /// Adoucissement des bords, de `0` à `100` ; `10` absent.
    #[serde(default)]
    #[schemars(range(min = 0, max = 100))]
    softness: Option<i32>,
    /// Suppression du reflet du fond sur le sujet, de `0` à `100` ; `50`
    /// absente.
    #[serde(default)]
    #[schemars(range(min = 0, max = 100))]
    spill: Option<i32>,
}

/// Un masque, ou `null` pour le retirer ; chaque membre absent garde sa
/// valeur. Les mesures sont en centièmes de l'image du clip, fixes ou
/// animées (`keyed.rs`).
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in crate::tools::timeline::edit) struct MaskParams {
    /// `rectangle` ou `ellipse`, toujours dite.
    shape: ShapeName,
    /// Centre, depuis la gauche ; `50` au milieu.
    #[schemars(with = "Option<Member<0, 100>>")]
    x: Option<MemberParam>,
    /// Centre, depuis le haut ; `50` au milieu.
    #[schemars(with = "Option<Member<0, 100>>")]
    y: Option<MemberParam>,
    /// Largeur ; `50` la moitié de l'image.
    #[schemars(with = "Option<Member<0, 100>>")]
    width: Option<MemberParam>,
    /// Hauteur ; `50` la moitié de l'image.
    #[schemars(with = "Option<Member<0, 100>>")]
    height: Option<MemberParam>,
    /// Contour adouci, en centièmes de la demi-taille ; `0` franc.
    #[schemars(with = "Option<Member<0, 100>>")]
    feather: Option<MemberParam>,
    /// Vrai pour garder le dehors et ôter le dedans.
    #[serde(default)]
    invert: Option<bool>,
}

/// La forme d'un masque, dans les mots de l'appel.
#[derive(Debug, Clone, Copy, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(in crate::tools::timeline::edit) enum ShapeName {
    /// Un rectangle droit.
    Rectangle,
    /// Une ellipse inscrite dans le même rectangle.
    Ellipse,
}

/// Ce qu'un appel change d'un masque.
#[derive(Debug, Clone)]
pub(in crate::tools::timeline::edit) struct MaskPatch {
    shape: Shape,
    shares: [Option<Share>; 5],
    invert: Option<bool>,
}

/// Les noms des cinq mesures, dans l'ordre de [`Mask::shares`].
const SHARES: [&str; 5] = ["x", "y", "width", "height", "feather"];

impl KeyParams {
    /// L'incrustation que l'appel décrit.
    ///
    /// # Errors
    ///
    /// `invalid_params` pour une couleur mal écrite ou un réglage hors
    /// bornes, le membre nommé.
    pub(in crate::tools::timeline::edit) fn key(self) -> Result<Key, ToolError> {
        let color: Rgb = self
            .color
            .parse()
            .map_err(|error| refused("color", &error))?;
        let mut key = Key::of(color);
        let given = [self.tolerance, self.softness, self.spill];
        let slots = [&mut key.tolerance, &mut key.softness, &mut key.spill];
        for ((slot, value), name) in
            slots
                .into_iter()
                .zip(given)
                .zip(["tolerance", "softness", "spill"])
        {
            if let Some(value) = value {
                *slot = Level::new(value).map_err(|error| refused(name, &error))?;
            }
        }
        Ok(key)
    }
}

impl MaskParams {
    /// Le changement que l'appel décrit, chaque mesure bornée.
    ///
    /// # Errors
    ///
    /// `invalid_params` hors des bornes ou pour des images clés qui ne se
    /// suivent pas ; `invalid_time` pour un instant mal écrit.
    pub(in crate::tools::timeline::edit) fn patch(self) -> Result<MaskPatch, ToolError> {
        let given = [self.x, self.y, self.width, self.height, self.feather];
        let mut shares: [Option<Share>; 5] = Default::default();
        for ((slot, given), name) in shares.iter_mut().zip(given).zip(SHARES) {
            *slot = animated(given, "mask", name)?;
        }
        let shape = match self.shape {
            ShapeName::Rectangle => Shape::Rectangle,
            ShapeName::Ellipse => Shape::Ellipse,
        };
        Ok(MaskPatch {
            shape,
            shares,
            invert: self.invert,
        })
    }
}

impl MaskPatch {
    /// `base` dont chaque membre nommé est remplacé, ou le masque centré
    /// de la forme nommée si le clip n'en a pas.
    pub(in crate::tools::timeline::edit) fn over(self, base: Option<Mask>) -> Mask {
        let base = base.unwrap_or_else(|| Mask::centered(self.shape));
        let [x, y, width, height, feather] = self.shares;
        Mask {
            shape: self.shape,
            x: x.unwrap_or(base.x),
            y: y.unwrap_or(base.y),
            width: width.unwrap_or(base.width),
            height: height.unwrap_or(base.height),
            feather: feather.unwrap_or(base.feather),
            invert: self.invert.unwrap_or(base.invert),
        }
    }
}

/// Le réglage `key` que l'appel nomme, s'il en nomme un.
///
/// # Errors
///
/// Ce que [`KeyParams::key`] refuse.
pub(super) fn keyed(given: Option<Removable<KeyParams>>) -> Result<Option<ClipSetting>, ToolError> {
    let key = given.map(|given| given.read(KeyParams::key)).transpose()?;
    Ok(key.map(ClipSetting::Key))
}

/// Le réglage `mask` que l'appel nomme, s'il en nomme un.
///
/// # Errors
///
/// Ce que [`MaskParams::patch`] refuse.
pub(super) fn masked(
    given: Option<Removable<MaskParams>>,
) -> Result<Option<ClipSetting>, ToolError> {
    let mask = given
        .map(|given| given.read(MaskParams::patch))
        .transpose()?;
    Ok(mask.map(ClipSetting::Mask))
}

/// Le refus du membre `name` de `key`.
fn refused(name: &str, error: &impl std::fmt::Display) -> ToolError {
    tool_error(INVALID_PARAMS, format!("key.{name} : {error}"))
        .with_details(json!({ "parameter": format!("key.{name}") }))
}

/// Ce qu'un appel écrit d'un réglage qui se retire par `null`.
#[derive(Debug)]
pub(in crate::tools::timeline::edit) enum Removable<T> {
    /// `null` : le réglage retiré.
    Removed,
    /// Le réglage écrit.
    Given(T),
}

impl<T> Removable<T> {
    /// Le réglage passé par `read`, ou `None` s'il est retiré.
    ///
    /// # Errors
    ///
    /// Ce que `read` refuse.
    pub(in crate::tools::timeline::edit) fn read<U>(
        self,
        read: impl FnOnce(T) -> Result<U, ToolError>,
    ) -> Result<Option<U>, ToolError> {
        match self {
            Self::Removed => Ok(None),
            Self::Given(given) => read(given).map(Some),
        }
    }
}

/// Lit un réglage présent : `null` le retire. Son absence, que `serde`
/// remplit d'un `None`, n'atteint pas cette lecture.
///
/// # Errors
///
/// Ce que la lecture de `T` refuse.
pub(super) fn removable<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    given: D,
) -> Result<Option<Removable<T>>, D::Error> {
    let read = Option::<T>::deserialize(given)?;
    Ok(Some(read.map_or(Removable::Removed, Removable::Given)))
}
