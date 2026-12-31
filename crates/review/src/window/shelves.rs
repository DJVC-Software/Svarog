//! Le panneau de la bibliothèque (SV-390), sous l'onglet « Bibliothèque »
//! du panneau de gauche, à côté des médias du projet : les catégories, la
//! recherche, une ligne par fichier, l'écoute et la pose.
//!
//! **Une ligne, deux gestes** : le rond d'écoute lance le son, le second
//! clic l'arrête ; `Ajouter`, ou un double-clic sur le nom, fait entrer le
//! fichier au projet et le pose à la tête de lecture (`asks.rs`,
//! `domain/shelf.rs`). Une image n'a ni durée ni écoute.
//!
//! **Une ligne se prend aussi** (SV-393) : glissée, elle porte son fichier
//! jusqu'à la timeline (`timeline/drop.rs`), son nom au bout du pointeur.
//!
//! **Les icônes se dessinent**, triangle et carré au pinceau d'egui : la
//! police du poste, seule chargée (`look.rs`), ne porte pas toujours les
//! glyphes de lecture.

use std::path::PathBuf;

use egui::{
    Align, Button, Color32, CornerRadius, Frame, Layout, Margin, Response, RichText, ScrollArea,
    Sense, Shape, TextEdit, Ui, pos2, vec2,
};

use super::Ask;
use super::style::{self, MUTED, TOLD};
use crate::domain::Shelf;
use crate::look::ACCENT;
use crate::shelf::{Entry, Shelves};

/// Le titre de l'onglet de la bibliothèque.
pub(super) const LIBRARY: &str = "Bibliothèque";
/// Le bouton qui pose un fichier au projet.
pub(super) const ADD: &str = "Ajouter";
/// Le bouton qui range des fichiers dans la bibliothèque.
const SHELVE: &str = "Ajouter à la bibliothèque…";
/// Le bouton qui range un dossier de sons sous un nom de bruitage.
const FOLDER: &str = "Ajouter un dossier…";
/// Le côté du rond d'écoute, en points.
const KNOB: f32 = 22.0;
/// Le fond d'une ligne survolée.
const HOVER: Color32 = Color32::from_gray(40);

/// Ce qu'une ligne glissée porte : son fichier et sa catégorie.
#[derive(Debug)]
pub(super) struct Lifted {
    pub(super) path: PathBuf,
    pub(super) shelf: Shelf,
}

/// Le panneau, et ce que son dernier clic demande à la fenêtre.
pub(super) fn show(ui: &mut Ui, shelves: &mut Shelves) -> Option<Ask> {
    categories(ui, shelves);
    ui.add(
        TextEdit::singleline(&mut shelves.query)
            .hint_text(format!("Rechercher dans {}", shelves.shelf.folder()))
            .desired_width(f32::INFINITY),
    );
    ui.add_space(4.0);
    let entries = shelves.entries(ui.ctx());
    let playing = shelves.listening(None);
    let shelf = shelves.shelf;
    // Sous Bruitages, une ligne de plus : le nom et « Ajouter un dossier… » ;
    // deux encore pour ce qui est dit, qu'un refus allonge.
    let lines = if shelf == Shelf::Effects { 3.0 } else { 2.0 };
    let lines = lines + if shelves.told.is_some() { 2.0 } else { 0.0 };
    let footer = lines * ui.spacing().interact_size.y + 40.0;
    let (toggled, asked) = ScrollArea::vertical()
        .id_salt("bibliotheque")
        .max_height((ui.available_height() - footer).max(80.0))
        .auto_shrink([false, true])
        .show(ui, |ui| rows(ui, &entries, shelf, playing.as_deref()))
        .inner;
    if let Some(path) = toggled {
        let _ = shelves.listening(Some(&path));
    }
    if entries.is_empty() {
        empty(ui, shelves);
    }
    asked.or_else(|| footer_of(ui, shelves))
}

