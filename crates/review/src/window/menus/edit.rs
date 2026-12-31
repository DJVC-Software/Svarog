//! Le menu Édition (SV-418) : l'historique, le presse-papiers, la
//! sélection ; chaque entrée, l'action de sa touche (`grip/action.rs`).

use egui::Ui;

use super::{Able, Command, NO_PROJECT, Offer, entry, when};

/// Le menu Édition : chaque entrée, l'action de sa touche.
pub(super) fn edit(ui: &mut Ui, offer: &Offer) -> Option<Command> {
    let entries = [
        ("Annuler", "Ctrl+Z", Command::Undo),
        ("Rétablir", "Ctrl+Maj+Z", Command::Redo),
        ("Couper", "Ctrl+X", Command::Cut),
        ("Copier", "Ctrl+C", Command::Copy),
        ("Coller", "Ctrl+V", Command::Paste),
        ("Coller les réglages", "Ctrl+Alt+V", Command::PasteLooks),
        ("Dupliquer", "Ctrl+D", Command::Duplicate),
        ("Supprimer", "Suppr", Command::Delete),
        ("Tout sélectionner", "Ctrl+A", Command::SelectAll),
    ];
    ui.menu_button("Édition", |ui| {
        let mut picked = None;
        for (label, keys, command) in entries {
            // Un trait entre l'historique, le presse-papiers et la sélection.
            if matches!(command, Command::Cut | Command::SelectAll) {
                ui.separator();
            }
            let enabled = editable(offer, &command);
            picked = picked.or(entry(ui, (label, keys), enabled, command));
        }
        picked
    })
    .inner
    .flatten()
}

/// `Ok` si l'entrée d'édition de `command` est possible, sa raison sinon :
/// sans projet, rien ; pendant un appel, rien qui écrive.
fn editable(offer: &Offer, command: &Command) -> Result<(), &'static str> {
    let chosen = "Aucun clip choisi";
    let (needed, why) = match command {
        Command::Undo => (Able::Undo, "Rien à annuler"),
        Command::Redo => (Able::Redo, "Rien à rétablir"),
        Command::Paste => (Able::Copied, "Rien de copié"),
        Command::PasteLooks => (Able::Looks, "Aucun réglage copié"),
        Command::SelectAll => (Able::Montage, NO_PROJECT),
        _ => (Able::Chosen, chosen),
    };
    let writes = !matches!(command, Command::Copy | Command::SelectAll);
    if !offer.can(Able::Montage) {
        Err(NO_PROJECT)
    } else if writes && !offer.can(Able::Free) {
        Err("Un appel est en cours")
    } else {
        when(offer.can(needed), why)
    }
}
