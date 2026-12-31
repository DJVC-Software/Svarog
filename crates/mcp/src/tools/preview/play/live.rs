//! Ce que la fenêtre mixe elle-même, et ce qui reste au serveur (SV-469).
//!
//! **La fenêtre mixe en direct** les clips qui sonnent tels que leur
//! source le donne : volume, panoramique, fondus d'entrée et de sortie,
//! gain, muet et solo de la piste, à vitesse ×1. Elle lit leurs sources
//! décodées une fois en PCM 48 kHz (`sources.rs`), et rien ne se rend
//! quand on touche un volume, un fondu, ou qu'on déplace un clip.
//!
//! **Le reste se rend ici, et ce clip seulement** : un clip à effets, à
//! une autre vitesse, lu à l'envers, ou sur une piste qui baisse sous une
//! autre (ducking) ou qui porte un fondu croisé. Ces clips se rendent
//! ensemble, en un son à part (la « tige »), d'une timeline qui ne garde
//! qu'eux : les clips mixés en direct en sont ôtés, si bien qu'y toucher
//! ne change pas l'empreinte de la tige, et ne la rend pas de nouveau.
//!
//! **Le ducking lit la voix** : les plateaux d'une piste qui baisse se
//! tirent des clips de la piste qui parle (`render/compile/duck.rs`).
//! Ceux-là restent donc dans la tige, au volume nul : ils y font baisser
//! la musique sans s'y entendre, la fenêtre les mixant elle-même.
//!
//! La règle est la même des deux côtés : la fenêtre ne mixe pas en direct
//! ce qu'elle dit rendu par le serveur (`review/src/domain/live`).

use std::collections::BTreeSet;

use serde_json::Value;
use svarog_media::MediaIndex;
use svarog_timeline::{Clip, ClipId, Master, MediaId, Timeline, Track, TrackId, Volume};

/// Pourquoi un clip se rend par le serveur plutôt qu'en direct.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Reason {
    /// Ses effets du son : égaliseur, compresseur, réduction de bruit.
    Effects,
    /// Une vitesse autre que ×1.
    Speed,
    /// Lu à l'envers.
    Reverse,
    /// Sa piste baisse sous une autre.
    Ducking,
    /// Sa piste porte un fondu croisé, que `acrossfade` mêle.
    Transition,
}

impl Reason {
    /// Le nom que la réponse écrit.
    pub(super) const fn name(self) -> &'static str {
        match self {
            Self::Effects => "effects",
            Self::Speed => "speed",
            Self::Reverse => "reverse",
            Self::Ducking => "ducking",
            Self::Transition => "transition",
        }
    }
}

/// Le partage d'un montage entre la fenêtre et le serveur.
pub(super) struct Split {
    /// Les médias des clips mixés en direct, chacun une fois.
    pub(super) sources: Vec<MediaId>,
    /// Les clips rendus par le serveur, et pourquoi, dans l'ordre des
    /// pistes puis du temps.
    pub(super) fallback: Vec<(ClipId, Reason)>,
    /// La timeline de leur son ; `None` quand tout se mixe en direct.
    pub(super) stem: Option<Timeline>,
}

/// Le partage de `timeline`, écrite en `written`, ses médias lus dans
/// `media`.
///
/// # Errors
///
/// La timeline écrite ne se relit pas : la tige en est une copie.
pub(super) fn split(
    (timeline, written): (&Timeline, &Value),
    media: &MediaIndex,
) -> Result<Split, serde_json::Error> {
    let mut sources = BTreeSet::new();
    let mut fallback = Vec::new();
    let mut live = Vec::new();
    for track in timeline.tracks() {
        let heard = timeline.heard(track);
        for clip in track.clips().values() {
            if !heard || !sounds(clip, media) {
                live.push(clip.id);
                continue;
            }
            if let Some(why) = reason(track, clip) {
                fallback.push((clip.id, why));
            } else {
                sources.insert(clip.media);
                live.push(clip.id);
            }
        }
    }
    let stem = if fallback.is_empty() {
        None
    } else {
        Some(stem(
            timeline,
            serde_json::from_value(written.clone())?,
            &live,
        ))
    };
    Ok(Split {
        sources: sources.into_iter().collect(),
        fallback,
        stem,
    })
}

/// Le clip sonne-t-il : actif, pas figé, et son média a du son.
fn sounds(clip: &Clip, media: &MediaIndex) -> bool {
    let heard = media
        .media_ref(clip.media)
        .is_some_and(|known| known.audio_channels > 0);
    clip.enabled && !clip.freeze && heard
}

/// Pourquoi `clip`, sur `track`, ne se mixe pas en direct ; `None` s'il
/// le peut.
pub(super) fn reason(track: &Track, clip: &Clip) -> Option<Reason> {
    if track.duck.is_some() {
        return Some(Reason::Ducking);
    }
    if !track.transitions().is_empty() {
        return Some(Reason::Transition);
    }
    if !clip.effects.is_neutral() {
        return Some(Reason::Effects);
    }
    if clip.speed.num() != i64::from(clip.speed.den().get()) {
        return Some(Reason::Speed);
    }
    clip.reverse.then_some(Reason::Reverse)
}

/// `copy`, une copie de `timeline`, sans les clips `live`, sauf ceux
/// d'une piste sous laquelle une autre baisse, gardés au volume nul pour
/// ses plateaux.
fn stem(timeline: &Timeline, mut stem: Timeline, live: &[ClipId]) -> Timeline {
    let voices: BTreeSet<TrackId> = timeline
        .tracks()
        .iter()
        .filter_map(|track| track.duck.map(|duck| duck.under))
        .collect();
    // Le gain du master se pose sur le mix entier, dans la fenêtre comme
    // à l'export (SV-475) : posé aussi sur la tige, il s'entendrait deux
    // fois.
    stem.set_master(Master::OFF);
    for id in live {
        let Some(mut clip) = stem.remove_clip(*id) else {
            continue;
        };
        let Some((track, _)) = timeline.clip(*id) else {
            continue;
        };
        if voices.contains(&track) {
            clip.volume = Volume::new(0).unwrap_or(clip.volume);
            // Reposé là d'où il vient, il y tient : rien d'autre n'a bougé.
            let _ = stem.add_clip(track, clip);
        }
    }
    stem
}

#[cfg(test)]
mod tests;
