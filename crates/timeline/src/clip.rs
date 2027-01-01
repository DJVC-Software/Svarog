//! Un intervalle de la source posé à un instant de la piste.
//!
//! Le clip lie deux intervalles : `source`, dans le média, et celui qu'il
//! occupe sur la piste, dérivé de `position`, de la durée de la source et de
//! la vitesse. Le second n'est pas gardé : deux champs qui disent la même
//! chose finiraient par se contredire, [`Clip::timeline_range`] le recalcule.

use serde::{Deserialize, Serialize};

use crate::error::Error;
use crate::ids::{ClipId, MediaId};
use crate::media_ref::MediaRef;
use crate::pan::Pan;
use crate::range::TimeRange;
use crate::ratio::Ratio;
use crate::timecode::Timecode;
use crate::volume::Volume;

mod blend;
mod effects;
mod extension_effects;
mod fade;
mod grade;
mod keying;
mod look;
mod motion;
mod pose;
mod sense;
mod sound;
mod steady;
mod transform;
mod video_effects;

pub use self::blend::Blend;
pub use self::effects::{Band, ClipEffects, Strength};
pub use self::extension_effects::{EffectToken, EffectValue, ExtensionEffect, TokenError};
pub use self::grade::ColorGrade;
pub(crate) use self::look::Look;
pub use self::motion::{Motion, Pulse, Punch, Shake};
pub use self::pose::Pose;
pub use self::sound::ClipSound;
pub use self::steady::{Edges, Shakiness, Smoothing, Stabilization};
pub use self::transform::Transform;
pub use self::video_effects::{Amount, Key, Lut, Mask, Rgb, Shape, Share, VideoEffects};

/// Clip posé sur une piste : `source` du média `media`, lue depuis `position`
/// à la vitesse `speed`.
///
/// [`Clip::new`] borne `source` par la durée du média ; les champs restent
/// publics, et un clip modifié hors de là, ou lu depuis un fichier, se juge
/// après coup : `validate` ne voit que le début avant zéro, la borne par le
/// média demande `validate_with(&MediaCatalog)` (SV-042). `Debug` donne
/// tous ses champs ; deux clips sont égaux champ à champ.
///
/// Le volume, les fondus (SV-391), la transformation de l'image (SV-396)
/// et sa couleur (SV-397) ne s'écrivent au fichier que s'ils quittent leur valeur par
/// défaut : un clip qui n'y touche pas s'écrit comme avant eux, et un
/// fichier d'avant eux se relit à 100 %, sans fondu, l'image neutre. Les fondus se jugent à la pose sur la piste :
/// [`Error::FadesTooLong`] si l'un est négatif ou si leur somme dépasse
/// la durée du clip sur la piste.
///
/// ```
/// use svarog_timeline::{Clip, Error, FrameRate, IdGen, MediaRef, Ratio, TimeRange, Timecode};
///
/// # fn main() -> Result<(), Error> {
/// let mut ids = IdGen::new();
/// let media = MediaRef {
///     id: ids.fresh()?,
///     duration: Timecode::new(60, 1)?,
///     has_video: true,
///     audio_channels: 2,
///     frame_rate: Some(FrameRate::FPS_25),
/// };
/// // Les secondes 10 à 14 du média, posées à 3 s sur la piste.
/// let source = TimeRange::new(Timecode::new(10, 1)?, Timecode::new(4, 1)?)?;
/// let mut clip = Clip::new(ids.fresh()?, &media, source, Timecode::new(3, 1)?)?;
/// assert_eq!(clip.timeline_range()?.end(), Timecode::new(7, 1)?);
/// // À vitesse double, la même source n'occupe que deux secondes.
/// clip.speed = Ratio::new(2, 1)?;
/// assert_eq!(clip.timeline_range()?.duration(), Timecode::new(2, 1)?);
/// // La source ne sort pas du média.
/// let beyond = TimeRange::new(Timecode::new(58, 1)?, Timecode::new(4, 1)?)?;
/// let refused = Clip::new(ids.fresh()?, &media, beyond, Timecode::new(0, 1)?);
/// assert!(matches!(refused, Err(Error::SourceExhausted { .. })));
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Clip {
    /// Identifiant du clip, unique dans la timeline.
    pub id: ClipId,
    /// Média dont la source est lue.
    pub media: MediaId,
    /// Partie du média jouée par le clip, dans `[0, durée du média)`.
    pub source: TimeRange,
    /// Instant de la piste où la source commence.
    pub position: Timecode,
    /// Vitesse de lecture : à `2`, une seconde de source occupe une
    /// demi-seconde de piste. Positive ; zéro se construit mais est refusé à
    /// la pose du clip et au changement de sa vitesse
    /// ([`Editor::set_speed`](crate::Editor::set_speed)) : [`Error::ZeroSpeed`].
    /// Le sens se dit à part, par `reverse` (SV-428).
    pub speed: Ratio,
    /// Désactivé, le clip garde sa place sur la piste sans sortir au rendu.
    pub enabled: bool,
    /// Volume du son du clip, multiplié au mélange par celui de sa piste.
    #[serde(default, skip_serializing_if = "Volume::is_unity")]
    pub volume: Volume,
    /// Durée du fondu d'entrée du son, en temps de piste, depuis le début
    /// du clip ; nulle sans fondu.
    #[serde(default = "no_fade", skip_serializing_if = "is_no_fade")]
    pub fade_in: Timecode,
    /// Durée du fondu de sortie du son, en temps de piste, jusqu'à la fin
    /// du clip ; nulle sans fondu.
    #[serde(default = "no_fade", skip_serializing_if = "is_no_fade")]
    pub fade_out: Timecode,
    /// Panoramique du son du clip (SV-413), enchaîné à celui de sa piste ;
    /// au centre, il ne s'écrit pas.
    #[serde(default, skip_serializing_if = "Pan::is_center")]
    pub pan: Pan,
    /// Les effets du son (SV-414), posés avant son volume ; neutres,
    /// ils ne s'écrivent pas.
    #[serde(default, skip_serializing_if = "ClipEffects::is_neutral")]
    pub effects: ClipEffects,
    /// Ce qu'on fait de son image : place, taille, rotation, opacité,
    /// recadrage (SV-396), chacun fixe ou animé par des images clés
    /// (SV-422) ; neutre, il ne s'écrit pas.
    #[serde(default, skip_serializing_if = "Transform::is_identity")]
    pub transform: Transform,
    /// La correction de couleur de son image (SV-397) ; neutre, elle ne
    /// s'écrit pas.
    #[serde(default, skip_serializing_if = "ColorGrade::is_neutral")]
    pub color: ColorGrade,
    /// Ses mouvements de caméra (SV-431) : punchs, tremblements,
    /// pulsation, aux instants de la piste ; immobile, il ne s'écrit pas.
    #[serde(default, skip_serializing_if = "Motion::is_still")]
    pub motion: Motion,
    /// Les effets de son image (SV-446) : flou, netteté, vignette, grain,
    /// noir et blanc, LUT ; neutres, ils ne s'écrivent pas.
    #[serde(default, skip_serializing_if = "VideoEffects::is_neutral")]
    pub video_effects: VideoEffects,
    /// Lu à l'envers (SV-428) : le début du clip sur la piste joue la fin
    /// de sa source, image et son ; à l'endroit, il ne s'écrit pas.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reverse: bool,
    /// Figé (SV-428) : la première image de sa source tenue toute sa durée
    /// sur la piste, sans son. L'arrêt sur image le pose sur une source
    /// d'une trame, que coupes et rognages laissent dans cette trame ;
    /// non figé, il ne s'écrit pas.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub freeze: bool,
    /// Les effets qu'apportent des extensions (SV-510), dans l'ordre où
    /// ils s'appliquent ; aucun, la liste ne s'écrit pas.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extension_effects: Vec<ExtensionEffect>,
    /// Sa stabilisation (SV-522) ; éteinte aux réglages de départ, elle
    /// ne s'écrit pas.
    #[serde(default, skip_serializing_if = "Stabilization::is_off")]
    pub stabilization: Stabilization,
}

