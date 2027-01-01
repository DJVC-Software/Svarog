//! Une image de la fenêtre : les réponses vidées sans bloquer, le titre,
//! puis ce que l'image demande, dans l'ordre où elle le demande.

use egui::{Context, Ui, ViewportCommand, ViewportId};

use super::{Window, pace, panes, screen};
use crate::client::Wake;
use crate::split::relay;

/// Le réveil de la fenêtre par son contexte egui : une image de plus, qui
/// relira la file. eframe transmet la demande à sa boucle d'événements
/// depuis n'importe quel fil.
impl Wake for Context {
    fn wake(&self) {
        self.request_repaint();
    }
}

impl Window {
    /// Une image : les réponses arrivées, le titre, la lecture menée à
    /// l'horloge, l'écran, l'appel que l'image a demandé — l'écriture d'un
    /// geste, d'un bouton ou de l'inspecteur, la relecture, la description
    /// d'un média, le lancement ou l'arrêt d'un export —, l'import des
    /// fichiers déposés, l'image de la tête de lecture si le moniteur est
    /// montré et que rien ne se lit, ce qui part au fil de l'horloge, puis
    /// la fermeture qui attend une écriture.
    pub fn ui(&mut self, ui: &mut Ui) {
        // Les touches que les panneaux détachés n'ont pas prises
        // (`split/relay.rs`), avant tout ce qui les lit.
        let arrival = relay::arrive(ui.ctx());
        self.pump();
        self.open_album(ui.ctx());
        self.retitle(ui.ctx());
        let now = pace::now(ui.ctx());
        self.roll(ui.ctx(), now);
        let commanded = self.menu_bar(ui);
        self.inside.follow(ui.ctx(), self.review.phase());
        let (asked, monitored) = screen::show(ui, self.parts());
        self.deck.settle(&mut self.review, self.sight.playhead);
        if let Some(call) = commanded
            .or(asked)
            .and_then(|asked| self.ask(asked, ui.ctx()))
        {
            self.link.send(call);
        }
        if let Some(call) = self.import(ui.ctx()) {
            self.link.send(call);
        }
        if let Some(call) = self
            .lay()
            .or_else(|| self.lettering(ui.ctx()))
            .or_else(|| self.save_picked())
        {
            self.link.send(call);
        }
        let still = monitored && !self.review.playback().on();
        if still && let Some(call) = self.review.frame(self.sight.playhead) {
            self.link.send(call);
        }
        self.glance();
        self.follow(ui.ctx(), now);
        self.track(ui.ctx(), now);
        self.spool(ui.ctx(), now);
        self.hold_close(ui.ctx());
        if panes::Away::read(ui.ctx()).any() {
            relay::leave(ui.ctx(), arrival);
        }
        relay::turn(ui.ctx());
    }

    /// Remet chaque réponse au modèle, et envoie l'appel qu'il rend.
    fn pump(&mut self) {
        while let Some(delivery) = self.link.try_recv() {
            // `Unsolicited` n'arrive pas : seule cette boucle envoie, et elle
            // n'envoie que l'appel que le modèle vient de rendre ;
            // l'adaptateur rend une réponse par appel, plus `Ready` ou
            // `Denied` en tout premier, et `Lost` et `Changed`, que le
            // modèle accepte dans toute phase.
            // S'il arrivait quand même, le modèle garderait sa phase, et la
            // fenêtre n'a aucun journal où l'écrire.
            if let Ok(Some(call)) = self.review.deliver(delivery) {
                self.link.send(call);
            }
        }
        // Les fournisseurs répondent aussi : leurs sons rejoignent le fil.
        if let Some(forge) = &mut self.forge {
            forge.settle();
        }
    }

    fn retitle(&mut self, ctx: &Context) {
        let title = self.review.title();
        if title != self.titled {
            self.titled = title.to_owned();
            // À la principale, même dessinée dans la fenêtre de Montage
            // détachée (SV-456) : celle-ci garde son nom de page.
            let title = ViewportCommand::Title(self.titled.clone());
            ctx.send_viewport_cmd_to(ViewportId::ROOT, title);
        }
    }
}
