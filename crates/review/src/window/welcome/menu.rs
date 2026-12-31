//! Les menus sur l'accueil (SV-418) : Nouveau projet et Ouvrir déplient
//! leur panneau, comme les deux grandes actions ; un projet récent se
//! lance, comme un clic sur sa ligne ; les entrées de montage sont grisées,
//! l'accueil n'ayant pas de projet (`window/menus.rs`).

use egui::{Ui, ViewportCommand, ViewportId};

use super::{Asked, Panel, Welcome, Wish};
use crate::domain::Choice;
use crate::split::board::{self, Ask};
use crate::window::help;
use crate::window::menus::{self, Command, Offer};

impl Welcome {
    /// La barre des menus et leurs touches, l'aide F1 et « À propos » ; ce
    /// qu'une commande demande au studio.
    pub(super) fn menus(&mut self, ui: &mut Ui) -> Asked {
        let offer = Offer {
            recents: self
                .recents
                .iter()
                .filter(|recent| !recent.missing)
                .map(|recent| recent.path.clone())
                .collect(),
            windows: menus::arrangement(ui.ctx()),
            ..Offer::default()
        };
        let chosen = menus::bar(ui, &offer).or_else(|| menus::keys(ui.ctx()));
        help::show(ui.ctx());
        menus::about(ui.ctx());
        self.command(chosen?, ui)
    }

    /// Ce que `command` fait sur l'accueil ; rien pour une entrée de
    /// montage, grisée.
    pub(crate) fn command(&mut self, command: Command, ui: &Ui) -> Asked {
        let unfolded = match command {
            Command::NewProject => Panel::Create,
            Command::OpenProject => Panel::Open,
            Command::Recent(path) => return Some(Ok(Wish::Launch(Choice::Open(path)))),
            Command::Quit => {
                ui.ctx()
                    .send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Close);
                return None;
            }
            Command::Shortcuts => {
                help::toggle(ui.ctx());
                return None;
            }
            Command::About => {
                menus::toggle_about(ui.ctx());
                return None;
            }
            Command::Window(pane) => {
                board::ask(ui.ctx(), Ask::Toggle(pane));
                return None;
            }
            Command::AttachAll => {
                board::ask(ui.ctx(), Ask::AttachAll);
                return None;
            }
            Command::Mask(pane) => {
                board::ask(ui.ctx(), Ask::Mask(pane));
                return None;
            }
            _ => return None,
        };
        self.panel = Some(unfolded);
        self.focus = Some(unfolded);
        None
    }
}

#[cfg(test)]
mod tests;
