//! La barre des menus (SV-418), en haut de l'accueil comme de la page
//! Montage : Fichier, Édition, Montage (SV-466), Affichage, Aide, aux noms et aux touches des
//! logiciels de montage courants (`docs/design/README.md` § 8).
//!
//! **Un menu ne fait rien lui-même** : chaque entrée rend une [`Command`],
//! que l'accueil (`welcome.rs`) ou la fenêtre (`commands.rs`) mène par la
//! même logique que son bouton ou sa touche. Les touches propres aux menus,
//! Ctrl+N, Ctrl+O, Ctrl+I, Ctrl+E, Ctrl+W, Ctrl+Q, Ctrl+A, Ctrl+X, Maj+Z
//! et F2 à F4 (SV-467), se lisent ici ([`keys`]) ; les autres le sont déjà
//! là où elles agissent (`keys.rs`, `grip/keyed.rs`, `input.rs`, `help.rs`).
//!
//! **Une entrée impossible à l'instant est grisée, pas cachée**, et son
//! survol dit pourquoi.
//!
//! **Ni « Enregistrer sous… » ni « Enregistrer » qui écrive** :
//! `project_save` ne prend pas de chemin, et la fenêtre n'enregistre pas
//! elle-même. Sur son propre serveur, chaque geste est enregistré dès qu'il
//! est fait (`client/write.rs`) ; sur le serveur de l'agent, c'est l'agent
//! qui enregistre (`client/shared.rs`). « Enregistrer » est donc grisé, son
//! survol le dit, et Ctrl+S ne fait rien.

mod about;
mod edit;
mod file;
mod keys;
mod made;
mod montage;
mod windows;

pub(crate) use about::{about, toggle as toggle_about};
pub(crate) use keys::keys;
pub(crate) use windows::{Arrangement, arrangement};

use egui::{Button, MenuBar, Panel, Ui};

use super::style;
use crate::domain::{Edit, ProjectPath};
use crate::extension::Maker;
use crate::split::Pane;

/// Ce qu'une entrée de menu, ou sa touche, demande.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Command {
    NewProject,
    OpenProject,
    Recent(ProjectPath),
    Import,
    /// La recette neuve d'un générateur d'une extension active, à ses
    /// valeurs par défaut (SV-513).
    NewGenerated(Box<Edit>),
    Export,
    /// L'image du moniteur enregistrée en PNG (SV-448).
    SaveStill,
    /// Les chapitres `YouTube` copiés (SV-448).
    CopyChapters,
    CloseProject,
    Quit,
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    Duplicate,
    /// Les réglages de l'image copiés, collés sur la sélection (SV-466).
    PasteLooks,
    Delete,
    SelectAll,
    /// Les entrées du menu Montage (SV-466).
    Split,
    SplitAll,
    Marker,
    Fade,
    Link,
    Unlink,
    /// Imbriquer la sélection, désimbriquer le bloc (SV-525).
    Nest,
    Unnest,
    Freeze,
    SetIn,
    SetOut,
    ClearPoints,
    Extract,
    TrimPrevious,
    TrimNext,
    /// La boucle entre l'entrée et la sortie, mise ou ôtée (SV-481).
    Loop,
    NudgeLeft,
    NudgeRight,
    /// Les gestes de SV-468 : glisser, faire coulisser, rouler, choisir
    /// sous la tête de lecture.
    Slip(i64),
    Slide(i64),
    Roll,
    Under,
    ZoomIn,
    ZoomOut,
    Fit,
    /// Ouvrir cette pièce dans sa fenêtre, ou l'y rattacher (SV-456).
    Window(Pane),
    /// Tout rattacher à la fenêtre principale.
    AttachAll,
    /// Masquer ce panneau, ou le réafficher (SV-467).
    Mask(Pane),
    Shortcuts,
    About,
}

/// Ce qui peut être possible à l'instant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Able {
    /// Une scène montrée, sur laquelle monter.
    Montage,
    /// Aucun appel en vol ni geste tenu : une écriture peut partir.
    Free,
    Undo,
    Redo,
    /// Au moins un clip choisi.
    Chosen,
    /// Une copie à coller.
    Copied,
    /// Des réglages copiés à coller (SV-466).
    Looks,
    /// Des points d'entrée et de sortie, dans l'ordre (SV-466).
    Points,
    /// Le projet peut se fermer pour revenir à l'accueil.
    Close,
}

