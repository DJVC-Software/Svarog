//! Les onglets dans leurs fenêtres (SV-456) : la page d'un onglet détaché
//! se dessine dans sa fenêtre native, par le même [`Tabs::page`] que dans
//! la principale, sur les mêmes objets. La principale montre l'onglet
//! regardé s'il est resté chez elle, sinon le premier qui l'est, sinon une
//! page qui dit où tout est parti et rattache tout.
//!
//! **Les demandes de l'image s'appliquent à sa fin** : celles de la barre,
//! des fenêtres des onglets, et celles que la fenêtre de montage a posées
//! sur le tableau (`split/board.rs`). Détacher, rattacher ou fermer une
//! fenêtre s'écrit aussitôt ; une fenêtre qu'on déplace s'écrit une
//! seconde après son dernier mouvement, pas à chaque image du glissé.

use egui::{
    Align, CentralPanel, Context, Layout as Flow, RichText, Ui, ViewportCommand, ViewportId,
};

use super::Tabs;
use super::config::Tab;
use super::rail::Rail;
use crate::split::board::{self, Ask};
use crate::split::{Pane, Screens, native};
use crate::window::style;

/// Le temps, en secondes, après le dernier mouvement d'une fenêtre, où sa
/// place s'écrit.
const SETTLE: f64 = 1.0;

impl Tabs {
    /// Les écrans branchés, que le binaire lit du système : une fenêtre
    /// gardée hors d'eux se rouvre sur le principal.
    pub fn see_screens(&mut self, screens: Screens) {
        self.screens = screens;
    }

    /// Ce que la barre demande.
    pub(super) fn rail(&mut self, ctx: &Context, asked: Rail) {
        let layout = self.config.layout_mut();
        let changed = match asked {
            Rail::Pick(tab) => {
                self.reveal(ctx, tab);
                false
            }
            Rail::Detach(tab, at) => {
                layout.detach(Pane::of(tab), at);
                true
            }
            Rail::Attach(tab) => layout.attach(Pane::of(tab)),
            Rail::AttachAll => layout.attach_all(),
        };
        self.changed |= changed;
    }

    /// Montre `tab` : sa fenêtre s'il en a une, sinon sa page dans la
    /// principale, qu'on ramène devant si on la demande d'ailleurs.
    pub(super) fn reveal(&mut self, ctx: &Context, tab: Tab) {
        let pane = Pane::of(tab);
        if self.config.layout().holds(pane) {
            ctx.send_viewport_cmd_to(pane.viewport(), ViewportCommand::Focus);
            return;
        }
        self.current = tab;
        if ctx.viewport_id() != ViewportId::ROOT {
            ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Focus);
        }
    }

    /// L'onglet que la principale montre : celui qu'on regarde s'il est
    /// chez elle, sinon le premier de la barre qui l'est.
    pub(super) fn at_home(&self) -> Option<Tab> {
        let layout = self.config.layout();
        let home = |tab: &Tab| !layout.holds(Pane::of(*tab));
        Some(self.current)
            .filter(home)
            .or_else(|| self.config.shown().into_iter().find(home))
    }

    /// La page de la principale quand chaque onglet a sa fenêtre.
    pub(super) fn empty(&mut self, ui: &mut Ui) {
        let asked = CentralPanel::default()
            .show(ui, |ui| {
                ui.with_layout(Flow::top_down(Align::Center), |ui| {
                    ui.add_space(ui.available_height() / 3.0);
                    ui.label(RichText::new("Chaque page est dans sa fenêtre").size(style::TITLE));
                    ui.add_space(8.0);
                    let hint = "Fermer une fenêtre la rattache ici.";
                    ui.label(RichText::new(hint).size(style::DETAIL).color(style::MUTED));
                    ui.add_space(16.0);
                    ui.add(style::primary("Tout rattacher")).clicked()
                })
                .inner
            })
            .inner;
        if asked {
            self.changed |= self.config.layout_mut().attach_all();
        }
    }

    /// La fenêtre de chaque onglet détaché, sa page dedans ; Ctrl+1 à
    /// Ctrl+4 y mènent aussi.
    pub(super) fn windows(
        &mut self,
        ui: &Ui,
        editing: &mut Option<impl FnOnce(&mut Ui) -> Option<super::Handoff>>,
    ) {
        let (ctx, screens) = (ui.ctx().clone(), self.screens.clone());
        let placements = self.config.layout().windows().to_vec();
        for placement in placements {
            let Some(tab) = placement.pane.tab() else {
                continue;
            };
            let shown = native::show(&ctx, &placement, &screens, |ui| {
                self.keys(ui);
                self.page(ui, tab, editing);
            });
            native::report(&ctx, placement.pane, &shown);
        }
    }

    /// À la fin de l'image : les demandes posées sur le tableau,
    /// appliquées ; la place d'une fenêtre qui ne bouge plus, à écrire.
    pub(super) fn settle(&mut self, ctx: &Context) {
        let now = ctx.input(|input| input.time);
        for ask in board::collect(ctx) {
            self.apply(ask, now);
        }
        if let Some(since) = self.moved {
            let left = SETTLE - (now - since);
            if left <= 0.0 {
                self.moved = None;
                self.changed = true;
            } else {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
            }
        }
        native::forget_attached(ctx, self.config.layout());
    }

    /// Applique `ask`, reçu à l'heure `now`.
    fn apply(&mut self, ask: Ask, now: f64) {
        let applied = board::apply(self.config.layout_mut(), ask);
        self.changed |= applied.changed;
        if applied.moved {
            self.moved = Some(now);
        }
    }
}
