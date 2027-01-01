//! Le menu Fichier (SV-418) : le projet, l'import, un média généré
//! (SV-513) et l'export, ce qui se publie à côté (SV-448), la fermeture.

use egui::containers::menu::SubMenuButton;
use egui::{Button, Ui};

use super::{Able, Command, NO_PROJECT, Offer, entry, made, when};
use crate::domain::ProjectPath;

/// Pourquoi « Enregistrer » est toujours grisé (voir l'en-tête).
const SAVED: &str = "Chaque geste est enregistré dès qu'il est fait ; sur le serveur de \
                     l'agent, c'est l'agent qui enregistre";

/// Le menu Fichier.
pub(super) fn file(ui: &mut Ui, offer: &Offer) -> Option<Command> {
    let montage = when(offer.can(Able::Montage), NO_PROJECT);
    ui.menu_button("Fichier", |ui| {
        let opened = entry(
            ui,
            ("Nouveau projet", "Ctrl+N"),
            Ok(()),
            Command::NewProject,
        )
        .or(entry(
            ui,
            ("Ouvrir…", "Ctrl+O"),
            Ok(()),
            Command::OpenProject,
        ))
        .or(recents(ui, &offer.recents));
        ui.separator();
        let saved = ui.add_enabled(false, Button::new("Enregistrer").shortcut_text("Ctrl+S"));
        saved.on_disabled_hover_text(SAVED);
        let worked = entry(
            ui,
            ("Importer un média…", "Ctrl+I"),
            montage,
            Command::Import,
        )
        .or(made::generated(ui, &offer.makers, montage))
        .or(entry(ui, ("Exporter…", "Ctrl+E"), montage, Command::Export));
        let published = published(ui, montage);
        ui.separator();
        let closable = when(offer.can(Able::Close), NO_PROJECT);
        let left = entry(
            ui,
            ("Fermer le projet", "Ctrl+W"),
            closable,
            Command::CloseProject,
        )
        .or(entry(ui, ("Quitter", "Ctrl+Q"), Ok(()), Command::Quit));
        opened.or(worked).or(published).or(left)
    })
    .inner
    .flatten()
}

/// Les entrées de ce qui se publie à côté de l'export (SV-448), grisées
/// avec `montage` sans projet.
fn published(ui: &mut Ui, montage: Result<(), &str>) -> Option<Command> {
    let save = ("Enregistrer l'image…", "");
    entry(ui, save, montage, Command::SaveStill).or(entry(
        ui,
        ("Copier les chapitres", ""),
        montage,
        Command::CopyChapters,
    ))
}

/// Le sous-menu des projets récents, grisé s'il n'y en a pas.
fn recents(ui: &mut Ui, recents: &[ProjectPath]) -> Option<Command> {
    if recents.is_empty() {
        let none = ui.add_enabled(false, Button::new("Projets récents"));
        none.on_disabled_hover_text("Aucun projet récent");
        return None;
    }
    // « › » et non la flèche d'egui, que la police du système n'a pas
    // toujours (`help.rs`).
    let button = Button::new("Projets récents").right_text("›");
    let (_, inner) = SubMenuButton::from_button(button).ui(ui, |ui| {
        let mut chosen = None;
        for path in recents {
            let name = std::path::Path::new(path.as_str())
                .file_stem()
                .map_or_else(|| path.as_str().into(), |stem| stem.to_string_lossy());
            let clicked = ui
                .button(name.as_ref())
                .on_hover_text(path.as_str())
                .clicked();
            if clicked {
                chosen = Some(Command::Recent(path.clone()));
            }
        }
        chosen
    });
    inner.and_then(|inner| inner.inner)
}
