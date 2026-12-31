//! Un projet écrit sur le disque, pour les tests qu'une timeline vide ne
//! suffit pas à jouer.
//!
//! `project_new` ouvre une timeline sans piste, et y poser deux clips
//! demanderait `media_import`, donc ffmpeg. Un fichier `.svarog` écrit
//! directement porte la coupe sans rien sonder : l'index des médias est
//! **vide**, les clips nomment des médias qu'aucune entrée ne porte, ce que
//! l'ouverture rapporte au lieu de refuser (`project/io/load.rs`). C'est le
//! seul chemin du dépôt par lequel une **vraie session** atteigne deux clips
//! adjacents — donc une coupe, donc un fondu à poser — sans ffmpeg.
//!
//! Écrit ici et non dans chaque module de tests : deux d'entre eux en
//! avaient la même copie, et le jour où l'ouverture d'un projet sans média
//! cessera d'être tolérée, elles seraient tombées séparément.

use std::error::Error as StdError;
use std::path::Path;

use svarog_project::{Project, ProjectMeta, save};
use svarog_timeline::{Timecode, Timeline, fixtures};

/// L'instant de la coupe qu'[`with_a_bare_cut`] écrit, dans la forme que
/// les outils lisent.
pub(crate) const CUT: &str = "2/1";

/// Écrit en `path` un projet à deux clips bout à bout sur « V1 », coupe nue
/// en 2 s, l'entrant lisant sa source depuis 1 s.
///
/// **Le point d'entrée est ce qui distingue cette timeline de
/// `fixtures::simple_cut`,** et c'est ce qui compte pour un fondu : le
/// mélange est à cheval sur la coupe et prend donc à l'entrant du matériau
/// *avant* son point d'entrée. Une source lue depuis zéro n'en a aucun, et
/// `compile` refuse alors `transition_without_handle` — un fondu posé sur
/// `simple_cut` est une configuration qu'aucun rendu n'accepterait. Ici
/// cette impossibilité-là est levée ; ce qui reste dépend de la durée des
/// médias, qu'aucun index ne porte dans un projet écrit ainsi.
///
/// `fixtures::with_transition` est exactement cette timeline **plus** un
/// fondu sur sa coupe ; le retirer la rend à sa coupe nue sans écrire une
/// troisième fois une géométrie que le domaine tient déjà.
///
/// # Errors
///
/// Celle de la fixture, celle de l'écriture du fichier, ou une timeline
/// dont la piste attendue manque.
pub(crate) fn with_a_bare_cut(path: &Path) -> Result<(), Box<dyn StdError>> {
    let mut timeline = fixtures::with_transition()?;
    let track = timeline
        .tracks()
        .first()
        .ok_or("timeline de fixture sans piste")?
        .id();
    timeline
        .track_mut(track)
        .ok_or("piste absente de la timeline de fixture")?
        .remove_transition(Timecode::new(2, 1)?);
    timeline.check_invariants()?;
    with_a_handle(&timeline)?;
    written(path, "Coupe", timeline)
}

/// Écrit en `path` un projet nommé `name` qui porte `timeline`, et un index
/// des médias vide : ses clips nomment des médias qu'aucune entrée ne
/// porte (en-tête du module).
///
/// # Errors
///
/// Celle de l'écriture du fichier.
pub(crate) fn written(
    path: &Path,
    name: &str,
    timeline: Timeline,
) -> Result<(), Box<dyn StdError>> {
    let metadata = ProjectMeta {
        name: name.to_owned(),
        created_at: 1_700_000_000,
        modified_at: 1_700_000_000,
        app_version: "0.0.0".to_owned(),
    };
    save(&Project::new(metadata, timeline), path)?;
    Ok(())
}

/// Refuse une timeline dont l'entrant de la coupe lit sa source depuis
/// zéro : elle n'a pas de quoi fondre.
///
/// La promesse du module, tenue plutôt qu'écrite. Sans elle, ramener la
/// fixture à `simple_cut` rendrait les tests du fondu silencieusement
/// inutiles : leurs moteurs sont scriptés, rien n'y compile, et la
/// configuration mesurée redeviendrait une configuration que le rendu
/// refuse. La poignée du sortant, elle, dépend de la durée de son média —
/// hors de portée d'un projet écrit sans index.
fn with_a_handle(timeline: &Timeline) -> Result<(), Box<dyn StdError>> {
    let track = timeline
        .tracks()
        .first()
        .ok_or("timeline de fixture sans piste")?;
    let incoming = track
        .clips()
        .values()
        .nth(1)
        .ok_or("piste à un seul clip : aucune coupe")?;
    if incoming.source.start() <= Timecode::new(0, 1)? {
        return Err("l'entrant lit sa source depuis zéro : aucune poignée à gauche".into());
    }
    Ok(())
}