/// Les catégories, une pastille chacune.
fn categories(ui: &mut Ui, shelves: &mut Shelves) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for shelf in Shelf::ALL {
            let chosen = shelves.shelf == shelf;
            let text = RichText::new(shelf.folder()).size(12.0);
            let text = if chosen { text.color(ACCENT) } else { text };
            if ui.add(Button::selectable(chosen, text)).clicked() {
                shelves.show(shelf);
            }
        }
    });
    ui.add_space(4.0);
}

/// Une ligne par fichier ; le son dont le rond a été cliqué, et la pose
/// demandée.
fn rows(
    ui: &mut Ui,
    entries: &[Entry],
    shelf: Shelf,
    playing: Option<&std::path::Path>,
) -> (Option<PathBuf>, Option<Ask>) {
    let (mut toggled, mut asked) = (None, None);
    ui.spacing_mut().item_spacing.y = 2.0;
    let mut heading = None;
    for entry in entries {
        // Un bruitage se range sous son nom (SV-476) : un titre à chaque
        // nom neuf, ses variantes dessous.
        if entry.group.is_some() && entry.group != heading {
            heading.clone_from(&entry.group);
            group(ui, entry.group.as_deref().unwrap_or_default());
        }
        let on = playing == Some(entry.path.as_path());
        let (listen, add) = row(ui, entry, shelf, on);
        if listen {
            toggled = Some(entry.path.clone());
        }
        if add {
            asked = Some(Ask::Shelve(entry.path.clone(), shelf, None));
        }
    }
    (toggled, asked)
}

/// Le titre d'un nom de bruitage, au-dessus de ses variantes.
fn group(ui: &mut Ui, name: &str) {
    ui.add_space(4.0);
    ui.label(
        RichText::new(name)
            .strong()
            .size(13.0)
            .color(Color32::from_gray(200)),
    );
}

/// La ligne de `entry`, `on` si elle joue : vrai en premier si son rond
/// est cliqué, en second si elle est à poser.
fn row(ui: &mut Ui, entry: &Entry, shelf: Shelf, on: bool) -> (bool, bool) {
    let frame = Frame::new()
        .inner_margin(Margin::symmetric(4, 3))
        .corner_radius(CornerRadius::same(4));
    let mut prepared = frame.begin(ui);
    let inner = prepared.content_ui.horizontal(|ui| {
        let listen = shelf.audible() && knob(ui, on).clicked();
        let added = ui
            .with_layout(Layout::right_to_left(Align::Center), |ui| {
                let add = ui
                    .small_button(ADD)
                    .on_hover_text("Poser à la tête de lecture");
                if let Some(duration) = &entry.duration {
                    ui.label(RichText::new(duration).color(MUTED).monospace());
                }
                let name = RichText::new(&entry.name).color(if on {
                    ACCENT
                } else {
                    Color32::from_gray(225)
                });
                // Toute la place qui reste, le nom calé à gauche : posé
                // de droite à gauche, il suivrait sinon la durée.
                let room = vec2(ui.available_width(), KNOB);
                let label = ui
                    .allocate_ui_with_layout(room, Layout::left_to_right(Align::Center), |ui| {
                        let label = egui::Label::new(name).truncate();
                        let label = ui.add(label.sense(Sense::click_and_drag()));
                        lift(ui, &label, entry, shelf);
                        label.on_hover_text(&entry.file)
                    })
                    .inner;
                add.clicked() || label.double_clicked()
            })
            .inner;
        (listen, added)
    });
    let hovered = ui.rect_contains_pointer(prepared.content_ui.min_rect().expand(4.0));
    if hovered || on {
        prepared.frame.fill = HOVER;
    }
    prepared.end(ui);
    inner.inner
}

/// La ligne `label` de `entry` prise : son fichier part avec le glissé, et
/// son nom suit le pointeur tant qu'il dure.
fn lift(ui: &Ui, label: &Response, entry: &Entry, shelf: Shelf) {
    let path = entry.path.clone();
    label.dnd_set_drag_payload(Lifted { path, shelf });
    if !label.dragged() {
        return;
    }
    let Some(at) = ui.ctx().pointer_interact_pos() else {
        return;
    };
    let layer = egui::LayerId::new(egui::Order::Tooltip, label.id.with("porte"));
    let painter = ui.ctx().layer_painter(layer);
    let font = egui::FontId::proportional(13.0);
    let text = painter.layout_no_wrap(entry.name.clone(), font, Color32::from_gray(235));
    let rect = egui::Rect::from_min_size(at + vec2(14.0, 6.0), text.size()).expand(5.0);
    painter.rect_filled(rect, 4.0, Color32::from_rgb(20, 70, 50));
    painter.galley(rect.min + vec2(5.0, 5.0), text, Color32::WHITE);
}

