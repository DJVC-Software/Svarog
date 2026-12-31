//! Replacer un clip sans rien retirer ni rien ajouter : le déplacer
//! (`move_clip`), faire glisser sa source sous sa place (`slip`), le faire
//! glisser entre ses deux voisins (`slide`).
//!
//! Aucune des trois ne ripple : rien ne recule ni n'avance hors des clips
//! qu'elle nomme, et chacune tient en un nombre fixe d'écritures de
//! `clips`, O(log n). Un déplacement pose le clip ailleurs, sur sa piste
//! ou sur une autre, et refuse un clip sur le chemin
//! ([`Error::Collision`](crate::Error::Collision)) ou une piste dont la
//! nature ne joue pas son média
//! ([`Error::WrongTrackKind`](crate::Error::WrongTrackKind)) ; un slip
//! change la partie du média que le clip joue, ni sa place ni sa durée ;
//! un slide décale le clip entre ses voisins, le précédent étendu et le
//! suivant rogné d'autant, la durée de la piste inchangée. Comme `trim`,
//! la source de ce qui s'étend est bornée par le média que l'appelant
//! passe : un [`MediaLookup`](crate::MediaLookup) pour `slip` et
//! `move_clip`, un [`MediaCatalog`](crate::MediaCatalog) pour les voisins
//! de `slide`. Un déplacement ou un slip d'un clip lié (`links`) déplace
//! ou glisse ses membres du même écart ; un slide ne touche que les trois
//! clips qu'il nomme. Tout est jugé avant la première écriture ; rien
//! n'est écrit sur refus. La propriété — invariants tenus, seuls les clips
//! nommés bougent, la durée d'une piste constante après un slide — se
//! tient sous `proptest` (`property`).

use crate::ids::TrackId;
use crate::timecode::Timecode;

mod move_clip;
#[cfg(test)]
mod property;
mod slide;
mod slip;
#[cfg(test)]
mod tests;

/// Où déplacer un clip : la piste et l'instant. Une structure et non deux
/// paramètres : avec le clip et son média, l'opération en aurait cinq,
/// `self` compris, et `clippy.toml` en admet quatre (docs/INGENIERIE.md
/// § 3.2), comme `Insertion` et `Trim`.
///
/// ```
/// use std::num::NonZeroU32;
///
/// use svarog_timeline::{
///     Clip, Error, FrameRate, MediaRef, Move, TimeRange, Timecode, Timeline, TimelineSettings,
///     TrackKind,
/// };
///
/// # fn main() -> Result<(), Error> {
/// let time_base = NonZeroU32::new(48_000).ok_or(Error::ZeroDenominator)?;
/// let settings = TimelineSettings::new(time_base, FrameRate::FPS_25, (1_920, 1_080))?;
/// let mut timeline = Timeline::new(settings);
/// let lower = timeline.add_track(TrackKind::Video, "V1")?;
/// let upper = timeline.add_track(TrackKind::Video, "V2")?;
/// let audio = timeline.add_track(TrackKind::Audio, "A1")?;
/// // Deux secondes d'un média muet, posées à zéro sur V1.
/// let media = MediaRef {
///     id: timeline.fresh()?,
///     duration: Timecode::new(10, 1)?,
///     has_video: true,
///     audio_channels: 0,
///     frame_rate: Some(FrameRate::FPS_25),
/// };
/// let zero = Timecode::new(0, 1)?;
/// let two_seconds = TimeRange::new(zero, Timecode::new(2, 1)?)?;
/// let clip = Clip::new(timeline.fresh()?, &media, two_seconds, zero)?;
/// timeline.add_clip(lower, clip.clone())?;
/// // Sur V2, à 5 s : V1 ne le porte plus, sa source n'a pas changé.
/// let at = Timecode::new(5, 1)?;
/// timeline.move_clip(clip.id, Move { track: upper, at }, &media)?;
/// assert_eq!(timeline.clips_at(zero).count(), 0);
/// let (track, moved) = timeline.clips_at(at).next().ok_or(Error::NoClipAt { track: upper, at })?;
/// assert_eq!((track.id(), moved.id, moved.source), (upper, clip.id, two_seconds));
/// // Une piste audio ne joue pas un média muet : refus, rien n'a bougé.
/// let refused = timeline.move_clip(clip.id, Move { track: audio, at }, &media);
/// assert!(matches!(refused, Err(Error::WrongTrackKind { .. })));
/// assert_eq!(timeline.clips_at(at).count(), 1);
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Move {
    /// Piste qui reçoit le clip : la sienne ou une autre.
    pub track: TrackId,
    /// Instant où le clip commence après le déplacement.
    pub at: Timecode,
}