impl Clip {
    /// Clip actif, à vitesse et volume normaux, sans fondu, transformation
    /// ni correction, dont la source est prise dans `media`.
    ///
    /// # Errors
    ///
    /// [`Error::SourceExhausted`] si `source` commence avant `0` ou finit
    /// après la durée du média.
    pub fn new(
        id: ClipId,
        media: &MediaRef,
        source: TimeRange,
        position: Timecode,
    ) -> Result<Self, Error> {
        if source.start().num() < 0 || media.duration < source.end() {
            return Err(Error::SourceExhausted {
                clip: id,
                media: media.id,
            });
        }
        Ok(Self {
            id,
            media: media.id,
            source,
            position,
            speed: Ratio::default(),
            enabled: true,
            volume: Volume::UNITY,
            fade_in: Timecode::ZERO,
            fade_out: Timecode::ZERO,
            pan: Pan::CENTER,
            effects: ClipEffects::NEUTRAL,
            transform: Transform::IDENTITY,
            color: ColorGrade::NEUTRAL,
            motion: Motion::STILL,
            video_effects: VideoEffects::NEUTRAL,
            reverse: false,
            freeze: false,
            extension_effects: Vec::new(),
            stabilization: Stabilization::OFF,
        })
    }

    /// Intervalle occupé sur la piste :
    /// `[position, position + source.duration ÷ speed)`.
    ///
    /// # Errors
    ///
    /// [`Error::ZeroSpeed`] si la vitesse est nulle ; [`Error::Overflow`] si la
    /// durée à cette vitesse ou la borne de fin sort de l'étendue de
    /// [`Timecode`].
    pub fn timeline_range(&self) -> Result<TimeRange, Error> {
        let duration = self.source.duration().checked_div(self.speed)?;
        TimeRange::new(self.position, duration)
    }
}

/// La durée d'un fondu absent du fichier.
const fn no_fade() -> Timecode {
    Timecode::ZERO
}

/// Vrai pour un fondu absent ; par référence, comme `serde` l'appelle.
fn is_no_fade(fade: &Timecode) -> bool {
    fade.num() == 0
}

#[cfg(test)]
mod keyed;
#[cfg(test)]
mod tests;
