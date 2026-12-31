//! Le contrôle du mix (SV-450) : les erreurs qu'un épisode court refait
//! toujours, trouvées avant l'export, chacune avec son début, sa fin, et
//! la piste ou les clips en cause.
//!
//! **Deux moitiés.** [`check_mix`] lit la timeline seule : deux voix qui
//! se chevauchent, un blanc au milieu du dialogue, une musique qui ne
//! baisse pas assez sous la voix, un bruitage loin de son marqueur.
//! [`level_alerts`] lit ce que le rendu réel du mix a mesuré
//! ([`MixLevels`]) : la sonie intégrée hors de la cible, et chaque
//! passage où la crête vraie dépasse le plafond. Le domaine ne rend rien
//! et ne mesure rien : c'est l'adaptateur qui fait rendre le son et le
//! fait mesurer par `ebur128`.
//!
//! **Le rôle d'une piste se lit, il ne se déclare pas** ([`Role`]) : la
//! piste qui baisse sous une autre est une musique, celle sous laquelle
//! une autre baisse est une voix, et sinon le début de son nom le dit
//! (« Voix A », « Musique », « Bruitages »). Seules comptent les pistes
//! de son qu'on entend, et leurs clips actifs.
//!
//! **Les seuils sont des réglages** ([`MixThresholds`]) : l'appelant les
//! donne, et leurs valeurs par défaut sont celles des réseaux courts.

mod effects;
mod levels;
mod music;
mod roles;
#[cfg(test)]
mod tests;
mod voices;

use crate::error::Error;
use crate::ids::{ClipId, LayerId, TrackId};
use crate::range::TimeRange;
use crate::timecode::Timecode;
use crate::timeline::Timeline;
use crate::track::Track;

pub use levels::{MixLevels, PEAK_FRAME, level_alerts};
pub use roles::Role;

/// Les seuils du contrôle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MixThresholds {
    /// Le plus long blanc admis entre deux répliques : 0,4 s.
    pub gap: Timecode,
    /// La sonie intégrée visée, en dixièmes de LUFS : −140.
    pub loudness_target: i32,
    /// L'écart admis autour de la cible, en dixièmes de LU : 10.
    pub loudness_tolerance: i32,
    /// La crête vraie à ne pas dépasser, en dixièmes de dBTP : −10.
    pub true_peak_ceiling: i32,
    /// De combien la musique doit au moins baisser sous la voix, en
    /// décibels : [`Duck::DEFAULT_DEPTH`](crate::Duck::DEFAULT_DEPTH), la
    /// baisse d'un ducking posé par défaut.
    pub music_drop: i32,
    /// Le plus grand écart admis entre un bruitage et son marqueur :
    /// 40 ms.
    pub effect_offset: Timecode,
    /// Jusqu'où un marqueur est celui d'un bruitage : 0,5 s de son début.
    /// Au-delà, le bruitage n'a pas de marqueur et rien ne se juge.
    pub effect_reach: Timecode,
}

impl Default for MixThresholds {
    fn default() -> Self {
        let tenths = |num| Timecode::new(num, 100).unwrap_or(Timecode::ZERO);
        Self {
            gap: tenths(40),
            loudness_target: -140,
            loudness_tolerance: 10,
            true_peak_ceiling: -10,
            music_drop: crate::Duck::DEFAULT_DEPTH.value(),
            effect_offset: tenths(4),
            effect_reach: tenths(50),
        }
    }
}

/// Ce qu'une alerte reproche.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Defect {
    /// Deux clips de voix, sur deux pistes, s'entendent en même temps.
    VoiceOverlap,
    /// Un blanc plus long que [`MixThresholds::gap`] entre deux répliques.
    DialogueGap,
    /// La sonie intégrée du mix, hors de la cible.
    Loudness {
        /// Mesurée, en dixièmes de LUFS.
        measured: i32,
    },
    /// La crête vraie du passage, au-delà du plafond.
    TruePeak {
        /// La plus haute du passage, en dixièmes de dBTP.
        measured: i32,
    },
    /// Une musique qui ne baisse pas assez sous la voix.
    MusicNotDucked {
        /// De combien elle baisse, en décibels.
        drop: i32,
    },
    /// Un titre posé sur une zone à éviter, le sujet du plan (SV-478).
    TextOverSubject {
        /// Le titre.
        layer: LayerId,
    },
    /// Les sous-titres incrustés posés sur une zone à éviter (SV-478).
    SubtitlesOverSubject,
    /// Un bruitage trop loin de son marqueur.
    EffectOffMarker {
        /// Le début du bruitage moins l'instant du marqueur : négatif s'il
        /// arrive en avance.
        offset: Timecode,
    },
}

/// Une alerte : ce qu'elle reproche, quand, et à quoi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Alert {
    /// Ce qu'elle reproche.
    pub defect: Defect,
    /// Le passage en cause, sur la timeline.
    pub range: TimeRange,
    /// Les pistes en cause ; aucune pour la sonie du mix entier.
    pub tracks: Vec<TrackId>,
    /// Les clips en cause ; aucun pour une mesure du mix.
    pub clips: Vec<ClipId>,
}

/// Un clip actif d'une piste entendue, à sa place sur la timeline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Placed {
    track: TrackId,
    clip: ClipId,
    span: TimeRange,
}

/// Les alertes que la timeline seule permet de lever, par instant de
/// début.
///
/// # Errors
///
/// [`Error::Overflow`] si une borne de clip sort de l'étendue des
/// instants.
pub fn check_mix(timeline: &Timeline, thresholds: &MixThresholds) -> Result<Vec<Alert>, Error> {
    let voices = placed(timeline, Role::Voice)?;
    let mut alerts = voices::overlaps(&voices)?;
    alerts.extend(voices::gaps(&voices, thresholds.gap)?);
    alerts.extend(music::undercut(timeline, &voices, thresholds.music_drop)?);
    alerts.extend(effects::astray(
        timeline,
        &placed(timeline, Role::Effects)?,
        thresholds,
    )?);
    alerts.sort_by_key(|alert| (alert.range.start(), alert.range.end()));
    Ok(alerts)
}

/// Les clips actifs des pistes entendues de rôle `role`, par début.
fn placed(timeline: &Timeline, role: Role) -> Result<Vec<Placed>, Error> {
    let mut placed = Vec::new();
    let tracks = timeline.tracks().iter();
    let cast = |track: &&Track| timeline.exported(track) && Role::of(timeline, track) == Some(role);
    for track in tracks.filter(cast) {
        for clip in track.clips().values().filter(|clip| clip.enabled) {
            placed.push(Placed {
                track: track.id(),
                clip: clip.id,
                span: clip.timeline_range()?,
            });
        }
    }
    placed.sort_by_key(|one| one.span.start());
    Ok(placed)
}

/// `[start, end)`, `None` s'il est vide.
fn between(start: Timecode, end: Timecode) -> Result<Option<TimeRange>, Error> {
    if end <= start {
        return Ok(None);
    }
    TimeRange::new(start, end.checked_sub(start)?).map(Some)
}
