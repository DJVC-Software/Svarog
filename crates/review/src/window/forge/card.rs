//! Les cartes du fil (SV-472) : la demande, son fournisseur, et ce
//! qu'elle a rendu. Un résultat s'écoute au rond de la bibliothèque, se
//! glisse sur la timeline (ou sur la zone de l'exemple) par son nom, et se
//! reprend : Encore, Plus court, Variante. Il se range dans la
//! bibliothèque, ou se pose à la tête de lecture.

use std::path::PathBuf;

use egui::{Color32, RichText, Sense, Ui};

use super::super::Ask;
use super::super::shelves::{self, Lifted};
use super::super::style::{self, MUTED, TOLD};
use super::written;
use crate::forge::{self, Forge, Outcome, Turn};
use crate::look::ACCENT;
use crate::shelf::Shelves;

/// Le bouton qui renvoie la même demande.
pub(in crate::window) const AGAIN: &str = "Encore";
/// Le bouton qui la renvoie plus courte.
pub(in crate::window) const SHORTER: &str = "Plus court";
/// Le bouton qui la remet dans le champ.
pub(in crate::window) const VARY: &str = "Variante";
/// Le bouton qui range le résultat dans la bibliothèque.
pub(in crate::window) const SHELVE: &str = "Ajouter à la bibliothèque";

/// Ce qu'un clic sur une carte demande.
pub(super) enum Gesture {
    Listen(PathBuf),
    Again(u32),
    Shorter(u32),
    Vary(u32),
    Shelve(u32),
    Lay(u32),
    /// Un texte, posé comme titre (SV-473).
    Title(u32),
    /// Un texte, en légende de Diffusion › Publier.
    Caption(u32),
    /// Un style, posé sur les titres choisis.
    Apply(u32),
    /// Un style, gardé parmi les préréglages du panneau « Textes ».
    Keep(u32),
}

/// Le fil, une carte par tour ; la pose demandée, s'il y en a une.
pub(super) fn thread(
    ui: &mut Ui,
    forge: &mut Forge,
    (mut shelves, titles): (Option<&mut Shelves>, usize),
) -> Option<Ask> {
    if forge.thread.turns.is_empty() {
        let said = "Décris un son, une musique, la phrase d'une voix, un texte ou un style : \
                    le résultat arrive ici.";
        ui.label(RichText::new(said).color(MUTED));
        return None;
    }
    let playing = shelves
        .as_deref_mut()
        .and_then(|shelves| shelves.listening(None));
    let mut gesture = None;
    for turn in &forge.thread.turns {
        let file = forge.file(turn.id);
        let on = file.is_some() && file == playing;
        gesture = card(ui, turn, (file, on), titles).or(gesture);
        ui.add_space(4.0);
    }
    act(forge, gesture?, shelves)
}

/// Ce que `gesture` fait du fil ; la pose qu'il demande à la fenêtre.
fn act(forge: &mut Forge, gesture: Gesture, shelves: Option<&mut Shelves>) -> Option<Ask> {
    match gesture {
        Gesture::Listen(path) => {
            let _ = shelves?.listening(Some(&path));
        }
        Gesture::Again(id) => forge.again(id),
        Gesture::Shorter(id) => forge.shorter(id),
        Gesture::Vary(id) => forge.vary(id),
        Gesture::Shelve(id) => {
            let root = shelves?.folder().parent()?.to_path_buf();
            let name = forge.thread.turn(id)?.request.prompt.clone();
            forge.shelve(id, &root, &name);
        }
        Gesture::Lay(id) => {
            let kind = forge.thread.turn(id)?.request.kind;
            return Some(Ask::Shelve(forge.file(id)?, forge::shelf(kind), None));
        }
        Gesture::Title(id) | Gesture::Caption(id) | Gesture::Apply(id) | Gesture::Keep(id) => {
            return written::act(forge, gesture, id);
        }
    }
    None
}

