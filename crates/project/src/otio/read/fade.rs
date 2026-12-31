//! Les fondus d'un montage relu : posés par le domaine, un par un.
//!
//! **OTIO et le montage ne placent pas une transition au même endroit.** OTIO
//! l'écrit comme un enfant de la piste, entre deux items quelconques — y
//! compris en tête de piste, ou juste avant un trou : c'est la forme normale
//! d'un fondu d'entrée depuis le noir et d'un fondu de sortie vers le noir, et
//! le format la prévoit explicitement (`NeighborGapPolicy.around_transitions`).
//! Le montage, lui, ne porte une transition que sur une **coupe** — un clip qui
//! finit là, un clip qui y commence — et d'une durée que les deux portent
//! ([`Track::set_transition`]).
//!
//! Monter la piste avec ses fondus ferait donc refuser **tout le montage** pour
//! un seul fondu que le domaine ne peut pas porter. D'où cette passe : le
//! montage entre d'abord sans aucun fondu, puis chacun se pose séparément et
//! c'est le domaine qui juge. Ce qu'il refuse est nommé dans `dropped` à la
//! place que le fichier lui donne, dans ses propres mots — aucune de ses règles
//! n'est recopiée ici.
//!
//! **La seule écriture du domaine que cet import s'autorise.**
//! [`Track::set_transition`] ne tire aucun identifiant du générateur, et c'est
//! ce qui la distingue d'`add_track` et d'`add_clip`, que `stored.rs` refuse
//! pour cette raison. Elle ne peut pas non plus rendre un montage invalide :
//! elle applique sa règle avant d'écrire.
//!
//! Les fondus d'une piste arrivent par la coupe que le curseur leur a donnée
//! (`track.rs`), une par fondu : deux fondus sur une même coupe sont déjà un
//! refus là-bas, où la place du second est connue.

use std::collections::BTreeMap;

use svarog_timeline::{Timecode, Timeline, Track, TrackId, Transition};

use super::dropped::Dropped;

/// Un fondu lu, et la place que le fichier lui donne.
#[derive(Debug, Clone)]
pub(super) struct Fade {
    /// Le fondu : sa forme, et la durée que ses deux décalages font.
    pub(super) fade: Transition,
    /// Son endroit dans le document, retenu pour le rapport — le domaine ne le
    /// connaît pas, il ne connaît que la coupe.
    pub(super) place: String,
}

/// Les fondus d'une piste, par la coupe où le curseur les a posés.
pub(super) type Fades = BTreeMap<Timecode, Fade>;

/// Pose sur `timeline` les fondus de chaque piste, et nomme dans `dropped` ceux
/// que le domaine refuse.
///
/// `fades` suit l'ordre des pistes du montage, qui est celui de sa forme écrite
/// (`timeline/serialize.rs` relit `tracks` dans l'ordre) et donc celui où
/// `root.rs` les a assemblées.
pub(super) fn set(timeline: &mut Timeline, fades: Vec<Fades>, dropped: &mut Vec<Dropped>) {
    let ids: Vec<TrackId> = timeline.tracks().iter().map(Track::id).collect();
    for (id, carried) in ids.into_iter().zip(fades) {
        // Jamais `None` : l'identifiant vient d'être lu sur cette timeline.
        if let Some(track) = timeline.track_mut(id) {
            lay(track, carried, dropped);
        }
    }
}

/// Pose les fondus de `track`, chacun jugé par le domaine.
fn lay(track: &mut Track, fades: Fades, dropped: &mut Vec<Dropped>) {
    for (at, carried) in fades {
        // La coupe ne porte rien encore : `set_transition` ne peut pas rendre
        // `Ok(Some(_))`, et il n'y a donc pas de fondu remplacé à nommer.
        if let Err(source) = track.set_transition(at, carried.fade) {
            dropped.push(Dropped::fade(&carried.place, source));
        }
    }
}
