//! Un onglet tiré hors de la barre s'ouvre dans sa fenêtre (SV-456), là
//! où on le lâche (`split/tear.rs`).

use egui::{Pos2, Response, Ui};

use super::config::Tab;
use super::rail::Rail;
use crate::split::{Pane, tear};

/// Ce qu'il faut tirer au-delà du bord de la barre, en points, pour que
/// le lâcher détache : un glissé qui reste près d'elle est un faux pas.
const BEYOND: f32 = 48.0;

/// Le détachement que le glissé de `tab` demande en le lâchant au-delà
/// de la barre ; rien s'il est déjà détaché (`away`).
pub(super) fn dragged(ui: &Ui, response: &Response, tab: Tab, away: bool) -> Option<Rail> {
    if away {
        return None;
    }
    let edge = response.rect.right() + BEYOND;
    let far = |at: Pos2| at.x > edge;
    let torn = tear::torn(ui, (response, Pane::of(tab)), far, "Tirer hors de la barre")?;
    Some(Rail::Detach(tab, torn.at))
}
