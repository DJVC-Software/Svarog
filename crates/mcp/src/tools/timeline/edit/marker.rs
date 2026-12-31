//! Marquer : `set_marker`, `remove_marker` (SV-272).
//!
//! **L'identifiant est tiré dans la commande.** [`Editor::fresh`] sert un
//! identifiant que rien ne rend, et la pose qui suit ne peut pas le
//! refuser : seul un identifiant déjà porté fait refuser
//! [`Editor::add_marker`], et un identifiant neuf ne l'est pas.
//!
//! **Le retrait ne refuse rien.** [`Editor::remove_marker`] rend `None`
//! pour un identifiant qu'aucun marqueur ne porte, sans rien écrire, et
//! le domaine n'a pas de variante « marqueur inconnu » : en inventer un
//! code ici serait le seul refus de l'outil qui ne vienne pas du domaine.
//! L'agent l'apprend du rang qui stagne, comme d'un fondu retiré d'une
//! coupe nue (`fade.rs`).

use svarog_timeline::{Editor, Error, Marker, MarkerId};

use super::params::PendingMarker;
use super::report::Created;

/// Pose `pending` sous un identifiant neuf, et le rend.
///
/// # Errors
///
/// [`Error::IdsExhausted`] si le générateur n'en a plus.
pub(super) fn set(editor: &mut Editor, pending: PendingMarker) -> Result<Created, Error> {
    let id: MarkerId = editor.fresh()?;
    editor.add_marker(Marker {
        id,
        at: pending.at,
        label: pending.label,
        color: pending.color,
        note: pending.note,
    })?;
    Ok(Created::marker(id))
}

/// Retire le marqueur `id`, s'il y est.
pub(super) fn remove(editor: &mut Editor, id: MarkerId) -> Created {
    editor.remove_marker(id);
    Created::nothing()
}
