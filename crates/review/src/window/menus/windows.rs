//! Les entrées des fenêtres détachées, au menu Affichage (SV-456) :
//! « Ouvrir dans une fenêtre › » coche chaque onglet et chaque panneau du
//! montage qui a la sienne, « Tout rattacher » les ramène tous. Puis les
//! panneaux qui se masquent (SV-467), marqués quand ils sont visibles,
//! chacun sous sa touche, F2, F3, F4, de gauche à droite à l'écran.

use egui::containers::menu::SubMenuButton;
use egui::{Button, Context, Ui};

use super::Command;
use crate::split::Pane;
use crate::split::board;

/// Ce que la disposition fait des pièces, que le menu Affichage marque.
#[derive(Debug, Clone, Default)]
pub(crate) struct Arrangement {
    /// Ce qui a sa fenêtre.
    pub(crate) detached: Vec<Pane>,
    /// Les panneaux masqués.
    pub(crate) masked: Vec<Pane>,
}

/// Ce que la disposition de l'image fait des pièces ; `None` sans onglets
/// autour, où rien ne se détache ni ne se masque.
pub(crate) fn arrangement(ctx: &Context) -> Option<Arrangement> {
    let layout = board::read(ctx)?.layout;
    let detached = layout.windows().iter().map(|placement| placement.pane);
    Some(Arrangement {
        detached: detached.collect(),
        masked: MASKABLE
            .into_iter()
            .filter(|(pane, _)| layout.masks(*pane))
            .map(|(pane, _)| pane)
            .collect(),
    })
}

/// Les panneaux qui se masquent, de gauche à droite à l'écran, et leur
/// touche ; `menus/keys.rs` lit les mêmes.
pub(super) const MASKABLE: [(Pane, &str); 3] = [
    (Pane::Sources, "F2"),
    (Pane::Monitor, "F3"),
    (Pane::Inspector, "F4"),
];

/// Les onglets, puis les panneaux du montage, dans l'ordre du sous-menu.
const TABS: [Pane; 4] = [
    Pane::Editing,
    Pane::Broadcast,
    Pane::Converter,
    Pane::Settings,
];
const PANELS: [Pane; 4] = [
    Pane::Monitor,
    Pane::Timeline,
    Pane::Sources,
    Pane::Inspector,
];

/// Pourquoi les entrées sont grisées sans onglets autour.
const ALONE: &str = "Seule, la fenêtre de montage ne se détache ni ne se masque";

/// Les entrées, sur `arrangement` ; la commande de celle qu'on vient de
/// choisir.
pub(super) fn entries(ui: &mut Ui, arrangement: Option<&Arrangement>) -> Option<Command> {
    let Some(arrangement) = arrangement else {
        for label in ["Ouvrir dans une fenêtre", "Tout rattacher"] {
            let grayed = ui.add_enabled(false, Button::new(label));
            grayed.on_disabled_hover_text(ALONE);
        }
        ui.separator();
        for (pane, keys) in MASKABLE {
            let grayed = ui.add_enabled(false, Button::new(pane.name()).shortcut_text(keys));
            grayed.on_disabled_hover_text(ALONE);
        }
        return None;
    };
    let windows = arrangement.detached.as_slice();
    // « › » et non la flèche d'egui, comme les projets récents.
    let button = Button::new("Ouvrir dans une fenêtre").right_text("›");
    let (_, inner) = SubMenuButton::from_button(button).ui(ui, |ui| {
        let mut chosen = None;
        for (rank, pane) in TABS.into_iter().chain(PANELS).enumerate() {
            if rank == TABS.len() {
                ui.separator();
            }
            let mut detached = windows.contains(&pane);
            if ui.checkbox(&mut detached, pane.name()).clicked() {
                chosen = Some(Command::Window(pane));
            }
        }
        chosen
    });
    let opened = inner.and_then(|inner| inner.inner);
    let all = Button::new("Tout rattacher").shortcut_text("Échap");
    let all = ui.add_enabled(!windows.is_empty(), all);
    let all = all
        .on_hover_text("Échap, dans une fenêtre détachée")
        .on_disabled_hover_text("Rien n'est détaché");
    let attached = opened.or(all.clicked().then_some(Command::AttachAll));
    ui.separator();
    attached.or(shown(ui, &arrangement.masked))
}

/// Une entrée par panneau qui se masque, marquée s'il est visible ; la
/// commande de celle qu'on vient de choisir.
fn shown(ui: &mut Ui, masked: &[Pane]) -> Option<Command> {
    let mut chosen = None;
    for (pane, keys) in MASKABLE {
        let visible = !masked.contains(&pane);
        let entry = Button::new(pane.name())
            .selected(visible)
            .shortcut_text(keys);
        let hint = if visible { "Masquer" } else { "Afficher" };
        if ui.add(entry).on_hover_text(hint).clicked() {
            chosen = Some(Command::Mask(pane));
        }
    }
    chosen
}