/// Le rond d'écoute : un triangle pour lancer, un carré pour arrêter.
pub(super) fn knob(ui: &mut Ui, on: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(KNOB, KNOB), Sense::click());
    let painter = ui.painter();
    let fill = if on || response.hovered() {
        ACCENT
    } else {
        Color32::from_gray(70)
    };
    painter.circle_filled(rect.center(), KNOB / 2.0, fill);
    let ink = if on || response.hovered() {
        Color32::from_rgb(8, 38, 27)
    } else {
        Color32::from_gray(230)
    };
    let c = rect.center();
    if on {
        let side = 4.0;
        painter.rect_filled(
            egui::Rect::from_center_size(c, vec2(2.0 * side, 2.0 * side)),
            1.0,
            ink,
        );
    } else {
        let points = vec![
            pos2(c.x - 3.0, c.y - 5.0),
            pos2(c.x - 3.0, c.y + 5.0),
            pos2(c.x + 5.0, c.y),
        ];
        painter.add(Shape::convex_polygon(points, ink, egui::Stroke::NONE));
    }
    response.on_hover_text(if on { "Arrêter l'écoute" } else { "Écouter" })
}

/// Ce que montre une catégorie vide, ou une recherche qui ne trouve rien.
fn empty(ui: &mut Ui, shelves: &Shelves) {
    let text = if shelves.query.trim().is_empty() {
        format!(
            "Aucun fichier dans {}. Ajoutes-en ci-dessous, ou dépose-les dans son dossier.",
            shelves.shelf.folder()
        )
    } else {
        "Aucun nom ne contient cette recherche.".to_owned()
    };
    ui.add_space(8.0);
    ui.label(RichText::new(text).color(MUTED));
}

/// Le nom à taper et « Ajouter un dossier… » (SV-489) : chaque son du
/// dossier choisi devient une variante de ce nom.
fn folder(ui: &mut Ui, shelves: &mut Shelves) {
    ui.horizontal(|ui| {
        let free = !shelves.folder.busy();
        let label = ui.label("Nom");
        let field = TextEdit::singleline(&mut shelves.folder.name)
            .hint_text("Nom, ex. porte-bois")
            .desired_width(130.0);
        ui.add_enabled(free, field)
            .labelled_by(label.id)
            .on_hover_text("Le nom sous lequel add_sfx posera ces sons");
        let filled = !shelves.folder.name.trim().is_empty();
        let asked = ui
            .add_enabled(free && filled, Button::new(FOLDER))
            .on_hover_text(
                "Chaque son du dossier devient une variante de ce nom : silences du début \
                 et de la fin coupés, crête ramenée à -1 dBFS. Ton dossier n'est pas modifié.",
            )
            .clicked();
        if asked && let Some(refused) = shelves.folder.ask(ui.ctx()) {
            shelves.told = Some(refused);
        }
    });
}

/// Les deux boutons du pied, et ce que le dernier geste laisse à dire.
fn footer_of(ui: &mut Ui, shelves: &mut Shelves) -> Option<Ask> {
    ui.add_space(6.0);
    ui.separator();
    if ui.add(style::primary(SHELVE)).clicked() {
        shelves.pick(ui.ctx());
    }
    if shelves.shelf == Shelf::Effects {
        folder(ui, shelves);
    }
    let reveal = ui
        .small_button("Ouvrir le dossier")
        .on_hover_text("Montrer la catégorie dans le gestionnaire de fichiers")
        .clicked();
    if let Some(told) = &shelves.told {
        ui.label(RichText::new(told).color(TOLD));
    }
    reveal.then(|| Ask::Reveal(shelves.folder()))
}
