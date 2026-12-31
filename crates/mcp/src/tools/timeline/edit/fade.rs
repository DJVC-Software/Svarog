//! Fondre : `set_transition`, `remove_transition`.
//!
//! Les deux passent par l'[`Editor`], jamais par la piste : c'est lui qui
//! porte l'opération à l'historique, et une écriture faite hors de lui ne
//! se défait pas.
//!
//! **Les deux rendent `Created::nothing()`.** Une transition n'a pas
//! d'identifiant — la coupe la nomme (`items.rs`) —, et il n'y a donc
//! rien à rendre à l'agent de ce qu'il vient d'écrire.
//!
//! **Ce que la pose jette.** [`Editor::set_transition`] rend la
//! transition qu'elle remplace ; la réponse de l'outil n'en dit rien, et
//! c'est voulu : ajouter un champ que deux opérations sur vingt-trois
//! remplissent romprait la forme unique d'`edit/report.rs`. Conséquence
//! nommée : reposer un fondu identique sur la même coupe n'écrit rien, le
//! rang de l'historique ne bouge pas, et seul `timeline_inspect` distingue
//! ce cas d'un non-écrit.
//!
//! **Ce que le retrait ajoute.** [`Editor::remove_transition`] ne refuse
//! rien : une piste inconnue et une coupe nue rendent le même `None`. La
//! frontière les sépare — la piste inconnue est un identifiant que l'agent
//! a inventé, et `remove_track` en fait déjà `unknown_track` pour cette
//! raison-là ; la coupe nue est un état qu'il peut ignorer sans se
//! tromper, et le rang stagnant le lui apprend (`edit/report.rs`).
//!
//! **Ce refus-là sort niché, comme tous les autres de cet outil.** La
//! pré-lecture a lieu dans la fermeture que `ProjectService::command`
//! reçoit (`edit.rs`) : l'agent lit `code: "command"`, puis
//! `unknown_track` sous `details.source`, la forme même de `remove_track`.
//! Le rendre plat demanderait de lire la piste *avant* l'appel à
//! `command`, et donnerait deux formes de refus d'écriture dans le même
//! outil.

use svarog_timeline::{Editor, Error, Transition};

use super::params::Cut;
use super::report::Created;

/// Pose `transition` sur la coupe `cut`, ou remplace celle qui s'y
/// trouve.
///
/// # Errors
///
/// Ce que le domaine refuse du nom de la piste et de la pose :
/// [`Error::UnknownTrack`] si
/// aucune piste ne porte cet identifiant, [`Error::NoCutAt`] si aucun clip
/// ne finit là où le suivant commence, [`Error::EmptyRange`] sur une durée
/// nulle ou négative, [`Error::TransitionTooLong`] si elle excède le plus
/// court des deux clips.
pub(super) fn set(
    editor: &mut Editor,
    cut: &Cut,
    transition: Transition,
) -> Result<Created, Error> {
    let track = cut.track.resolve(editor.timeline())?;
    editor.set_transition(track, cut.at, transition)?;
    Ok(Created::nothing())
}

/// Retire le fondu posé sur la coupe `cut`.
///
/// # Errors
///
/// [`Error::UnknownTrack`] si aucune piste ne porte cet identifiant. Le
/// domaine, lui, ne refuse rien (en-tête du module).
pub(super) fn remove(editor: &mut Editor, cut: &Cut) -> Result<Created, Error> {
    // Avant l'appel : sans cette lecture, la piste inventée et la coupe
    // nue sortiraient toutes deux en succès.
    let track = cut.track.resolve(editor.timeline())?;
    if editor.timeline().track(track).is_none() {
        return Err(Error::UnknownTrack { track });
    }
    editor.remove_transition(track, cut.at);
    Ok(Created::nothing())
}
