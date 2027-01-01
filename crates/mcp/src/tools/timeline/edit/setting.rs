//! Régler : `set_track`, `set_clip` (SV-272).
//!
//! Une forme, plusieurs écritures du domaine : `set_track` en joue une
//! parmi `rename_track`, `set_muted`, `set_locked` et `set_volume`,
//! `set_clip` une parmi `set_enabled`, `set_speed`, `set_sound`,
//! `set_transform`, `set_color`, `set_motion`, `set_video_effects`
//! (SV-446, et pour `key` et `mask` SV-447), `set_reverse` ou `ramp` (SV-428), selon le seul champ que l'appel porte
//! (`params/setting.rs`). Chacune pose son propre `EditKind`, et la table
//! des noms (`history/kind.rs`) les nomme toutes du mot de la forme : un
//! `timeline_undo` rend `set_track` ou `set_clip`, quel que soit le réglage
//! défait.
//!
//! Le réglage déjà en place n'écrit rien, et le domaine ne le garde pas :
//! le rang de l'historique stagne, comme sur un fondu reposé à l'identique
//! (`fade.rs`). Le verrou d'une piste refuse `set_clip` sur ses clips,
//! même sans rien à écrire ; il ne refuse pas `set_track`, qui doit
//! pouvoir déverrouiller.

use svarog_timeline::{
    Clip, ClipEffects, ClipId, ClipSound, ColorGrade, Editor, Error, Motion, Stabilization,
    TrackId, Transform, VideoEffects,
};

use crate::tools::tracks::TrackRef;

use super::params::{ClipSetting, SteadyPatch, TrackSetting, TransformPatch};
use super::report::Created;

/// Écrit `settings` sur la piste `track` : un pas `set_track` pour un
/// seul, un lot du domaine pour plusieurs (SV-474), tout ou rien.
///
/// # Errors
///
/// Ce que le domaine refuse des noms de piste ; [`Error::UnknownTrack`]
/// si aucune piste ne porte cet identifiant. Un refus n'écrit aucun
/// réglage de l'appel.
pub(super) fn set_track(
    editor: &mut Editor,
    track: &TrackRef,
    mut settings: Vec<TrackSetting>,
) -> Result<Created, Error> {
    let track = track.resolve(editor.timeline())?;
    if settings.len() == 1
        && let Some(setting) = settings.pop()
    {
        write_track(editor, track, setting)?;
        return Ok(Created::nothing());
    }
    editor
        .batch(
            settings
                .into_iter()
                .map(|setting| move |editor: &mut Editor| write_track(editor, track, setting)),
        )
        .map_err(|refusal| refusal.source)?;
    Ok(Created::nothing())
}

/// Écrit un réglage de la piste `track`.
fn write_track(editor: &mut Editor, track: TrackId, setting: TrackSetting) -> Result<(), Error> {
    match setting {
        TrackSetting::Name(name) => editor.rename_track(track, name),
        TrackSetting::Muted(muted) => editor.set_muted(track, muted),
        TrackSetting::Locked(locked) => editor.set_locked(track, locked),
        TrackSetting::Volume(volume) => editor.set_volume(track, volume),
        TrackSetting::Solo(solo) => editor.set_solo(track, solo),
        TrackSetting::Pan(pan) => editor.set_track_pan(track, pan),
        TrackSetting::Duck(duck) => {
            let duck = duck
                .map(|duck| duck.resolve(editor.timeline()))
                .transpose()?;
            editor.set_duck(track, duck)
        }
        TrackSetting::Synthetic(synthetic) => editor.set_synthetic(track, synthetic),
        TrackSetting::Guide(guide) => editor.set_guide(track, guide),
    }
}

