//! La fermeture de la fenêtre : retenue pendant une écriture (SV-242), et
//! l'affiche du projet (SV-415, `poster.rs`), l'image que le moniteur
//! montre quand la fenêtre se ferme, gardée pour l'accueil.
//!
//! **Une affiche qui ne s'écrit pas n'empêche pas de fermer** : l'accueil
//! montrera l'affiche d'avant, ou la case de repli, et la fenêtre n'a pas
//! de journal où le dire.

use std::path::PathBuf;

use egui::{Context, ViewportCommand, ViewportId};

use super::Window;
use crate::domain::{Phase, ProjectPath};
use crate::poster;

impl Window {
    /// Garde, à la fermeture, l'image du moniteur comme affiche de
    /// `project`, dans le dossier `dir`.
    pub fn keep_poster(&mut self, dir: PathBuf, project: ProjectPath) {
        self.poster = Some((dir, project));
    }

    /// Une fermeture demandée pendant une écriture est annulée, et
    /// renouvelée à sa réponse. Après l'écriture que l'image vient
    /// d'envoyer : relâcher et fermer dans la même image l'attendrait aussi.
    pub(super) fn hold_close(&mut self, ctx: &Context) {
        let writing = matches!(self.review.phase(), Phase::Attached(desk) if desk.writing());
        let asked = ctx.input_for(ViewportId::ROOT, |input| input.viewport().close_requested());
        if asked && writing {
            ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::CancelClose);
            self.closing = true;
        } else if asked {
            self.leave_poster();
        } else if self.closing && !writing {
            self.closing = false;
            self.leave_poster();
            ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Close);
        }
    }

    /// Écrit l'affiche : l'image fixe que le moniteur montre, s'il en a
    /// une.
    pub(super) fn leave_poster(&self) {
        let Some((dir, project)) = &self.poster else {
            return;
        };
        let Phase::Attached(desk) = self.review.phase() else {
            return;
        };
        if let Some((shot, _)) = desk.monitor().shot() {
            // Voir l'en-tête : l'échec se tait.
            let _ = poster::keep(dir, project, shot);
        }
    }
}
