//! Ce qu'un pas d'historique défait : l'opération qui l'a posé, nommée.
//!
//! L'historique ne garde pas les commandes, il garde leurs inverses, et un
//! inverse ne dit pas de quoi il l'est : seize des trente-trois
//! opérations se défont par le même [`Restore`](super::command::Restore),
//! un instantané qui ne distingue pas un `lift` d'un `extract`, et les
//! deux sélections de SV-274 par un groupe d'inverses, qui ne dit pas de
//! quel retrait il vient (`group.rs`). L'étiquette est donc portée par le
//! **pas**, non par la commande : l'appelant de
//! [`History::execute`](super::history::History::execute) *est*
//! l'opération, il la nomme en poussant son inverse, et les
//! implémentations de `Command` n'en savent toujours rien.
//!
//! Une variante par méthode d'écriture publique d'[`Editor`](super::Editor),
//! et l'étiquette suit le pas quand il passe de ce qui est fait à ce qui
//! est défait : refaire un `insert` reste un `insert`. Ce que
//! [`Editor::undo`](super::Editor::undo) rend est le nom de l'opération
//! **défaite**, jamais de l'inverse joué — défaire un `add_track` répond
//! `AddTrack`, et non `RemoveTrack`, qui serait indiscernable d'avoir
//! défait un vrai retrait.

/// L'opération qu'un pas d'historique défait.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditKind {
    /// [`Editor::add_track`](super::Editor::add_track).
    AddTrack,
    /// [`Editor::remove_track`](super::Editor::remove_track).
    RemoveTrack,
    /// [`Editor::rename_track`](super::Editor::rename_track).
    RenameTrack,
    /// [`Editor::set_muted`](super::Editor::set_muted).
    SetMuted,
    /// [`Editor::set_locked`](super::Editor::set_locked).
    SetLocked,
    /// [`Editor::set_volume`](super::Editor::set_volume).
    SetVolume,
    /// [`Editor::set_solo`](super::Editor::set_solo).
    SetSolo,
    /// [`Editor::set_track_pan`](super::Editor::set_track_pan).
    SetPan,
    /// [`Editor::set_duck`](super::Editor::set_duck).
    SetDuck,
    /// [`Editor::set_synthetic`](super::Editor::set_synthetic).
    SetSynthetic,
    /// [`Editor::set_guide`](super::Editor::set_guide) (SV-485).
    SetGuide,
    /// [`Editor::set_master`](super::Editor::set_master) (SV-475).
    SetMaster,
    /// [`Editor::set_transition`](super::Editor::set_transition).
    SetTransition,
    /// [`Editor::remove_transition`](super::Editor::remove_transition).
    RemoveTransition,
    /// [`Editor::add_layer`](super::Editor::add_layer).
    AddLayer,
    /// [`Editor::update_layer`](super::Editor::update_layer).
    UpdateLayer,
    /// [`Editor::remove_layer`](super::Editor::remove_layer).
    RemoveLayer,
    /// [`Editor::add_clip`](super::Editor::add_clip).
    AddClip,
    /// [`Editor::remove_clip`](super::Editor::remove_clip).
    RemoveClip,
    /// [`Editor::link`](super::Editor::link).
    Link,
    /// [`Editor::unlink`](super::Editor::unlink).
    Unlink,
    /// [`Editor::set_enabled`](super::Editor::set_enabled).
    SetEnabled,
    /// [`Editor::set_speed`](super::Editor::set_speed).
    SetSpeed,
    /// [`Editor::set_sound`](super::Editor::set_sound).
    SetSound,
    /// [`Editor::set_transform`](super::Editor::set_transform).
    SetTransform,
    /// [`Editor::set_color`](super::Editor::set_color).
    SetColor,
    /// [`Editor::set_motion`](super::Editor::set_motion).
    SetMotion,
    /// [`Editor::set_reverse`](super::Editor::set_reverse) (SV-428).
    SetReverse,
    /// [`Editor::ramp`](super::Editor::ramp) (SV-428) : un pas, ses cinq
    /// morceaux et ce qu'ils décalent.
    SetRamp,
    /// [`Editor::set_video_effects`](super::Editor::set_video_effects)
    /// (SV-446).
    SetVideoEffects,
    /// [`Editor::set_extension_effects`](super::Editor::set_extension_effects)
    /// (SV-510).
    SetExtensionEffects,
    /// [`Editor::set_stabilization`](super::Editor::set_stabilization)
    /// (SV-522).
    SetStabilization,
    /// [`Editor::insert`](super::Editor::insert).
    Insert,
    /// [`Editor::overwrite`](super::Editor::overwrite).
    Overwrite,
    /// [`Editor::split`](super::Editor::split).
    Split,
    /// [`Editor::trim`](super::Editor::trim).
    Trim,
    /// [`Editor::ripple_delete`](super::Editor::ripple_delete).
    RippleDelete,
    /// [`Editor::lift`](super::Editor::lift).
    Lift,
    /// [`Editor::extract`](super::Editor::extract).
    Extract,
    /// [`Editor::move_clip`](super::Editor::move_clip).
    MoveClip,
    /// [`Editor::slip`](super::Editor::slip).
    Slip,
    /// [`Editor::slide`](super::Editor::slide).
    Slide,
    /// [`Editor::add_marker`](super::Editor::add_marker).
    AddMarker,
    /// [`Editor::remove_marker`](super::Editor::remove_marker).
    RemoveMarker,
    /// [`Editor::add_region`](super::Editor::add_region).
    AddRegion,
    /// [`Editor::remove_region`](super::Editor::remove_region).
    RemoveRegion,
    /// [`Editor::split_all`](super::Editor::split_all) : un geste, un pas,
    /// quel que soit le nombre de pistes coupées.
    SplitAll,
    /// [`Editor::ripple_delete_clips`](super::Editor::ripple_delete_clips).
    RippleDeleteClips,
    /// [`Editor::lift_clips`](super::Editor::lift_clips).
    LiftClips,
    /// [`Editor::batch`](super::Editor::batch) : un lot, un pas, quelles
    /// que soient les opérations qu'il a jouées (SV-403).
    Batch,
    /// [`Editor::annex`](super::Editor::annex) : une écriture du projet
    /// hors de la timeline, que l'appelant décrit et rejoue lui-même — la
    /// recette d'un média généré (SV-513).
    Annex,
    /// [`Editor::nest`](super::Editor::nest) (SV-525).
    Nest,
    /// [`Editor::unnest`](super::Editor::unnest) (SV-525).
    Unnest,
}
