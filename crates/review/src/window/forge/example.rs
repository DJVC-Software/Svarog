//! L'exemple d'une demande (SV-472) : un son glissé sur sa zone (une
//! carte du fil, ou une ligne de la bibliothèque portée jusque-là), ou
//! choisi dans la bibliothèque. Un fournisseur qui n'en prend pas le dit
//! à la place de la zone.

use std::path::{Path, PathBuf};

use egui::{Frame, Margin, RichText, Ui};

use super::super::shelves::Lifted;
use super::super::style::{MUTED, TOLD};
use crate::domain::Shelf;
use crate::forge::Forge;
use crate::provider::Terms;
use crate::shelf::Shelves;

/// Les extensions d'un son, comme la bibliothèque les lit.
const SOUNDS: [&str; 8] = ["wav", "flac", "mp3", "ogg", "opus", "m4a", "aif", "aiff"];

/// La zone de l'exemple, ou ce qui dit que le fournisseur n'en prend pas.
pub(super) fn show(ui: &mut Ui, forge: &mut Forge, terms: &Terms, shelves: Option<&mut Shelves>) {
    if !terms.reference {
        refused(ui, forge);
        return;
    }
    let frame = Frame::group(ui.style()).inner_margin(Margin::same(4));
    let (_, dropped) = ui.dnd_drop_zone::<Lifted, ()>(frame, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| zone(ui, forge, shelves));
    });
    if let Some(lifted) = dropped {
        forge.draft.reference = Some(lifted.path.clone());
    }
}

/// Ce que la zone montre : l'exemple joint, ou comment en joindre un.
fn zone(ui: &mut Ui, forge: &mut Forge, shelves: Option<&mut Shelves>) {
    ui.label(RichText::new("Exemple").color(MUTED));
    if let Some(path) = &forge.draft.reference {
        ui.label(name(path))
            .on_hover_text(path.display().to_string());
        if ui.small_button("Retirer").clicked() {
            forge.draft.reference = None;
        }
        return;
    }
    ui.label(RichText::new("glisser un son ici, ou").color(MUTED));
    let root = shelves.and_then(|shelves| shelves.folder().parent().map(Path::to_path_buf));
    ui.menu_button("Bibliothèque…", |ui| pick(ui, forge, root.as_deref()));
}

/// Un fournisseur sans exemple : dit sobrement, ou en orange si un
/// exemple était joint, qu'on retire d'un clic.
fn refused(ui: &mut Ui, forge: &mut Forge) {
    ui.horizontal_wrapped(|ui| {
        if forge.draft.reference.is_some() {
            let said = "Ce fournisseur ne prend pas de son d'exemple.";
            ui.label(RichText::new(said).color(TOLD));
            if ui.small_button("Retirer l'exemple").clicked() {
                forge.draft.reference = None;
            }
        } else {
            let said = "Exemple : ce fournisseur n'en prend pas.";
            ui.label(RichText::new(said).color(MUTED));
        }
    });
}

/// Les sons de la bibliothèque `root`, par catégorie ; le choisi joint.
fn pick(ui: &mut Ui, forge: &mut Forge, root: Option<&Path>) {
    let Some(root) = root else {
        ui.label("Aucune bibliothèque");
        return;
    };
    ui.set_max_height(320.0);
    egui::ScrollArea::vertical().show(ui, |ui| {
        for shelf in [Shelf::Voices, Shelf::Effects, Shelf::Music] {
            ui.label(RichText::new(shelf.folder()).strong());
            for path in sounds(&root.join(shelf.folder())) {
                if ui.button(name(&path)).clicked() {
                    forge.draft.reference = Some(path);
                    ui.close();
                }
            }
        }
    });
}

/// Les sons de `dir` et de ses dossiers (les noms des bruitages), triés.
fn sounds(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return found;
    };
    for path in entries.flatten().map(|entry| entry.path()) {
        if path.is_dir() {
            found.extend(sounds(&path));
        } else if audible(&path) {
            found.push(path);
        }
    }
    found.sort();
    found
}

/// Vrai pour un son visible : ni caché, ni d'une autre sorte.
fn audible(path: &Path) -> bool {
    let hidden = path
        .file_name()
        .is_some_and(|name| name.to_string_lossy().starts_with('.'));
    let ext = path
        .extension()
        .map(|ext| ext.to_string_lossy().to_lowercase());
    !hidden && ext.is_some_and(|ext| SOUNDS.contains(&ext.as_str()))
}

/// Le nom d'un fichier, tel qu'une ligne le montre.
fn name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}