/// Ce qui est possible à l'instant, que les menus lisent pour griser.
#[derive(Debug, Clone, Default)]
pub(crate) struct Offer {
    pub(crate) able: Vec<Able>,
    /// Les projets récents à rouvrir.
    pub(crate) recents: Vec<ProjectPath>,
    /// Ce qui a sa fenêtre (SV-456) et ce qui est masqué (SV-467) ;
    /// `None` sans onglets autour, où rien ne se détache.
    pub(crate) windows: Option<Arrangement>,
    /// Les générateurs des extensions actives (SV-513), que « Nouveau
    /// média généré » propose.
    pub(crate) makers: Vec<Maker>,
}

impl Offer {
    pub(super) fn can(&self, able: Able) -> bool {
        self.able.contains(&able)
    }
}

/// Pourquoi une entrée de montage est grisée.
pub(super) const NO_PROJECT: &str = "Aucun projet ouvert";
/// La barre, en haut de `ui` ; la commande d'une entrée qu'on vient de
/// choisir.
pub(crate) fn bar(ui: &mut Ui, offer: &Offer) -> Option<Command> {
    Panel::top("menus")
        .frame(style::bar().inner_margin(egui::Margin::symmetric(8, 4)))
        .show(ui, |ui| {
            let mut chosen = None;
            MenuBar::new().ui(ui, |ui| {
                // Chaque menu se dessine à chaque image : `or`, pas
                // `or_else`, qui sauterait ceux d'après un choix.
                chosen = file::file(ui, offer)
                    .or(edit::edit(ui, offer))
                    .or(montage::montage(ui, offer))
                    .or(view(ui, offer))
                    .or(help(ui));
            });
            chosen
        })
        .inner
}

/// Une entrée, son raccourci en regard ; grisée avec `why` au survol si
/// elle n'est pas `enabled`. Sa commande si on vient de la choisir.
pub(super) fn entry(
    ui: &mut Ui,
    (label, keys): (&str, &str),
    enabled: Result<(), &str>,
    command: Command,
) -> Option<Command> {
    // Sans touche, pas de raccourci vide : il s'ajouterait au nom lu.
    let button = if keys.is_empty() {
        Button::new(label)
    } else {
        Button::new(label).shortcut_text(keys)
    };
    let response = ui.add_enabled(enabled.is_ok(), button);
    let response = match enabled {
        Err(why) => response.on_disabled_hover_text(why),
        Ok(()) => response,
    };
    response.clicked().then_some(command)
}

/// `Ok` si `possible`, la raison `why` sinon.
pub(super) const fn when(possible: bool, why: &str) -> Result<(), &str> {
    if possible { Ok(()) } else { Err(why) }
}

/// Le menu Affichage : le zoom de la timeline, et les fenêtres
/// détachées (SV-456, `menus/windows.rs`).
fn view(ui: &mut Ui, offer: &Offer) -> Option<Command> {
    let montage = when(offer.can(Able::Montage), NO_PROJECT);
    ui.menu_button("Affichage", |ui| {
        let zoomed = entry(ui, ("Zoomer", "+"), montage, Command::ZoomIn)
            .or(entry(ui, ("Dézoomer", "−"), montage, Command::ZoomOut))
            .or(entry(
                ui,
                ("Ajuster la timeline", "Maj+Z"),
                montage,
                Command::Fit,
            ));
        ui.separator();
        zoomed.or(windows::entries(ui, offer.windows.as_ref()))
    })
    .inner
    .flatten()
}

/// Le menu Aide.
fn help(ui: &mut Ui) -> Option<Command> {
    ui.menu_button("Aide", |ui| {
        entry(ui, ("Raccourcis", "F1"), Ok(()), Command::Shortcuts).or(entry(
            ui,
            ("À propos de Svarog", ""),
            Ok(()),
            Command::About,
        ))
    })
    .inner
    .flatten()
}
