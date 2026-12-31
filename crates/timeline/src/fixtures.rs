//! Les timelines de référence : ce sur quoi le rendu, le projet et le
//! serveur MCP se testent, construites en code par les mêmes écritures que
//! les opérations et prouvées par [`Timeline::check_invariants`].
//!
//! Derrière la feature `fixtures`, ou en test du crate : du code de test
//! dans la bibliothèque, compilé sur demande seulement. Aucun média
//! n'existe, les clips nomment le leur par identifiant, comme la timeline
//! de référence de la sérialisation (`timeline/reference.rs`). Toutes les
//! fixtures partagent les mêmes réglages — 1080p à 25 i/s sur une base de
//! 48 kHz — et des clips simples : source depuis zéro, vitesse normale,
//! actifs. Chacune est déterministe : construite deux fois, elle porte les
//! mêmes identifiants. Les pièces communes — réglages, clips, la coupe, la
//! piste de titres — vivent dans `parts`. Le domaine expose aussi un
//! exemplaire de chaque variante d'[`Error`] ([`errors()`]) : ce sur quoi la
//! table des codes du serveur MCP (ADR 0007) se prouve exhaustive.

use crate::error::Error;
use crate::timecode::Timecode;
use crate::timeline::Timeline;
use crate::track::TrackKind;
use crate::transition::{Transition, TransitionKind};

use self::parts::{clip, cut, cut_from, seconds, timeline, titles};

mod errors;
mod parts;

pub use self::errors::errors;

/// Deux clips bout à bout sur une piste vidéo.
///
/// Durée : 5 s. Une piste `Video` « V1 » ; un clip de 2 s en `[0, 2)`, un
/// clip de 3 s en `[2, 5)`, chacun d'un média à lui ; une coupe en 2 s,
/// sans transition.
///
/// # Errors
///
/// Aucune par construction ; le `Result` est celui des écritures de la
/// timeline, que la fixture rejoue au lieu de les contourner.
pub fn simple_cut() -> Result<Timeline, Error> {
    let mut timeline = timeline()?;
    cut(&mut timeline)?;
    timeline.check_invariants()?;
    Ok(timeline)
}

/// [`simple_cut`] avec un fondu enchaîné sur la coupe, et le matériau
/// qu'il réclame.
///
/// Durée : 5 s. La piste « V1 » et ses deux clips de [`simple_cut`], et un
/// `CrossFade` d'une demi-seconde sur la coupe en 2 s : de 1,75 s à
/// 2,25 s, les deux clips se mélangent
/// ([`Transition::footprint`](crate::Transition::footprint)).
///
/// **Une seule différence avec [`simple_cut`] du côté des clips** :
/// l'entrant lit sa source depuis 1 s, non depuis zéro — le mélange
/// prend un quart de seconde de source **avant** son point d'entrée, et
/// une source qui commence à zéro n'en a pas.
///
/// # Errors
///
/// Aucune par construction ; le `Result` est celui des écritures de la
/// timeline, que la fixture rejoue au lieu de les contourner.
pub fn with_transition() -> Result<Timeline, Error> {
    let mut timeline = timeline()?;
    let video = cut_from(&mut timeline, seconds(1)?)?;
    let fade = Transition {
        kind: TransitionKind::CrossFade,
        duration: Timecode::new(1, 2)?,
    };
    timeline
        .track_mut(video)
        .ok_or(Error::UnknownTrack { track: video })?
        .set_transition(seconds(2)?, fade)?;
    timeline.check_invariants()?;
    Ok(timeline)
}

/// [`simple_cut`] et une piste de titres au-dessus.
///
/// Durée : 5 s. La piste « V1 » et ses deux clips de [`simple_cut`], puis
/// une piste `Text` « Titres » avec deux calques alignés sur la coupe : un
/// titre centré en `[0, 2)` et un tiers inférieur contouré en `[2, 5)`.
///
/// # Errors
///
/// Aucune par construction ; le `Result` est celui des écritures de la
/// timeline, que la fixture rejoue au lieu de les contourner.
pub fn with_text_layers() -> Result<Timeline, Error> {
    let mut timeline = timeline()?;
    cut(&mut timeline)?;
    titles(&mut timeline)?;
    timeline.check_invariants()?;
    Ok(timeline)
}

/// Vidéo, voix et titres : la forme d'une vidéo localisée.
///
/// Durée : 5 s. Trois pistes, dans l'ordre d'empilement : `Video` « V1 »
/// avec les deux clips de [`simple_cut`] ; `Audio` « A1 » avec un seul clip
/// de 5 s en `[0, 5)`, une voix qui traverse la coupe ; `Text` « Titres »
/// avec les deux calques de [`with_text_layers`].
///
/// # Errors
///
/// Aucune par construction ; le `Result` est celui des écritures de la
/// timeline, que la fixture rejoue au lieu de les contourner.
pub fn multitrack() -> Result<Timeline, Error> {
    let mut timeline = timeline()?;
    cut(&mut timeline)?;
    let audio = timeline.add_track(TrackKind::Audio, "A1")?;
    let voice = clip(&mut timeline, seconds(0)?, seconds(5)?)?;
    timeline.add_clip(audio, voice)?;
    titles(&mut timeline)?;
    timeline.check_invariants()?;
    Ok(timeline)
}

/// `n` clips contigus sur une piste vidéo : la matière des bancs et du
/// budget « < 1 ms par opération sur 10 000 clips ».
///
/// Durée : `n` s. Une piste `Video` « V1 » ; le clip `i` dure une seconde
/// en `[i, i + 1)`, d'un média à lui, sans transition ni trou. Vide pour
/// `n = 0`.
///
/// # Errors
///
/// [`Error::Overflow`] si `n` secondes sortent de l'étendue de
/// [`Timecode`] ; rien pour les tailles d'un banc.
pub fn large(n: usize) -> Result<Timeline, Error> {
    let mut timeline = timeline()?;
    let video = timeline.add_track(TrackKind::Video, "V1")?;
    let one = seconds(1)?;
    let mut at = seconds(0)?;
    for _ in 0..n {
        let tile = clip(&mut timeline, at, one)?;
        timeline.add_clip(video, tile)?;
        at = at.checked_add(one)?;
    }
    timeline.check_invariants()?;
    Ok(timeline)
}

#[cfg(test)]
mod tests;
