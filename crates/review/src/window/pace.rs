//! Ce que la fenêtre fait partir d'elle-même au fil de l'horloge d'egui :
//! la relecture qui suit le serveur partagé (SV-276), et le suivi d'un
//! export (SV-352). À chaque image, elle donne au modèle l'instant de
//! l'horloge, auquel il dit ce qui part ; puis elle demande à egui l'image
//! où le prochain partira : une fenêtre immobile ne dessine pas, et ce qui
//! attend son rythme attendrait sinon le prochain mouvement de souris.

use std::time::Duration;

use egui::Context;

use super::Window;

impl Window {
    /// La relecture que le modèle fait partir de lui-même à l'instant
    /// `now`, si la fenêtre suit son serveur ; puis l'image où il en aura
    /// peut-être une autre. Après l'appel que l'image a demandé : parti, il
    /// retient la relecture, et le modèle le compte comme une nouvelle du
    /// serveur.
    pub(super) fn follow(&mut self, ctx: &Context, now: Duration) {
        let Some(pace) = self.link.pace() else {
            return;
        };
        if let Some(call) = self.review.follow(now, pace, self.hand.holding()) {
            self.link.send(call);
        }
        // Une échéance passée attend un appel en vol ou un geste tenu, dont
        // la réponse ou le relâchement redessinera la fenêtre.
        repaint_at(ctx, self.review.due(pace), now);
    }

    /// Le suivi de l'export que le modèle fait partir à l'instant `now`,
    /// puis l'image où partira le suivant. Une réponse qui arrive avant
    /// redessine la fenêtre d'elle-même : elle la réveille.
    pub(super) fn track(&mut self, ctx: &Context, now: Duration) {
        if let Some(call) = self.review.track(now) {
            self.link.send(call);
        }
        repaint_at(ctx, self.review.track_due(), now);
    }

    /// Le suivi du rendu d'une lecture que le modèle fait partir à
    /// l'instant `now`, puis l'image où partira le suivant (SV-366) ; les
    /// répliques que le moniteur ne dessine pas données d'abord (SV-479).
    pub(super) fn spool(&mut self, ctx: &Context, now: Duration) {
        self.serve_captions();
        if let Some(call) = self.review.spool(now) {
            self.link.send(call);
        }
        repaint_at(ctx, self.review.spool_due(), now);
    }
}

/// L'instant de l'horloge d'egui, depuis son origine : réel dans eframe,
/// avancé d'une image à l'autre dans un harnais. Un instant qui ne se lit
/// pas en durée, qu'egui ne rend pas, vaut l'origine.
pub(super) fn now(ctx: &Context) -> Duration {
    let now = ctx.input(|input| input.time);
    Duration::try_from_secs_f64(now).unwrap_or_default()
}

/// Une image demandée à `due`, s'il est encore à venir à `now`.
fn repaint_at(ctx: &Context, due: Option<Duration>, now: Duration) {
    let wait = due.and_then(|due| due.checked_sub(now));
    if let Some(wait) = wait.filter(|wait| !wait.is_zero()) {
        ctx.request_repaint_after(wait);
    }
}
