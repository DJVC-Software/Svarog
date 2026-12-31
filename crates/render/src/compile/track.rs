//! Les pistes que le compilateur traduit, et ce qu'il refuse encore
//! ([`Unsupported`]) : autant de pistes vidéo, audio et texte qu'on
//! veut, aucune piste de sous-titres. Les refus tombent avant de
//! construire quoi que ce soit — un rendu est entier ou refusé, jamais à
//! moitié —, dans l'ordre d'empilement des pistes. Les transitions ont
//! le leur, prononcé sur la coupe et non sur une pièce (`transitions.rs`).

use svarog_media::MediaIndex;
use svarog_timeline::{Clip, MediaId, TimeRange, Timecode, Timeline, Track, TrackKind};

use crate::domain::{Error, Unsupported};

/// Les pistes vidéo de `timeline`, **du fond vers le haut** : l'ordre
/// d'empilement du domaine, où la première piste est au fond
/// (`Timeline::tracks`), et celui où `compose.rs` les pose l'une sur
/// l'autre (SV-401).
///
/// Une piste texte passe : ses calques se posent sur l'image montée et
/// n'ont pas de branche à eux, si bien que ce sont `text/stack.rs` et
/// `text.rs` qui les lisent.
///
/// # Errors
///
/// [`Error::Unsupported`] dès qu'une piste est de sous-titres ;
/// [`Error::NoVideoTrack`] sans aucune piste vidéo.
pub(super) fn video_tracks(timeline: &Timeline) -> Result<Vec<&Track>, Error> {
    let mut videos = Vec::new();
    for track in timeline.tracks() {
        match track.kind() {
            TrackKind::Video => videos.push(track),
            // Le son d'une piste audio entre au mélange (`audio.rs`),
            // les calques d'une piste texte se posent sur l'image montée
            // (`text.rs`) : ni l'une ni l'autre n'a de branche vidéo.
            TrackKind::Audio | TrackKind::Text => {}
            TrackKind::Subtitle => {
                return Err(Error::Unsupported {
                    what: Unsupported::Subtitles,
                });
            }
        }
    }
    if videos.is_empty() {
        return Err(Error::NoVideoTrack);
    }
    Ok(videos)
}

/// `track` montre-t-elle une image sur l'une de `pieces` ? Une piste
/// supérieure qui n'en montre aucune — vide, muette, clips désactivés,
/// ou clips hors de la fenêtre rendue — n'est pas montée du tout : elle
/// ne couvrirait rien, et un montage d'une seule piste vidéo utile garde
/// ainsi le graphe d'avant SV-401.
pub(super) fn shows(track: &Track, pieces: &[TimeRange]) -> bool {
    pieces
        .iter()
        .any(|piece| clip_at(track, piece.start()).is_some())
}

/// Les pistes de `timeline` dont le son entre au mélange, dans l'ordre
/// d'empilement : celles dont au moins un clip actif porte un média qui
/// a du son. Vide, la sortie audio du graphe est du silence.
///
/// Une piste muette n'en est jamais : ses clips sont des trous
/// ([`clip_at`]). Une piste hors solo quand une autre y est non plus
/// (SV-413, [`Timeline::heard`]) : son image reste montrée, seul son son
/// quitte le mélange.
///
/// # Errors
///
/// [`Error::UnknownMedia`] si un clip nomme un média que l'index ne
/// connaît pas — une piste ne se tait pas parce qu'un fichier manque.
pub(super) fn sounding<'a>(
    timeline: &'a Timeline,
    media: &MediaIndex,
    pieces: &[TimeRange],
) -> Result<Vec<&'a Track>, Error> {
    let mut sounding = Vec::new();
    for track in timeline.tracks() {
        if !timeline.heard(track) {
            continue;
        }
        let mut sounds = false;
        for piece in pieces {
            let Some(clip) = clip_at(track, piece.start()) else {
                continue;
            };
            // Jamais de court-circuit : un média inconnu se refuse, que
            // la piste sonne déjà ou non.
            sounds |= has_sound(media, clip.media)?;
        }
        if sounds {
            sounding.push(track);
        }
    }
    Ok(sounding)
}

/// Le média `id` porte-t-il du son ?
///
/// # Errors
///
/// [`Error::UnknownMedia`] si l'index ne le connaît pas.
pub(super) fn has_sound(media: &MediaIndex, id: MediaId) -> Result<bool, Error> {
    let known = media.media_ref(id).ok_or(Error::UnknownMedia { id })?;
    Ok(known.audio_channels > 0)
}

/// Le clip de `track` qui joue en `at`, le début d'une pièce, s'il y en
/// a un : `None` est un trou, à rendre en noir et en silence.
///
/// Un clip désactivé occupe sa place sans sortir au rendu, et une piste
/// muette ne sort rien : l'un et l'autre sont des trous. Le clip lu au
/// début du segment le couvre entier — les bornes des segments sont
/// celles des clips actifs ([`Timeline::segments`]) —, donc aussi toute
/// pièce taillée dedans (`window.rs`).
///
/// Les transitions ne se jugent pas ici : leur refus se prononce sur la
/// coupe, avant tout nœud (`transitions.rs`). Le début d'une pièce
/// retaillée n'est pas celui de la coupe, et [`Track::transition_at`]
/// compare sa clé par égalité exacte : jugé ici, un fondu disparaîtrait
/// en silence dès qu'une fenêtre ne tomberait pas pile dessus.
pub(super) fn clip_at(track: &Track, at: Timecode) -> Option<&Clip> {
    if track.muted {
        return None;
    }
    track.clip_at(at).filter(|clip| clip.enabled)
}

#[cfg(test)]
mod tests;