/// Écrit `setting` sur le clip `clip`.
///
/// # Errors
///
/// Ce que le domaine refuse : [`Error::UnknownClip`],
/// [`Error::TrackLocked`], et pour la vitesse [`Error::ZeroSpeed`],
/// [`Error::Collision`], la trame, [`Error::TransitionTooLong`] et
/// [`Error::Overflow`] ; pour la vitesse et les fondus,
/// [`Error::FadesTooLong`].
pub(super) fn set_clip(
    editor: &mut Editor,
    clip: ClipId,
    setting: ClipSetting,
) -> Result<Created, Error> {
    match setting {
        ClipSetting::Enabled(enabled) => editor.set_enabled(clip, enabled),
        ClipSetting::Speed(speed) => editor.set_speed(clip, speed),
        ClipSetting::Sound(sound) => editor.set_sound(clip, sound),
        // Un clip inconnu garde le neutre pour base : le domaine le refuse
        // ensuite en `unknown_clip`, comme tout autre réglage.
        ClipSetting::Transform(patch) => transformed(editor, clip, *patch),
        // `follow.rs` les résout toutes avant la commande ; un suivi qui
        // resterait ne poserait que les autres membres.
        ClipSetting::Follow(asked) => transformed(editor, clip, asked.0),
        ClipSetting::Color(patch) => {
            let base = placed(editor, clip).map_or(ColorGrade::NEUTRAL, |c| c.color);
            editor.set_color(clip, patch.over(base))
        }
        ClipSetting::Motion(patch) => {
            let base = placed(editor, clip).map_or(Motion::STILL, |c| c.motion.clone());
            editor.set_motion(clip, patch.over(base))
        }
        ClipSetting::Effects(patch) => {
            let base = placed(editor, clip).map_or(ClipEffects::NEUTRAL, |c| c.effects);
            editor.set_sound(clip, ClipSound::Effects(patch.over(base)))
        }
        ClipSetting::Picture(patch) => {
            let base = pictured(editor, clip);
            editor.set_video_effects(clip, patch.over(base))
        }
        ClipSetting::Key(key) => {
            let base = pictured(editor, clip);
            editor.set_video_effects(clip, VideoEffects { key, ..base })
        }
        ClipSetting::Mask(patch) => {
            let base = pictured(editor, clip);
            let mask = patch.map(|patch| patch.over(base.mask.clone()));
            editor.set_video_effects(clip, VideoEffects { mask, ..base })
        }
        ClipSetting::Reverse(reverse) => editor.set_reverse(clip, reverse),
        ClipSetting::Extensions(effects) => editor.set_extension_effects(clip, effects),
        ClipSetting::Steady(patch) => steadied(editor, clip, patch),
        // Les morceaux de la rampe sont des clips neufs (SV-428).
        ClipSetting::Ramp(ramp) => {
            let pieces = editor.ramp(clip, ramp)?.into_iter().map(Created::clip);
            return Ok(pieces.fold(Created::nothing(), Created::followed_by));
        }
    }?;
    Ok(Created::nothing())
}

/// Les effets de l'image du clip `clip`, neutres s'il n'est pas posé.
fn pictured(editor: &Editor, clip: ClipId) -> VideoEffects {
    placed(editor, clip).map_or(VideoEffects::NEUTRAL, |c| c.video_effects.clone())
}

/// Le clip `clip` tel qu'il est posé, s'il l'est.
fn placed(editor: &Editor, clip: ClipId) -> Option<&Clip> {
    editor.timeline().clip(clip).map(|(_, placed)| placed)
}

/// Écrit `patch` sur la stabilisation de `clip` (SV-522) ; sans lui,
/// l'annulation d'une analyse, arrêtée avant la commande
/// (`steadying.rs`), n'a rien à écrire.
fn steadied(editor: &mut Editor, clip: ClipId, patch: Option<SteadyPatch>) -> Result<(), Error> {
    let Some(patch) = patch else {
        return Ok(());
    };
    let base = placed(editor, clip).map_or(Stabilization::OFF, |c| c.stabilization);
    editor.set_stabilization(clip, patch.over(base))
}

/// Écrit `patch` sur la transformation de `clip`.
fn transformed(editor: &mut Editor, clip: ClipId, patch: TransformPatch) -> Result<(), Error> {
    let base = placed(editor, clip).map_or(Transform::IDENTITY, |c| c.transform.clone());
    editor.set_transform(clip, patch.over(base))
}
