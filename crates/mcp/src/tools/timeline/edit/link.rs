//! Lier et délier : `link`, `unlink` (SV-272).
//!
//! **`link` ne rend pas l'identifiant du groupe.**
//! [`Editor::link`] le rend, mais aucune opération ne nomme un groupe :
//! `unlink` prend un clip, et `timeline_inspect` porte le groupe de
//! chaque clip dans `link_group_id`. Une liste `created_link_group_ids`
//! que seule cette forme remplirait rendrait à chaque réponse un champ
//! qu'aucun paramètre ne recopie.
//!
//! Le verrou d'une piste ne retient ni l'un ni l'autre : le domaine
//! n'écrit rien sur la piste pour lier, seulement dans les groupes
//! (`timeline/links.rs`).

use svarog_timeline::{ClipId, Editor, Error};

use super::report::Created;

/// Lie `clips` en un groupe neuf.
///
/// # Errors
///
/// Ce que le domaine refuse : moins de deux clips distincts, un clip
/// inconnu ou déjà lié, deux clips sur la même piste.
pub(super) fn link(editor: &mut Editor, clips: &[ClipId]) -> Result<Created, Error> {
    editor.link(clips)?;
    Ok(Created::nothing())
}

/// Retire `clip` de son groupe.
///
/// # Errors
///
/// Ce que le domaine refuse : un clip qu'aucun groupe ne porte.
pub(super) fn unlink(editor: &mut Editor, clip: ClipId) -> Result<Created, Error> {
    editor.unlink(clip)?;
    Ok(Created::nothing())
}
