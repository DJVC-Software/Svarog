//! Les dossiers d'un projet neuf (SV-474) : `project_new` crée ceux qui
//! manquent au-dessus de son fichier, au lieu de refuser `unwritable` sur
//! le `.lock`. Un agent qui monte un épisode nomme d'emblée
//! `…/ep12/episode.svarog` ; lui faire créer `ep12/` par un autre moyen
//! coûtait un aller-retour sans rien apprendre.
//!
//! Le chemin a déjà été jugé sous une racine (`paths::checked`) : ce qui
//! se crée ici est donc sous elle. Un ancêtre existant qui refuse
//! l'écriture fait toujours refuser `unwritable`, en nommant le dossier
//! qui ne s'est pas créé.

use std::fs;
use std::path::Path;

use svarog_project::{Error, ProjectService};

/// Crée les dossiers qui manquent au-dessus de `path`, si aucun projet
/// n'est déjà ouvert dans `service`.
///
/// L'ordre compte : un serveur qui tient déjà un projet refuse
/// `already_open` sans rien laisser sur le disque.
///
/// # Errors
///
/// [`Error::AlreadyOpen`] si `service` sert déjà un projet ;
/// [`Error::Unwritable`] si un dossier ne se crée pas.
pub(super) fn prepare(service: &ProjectService, path: &Path) -> Result<(), Error> {
    if let Ok(open) = service.path() {
        return Err(Error::AlreadyOpen {
            path: open.to_path_buf(),
        });
    }
    let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    else {
        return Ok(());
    };
    fs::create_dir_all(parent).map_err(|source| Error::Unwritable {
        path: parent.to_path_buf(),
        source,
    })
}
