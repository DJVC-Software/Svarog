//! L'ordre des rendus d'une lecture (SV-454) : le morceau sous la tête de
//! lecture passe avant les autres.
//!
//! La file de rendu sert dans l'ordre des demandes, un rendu à la fois.
//! Une lecture demandée ailleurs que la précédente trouverait ses
//! morceaux derrière ceux de l'autre : les rendus de son répertoire qui
//! attendaient encore leur tour sont retirés de la file, et la lecture
//! les redemande dans son ordre (`play.rs`). Un rendu commencé n'est pas
//! arrêté : ce qu'il a fait servirait de toute façon.
//!
//! **Par répertoire de lecture** : deux projets lus sur le même serveur
//! ne se retirent pas leurs rendus l'un à l'autre.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use svarog_render::{RenderId, RenderQueue, RenderStatus};

/// Les rendus de lecture en cours sur le serveur, et le premier morceau
/// que la dernière lecture de chaque répertoire a demandé.
#[derive(Debug, Default)]
pub(super) struct Rendering {
    /// Les rendus en cours, par fichier rendu.
    pub(super) ids: HashMap<PathBuf, RenderId>,
    /// Le morceau de tête de la dernière lecture, par répertoire.
    heads: HashMap<PathBuf, PathBuf>,
}

impl Rendering {
    /// La lecture de `dir` demandée depuis le morceau `head` : si un
    /// autre la précédait, les rendus de `dir` encore en attente quittent
    /// `queue`, pour être redemandés dans le nouvel ordre.
    pub(super) fn reorder(&mut self, queue: &RenderQueue, dir: &Path, head: Option<&PathBuf>) {
        let Some(head) = head else {
            return;
        };
        if self.heads.get(dir) == Some(head) {
            return;
        }
        self.heads.insert(dir.to_path_buf(), head.clone());
        self.ids.retain(|file, id| {
            if !file.starts_with(dir) || !matches!(queue.status(*id), Some(RenderStatus::Queued)) {
                return true;
            }
            // Pris par un fil entre les deux appels, il finit, et reste.
            !matches!(queue.cancel(*id), Some(RenderStatus::Cancelled))
        });
    }
}
