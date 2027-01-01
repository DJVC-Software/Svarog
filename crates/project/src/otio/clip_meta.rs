//! Ce qu'OTIO ne porte pas d'un clip qui joue un média, à l'écriture : ses
//! identifiants, sa vitesse exacte, que `time_scalar` n'approche qu'en
//! `f64`, son son — volume, fondus (SV-391) et panoramique (SV-413) — et la transformation de
//! son image (SV-396), sa couleur (SV-397) et ses mouvements de caméra
//! (SV-431), son sens et son arrêt sur image (SV-428), ses effets
//! d'extension (SV-510), qu'OTIO ne nomme pas.
//!
//! Le son, la transformation et la couleur ne s'écrivent que s'il quitte sa valeur par défaut : un export
//! d'un clip qui n'y touche pas reste celui d'avant, et la lecture
//! (`read/meta.rs`) remet les valeurs par défaut à ce qui manque.

use serde::Serialize;
use svarog_timeline::{
    Clip, ClipEffects, ClipId, ColorGrade, ExtensionEffect, MediaId, Motion, Pan, Ratio,
    Stabilization, Timecode, Transform, VideoEffects, Volume,
};

/// Le coin `svarog` de la métadonnée d'un clip.
#[derive(Serialize)]
pub(super) struct ClipMeta {
    id: ClipId,
    media: MediaId,
    speed: Ratio,
    #[serde(skip_serializing_if = "Volume::is_unity")]
    volume: Volume,
    #[serde(skip_serializing_if = "is_no_fade")]
    fade_in: Timecode,
    #[serde(skip_serializing_if = "is_no_fade")]
    fade_out: Timecode,
    #[serde(skip_serializing_if = "Pan::is_center")]
    pan: Pan,
    #[serde(skip_serializing_if = "ClipEffects::is_neutral")]
    effects: ClipEffects,
    #[serde(skip_serializing_if = "Transform::is_identity")]
    transform: Transform,
    #[serde(skip_serializing_if = "ColorGrade::is_neutral")]
    color: ColorGrade,
    #[serde(skip_serializing_if = "Motion::is_still")]
    motion: Motion,
    #[serde(skip_serializing_if = "VideoEffects::is_neutral")]
    video_effects: VideoEffects,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    reverse: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    freeze: bool,
    /// Les effets d'extension (SV-510), par nom, que l'import rend tels
    /// quels même si l'extension manque.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    extension_effects: Vec<ExtensionEffect>,
    /// La stabilisation (SV-522) ; l'analyse, elle, reste au cache du
    /// projet qui l'a faite.
    #[serde(skip_serializing_if = "Stabilization::is_off")]
    stabilization: Stabilization,
}

impl ClipMeta {
    /// Ce que `clip` doit garder à travers OTIO.
    pub(super) fn of(clip: &Clip) -> Self {
        Self {
            id: clip.id,
            media: clip.media,
            speed: clip.speed,
            volume: clip.volume,
            fade_in: clip.fade_in,
            fade_out: clip.fade_out,
            pan: clip.pan,
            effects: clip.effects,
            transform: clip.transform.clone(),
            color: clip.color,
            motion: clip.motion.clone(),
            video_effects: clip.video_effects.clone(),
            reverse: clip.reverse,
            freeze: clip.freeze,
            extension_effects: clip.extension_effects.clone(),
            stabilization: clip.stabilization,
        }
    }
}

/// Vrai pour un fondu absent ; par référence, comme `serde` l'appelle.
fn is_no_fade(fade: &Timecode) -> bool {
    fade.num() == 0
}