/// La carte de `turn`, `file` son résultat, `on` s'il s'écoute, sous
/// `titles` titres choisis.
fn card(
    ui: &mut Ui,
    turn: &Turn,
    (file, on): (Option<PathBuf>, bool),
    titles: usize,
) -> Option<Gesture> {
    style::card()
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let request = &turn.request;
            let head = format!("{} · {}", written::kind(request), request.provider);
            ui.label(RichText::new(head).size(style::DETAIL).color(MUTED));
            ui.label(RichText::new(&request.prompt).color(Color32::from_gray(225)));
            match (&turn.outcome, file) {
                (Outcome::Made { file: name }, Some(path)) => made(ui, turn, (name, path), on),
                (Outcome::Written(text), _) => written::words(ui, turn, text),
                (Outcome::Styled(styling), _) => written::styled(ui, turn, styling, titles),
                (Outcome::Waiting, _) => waiting(ui),
                (Outcome::Failed(why), _) => failed(ui, turn, why),
                _ => failed(ui, turn, "interrompue : rien n'a été refait"),
            }
        })
        .inner
}

fn waiting(ui: &mut Ui) -> Option<Gesture> {
    ui.horizontal(|ui| {
        ui.spinner();
        ui.label(RichText::new("en cours…").color(MUTED));
    });
    None
}

/// Un tour qui n'a rien rendu : pourquoi, et Encore pour le refaire.
fn failed(ui: &mut Ui, turn: &Turn, why: &str) -> Option<Gesture> {
    ui.label(RichText::new(why).color(TOLD));
    ui.button(AGAIN)
        .clicked()
        .then_some(Gesture::Again(turn.id))
}

/// Un résultat : l'écoute, son nom à glisser, et ses gestes.
fn made(ui: &mut Ui, turn: &Turn, (name, path): (&str, PathBuf), on: bool) -> Option<Gesture> {
    let listened = ui
        .horizontal(|ui| {
            let listen = shelves::knob(ui, on).clicked();
            let color = if on { ACCENT } else { Color32::from_gray(225) };
            let label = egui::Label::new(RichText::new(name).color(color)).truncate();
            let label = ui.add(label.sense(Sense::click_and_drag()));
            let shelf = forge::shelf(turn.request.kind);
            label.dnd_set_drag_payload(Lifted {
                path: path.clone(),
                shelf,
            });
            label.on_hover_text("Glisser sur la timeline, ou sur l'exemple");
            listen
        })
        .inner;
    let retaken = ui.horizontal_wrapped(|ui| retake(ui, turn)).inner;
    let kept = ui.horizontal_wrapped(|ui| keep(ui, turn)).inner;
    listened
        .then_some(Gesture::Listen(path))
        .or(retaken)
        .or(kept)
}

/// Encore, Plus court, Variante.
pub(super) fn retake(ui: &mut Ui, turn: &Turn) -> Option<Gesture> {
    let id = turn.id;
    let again = ui
        .button(AGAIN)
        .on_hover_text("La même demande, une autre prise");
    let shorter = ui
        .add_enabled(turn.request.millis.is_some(), egui::Button::new(SHORTER))
        .on_hover_text("La même demande, deux fois plus courte")
        .on_disabled_hover_text("Sans durée demandée, rien à raccourcir");
    let vary = ui
        .button(VARY)
        .on_hover_text("Remettre la demande dans le champ");
    if again.clicked() {
        Some(Gesture::Again(id))
    } else if shorter.clicked() {
        Some(Gesture::Shorter(id))
    } else {
        vary.clicked().then_some(Gesture::Vary(id))
    }
}

/// Ajouter à la bibliothèque, ou où il a été rangé ; et Poser.
fn keep(ui: &mut Ui, turn: &Turn) -> Option<Gesture> {
    let mut gesture = None;
    match &turn.shelved {
        Some(place) => {
            ui.label(RichText::new(format!("Rangé dans {place}")).color(MUTED));
        }
        None => {
            if ui.button(SHELVE).clicked() {
                gesture = Some(Gesture::Shelve(turn.id));
            }
        }
    }
    let lay = ui
        .button("Poser")
        .on_hover_text("Poser à la tête de lecture");
    lay.clicked().then_some(Gesture::Lay(turn.id)).or(gesture)
}
