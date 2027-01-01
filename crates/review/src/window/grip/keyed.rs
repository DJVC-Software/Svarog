//! Les touches qui écrivent (SV-344, SV-398, SV-399) : la coupe, le
//! marqueur, annuler et rétablir, copier, coller, dupliquer ; chacune une
//! seule écriture, ou rien (`action.rs`).
//!
//! **La coupe.** COMMAND+MAJ+B coupe toutes les pistes à la tête de
//! lecture, d'un seul `split_all`, clip choisi ou non (SV-344). COMMAND+B,
//! et S comme dans Premiere, coupent le clip choisi ; sans clip ni calque
//! choisi, toutes les pistes, comme `CapCut` coupe sans sélection.
//!
//! **M pose un marqueur** à la tête de lecture ; **COMMAND+Z annule**,
//! **COMMAND+MAJ+Z et COMMAND+Y rétablissent**, quand l'historique lu le
//! permet, comme `Annuler` et `Rétablir` de la barre.
//!
//! **COMMAND+C, COMMAND+V, COMMAND+D** copient, collent, dupliquent.
//! eframe ne rend pas COMMAND+C et COMMAND+V en touches mais en
//! `Event::Copy` et `Event::Paste` ; les deux formes se lisent. Copier met
//! un mot dans le presse-papiers du système : eframe ne rend `Event::Paste`
//! que si ce presse-papiers porte du texte.
//!
//! **COMMAND+ALT+V colle les réglages** de l'image copiés avec le clip,
//! **ALT+GAUCHE et ALT+DROITE décalent** la sélection d'une trame
//! (SV-466). Lus avant les autres : egui tient COMMAND+V et la flèche
//! seule pour pressées sous ALT aussi.
//!
//! **COMMAND+ALT+GAUCHE et COMMAND+ALT+DROITE glissent** le contenu du
//! clip, **ALT+VIRGULE et ALT+POINT le font coulisser**, **MAJ+E roule**
//! la coupe la plus proche jusqu'à la tête, **D choisit** le clip sous
//! elle (SV-468), comme dans Premiere.
//!
//! **COMMAND+G imbrique** la sélection, **COMMAND+MAJ+G désimbrique** le
//! bloc du dernier clic (SV-525), comme Premiere et Final Cut.
//!
//! **COMMAND+MAJ d'abord.** egui tient COMMAND+B pour pressé sous MAJ
//! aussi (`Modifiers::matches_logically`) : lu en premier, COMMAND+B
//! prendrait COMMAND+MAJ+B, et COMMAND+Z prendrait COMMAND+MAJ+Z.
//!
//! **Rien sous un champ de texte** : il y couperait sous un texte qu'on
//! tape, y annulerait ce qu'on écrit au lieu de ce qu'on monte, et y
//! collerait un clip au lieu d'un mot. Un bouton qui tient le clavier,
//! pris par Tab, n'arrête rien.

use egui::{Event, InputState, Key, Modifiers, Ui};

use super::menu::CLIPBOARD;
use super::{Action, Hand};
use crate::domain::{Edit, Glide, Scene, Stage};

/// COMMAND+MAJ, sous lequel B coupe tout et Z rétablit.
const ALL: Modifiers = Modifiers::COMMAND.plus(Modifiers::SHIFT);
/// COMMAND+ALT, sous lequel V colle les réglages (SV-466).
const LOOKS: Modifiers = Modifiers::COMMAND.plus(Modifiers::ALT);

impl Hand {
    /// L'écriture qu'une touche demande à la vue qui montre `stage`, Suppr
    /// compris (`scrap.rs`), sauf quand un champ de texte tient le clavier.
    pub(in crate::window) fn keyed(
        &mut self,
        ui: &Ui,
        scene: &Scene,
        stage: &Stage,
    ) -> Option<Edit> {
        if ui.ctx().text_edit_focused() {
            return None;
        }
        let Some(action) = ui.ctx().input_mut(pressed) else {
            return self.scrap(ui, scene, stage);
        };
        if action == Action::Copy {
            ui.ctx().copy_text(CLIPBOARD.to_owned());
        }
        self.act(scene, stage, action)
    }
}

/// La touche qui écrit pressée pendant l'image, prise ; `None` sans elle.
fn pressed(input: &mut InputState) -> Option<Action> {
    if let Some(action) = glided(input).or_else(|| held_alt(input)) {
        return Some(action);
    }
    if let Some(action) = clipboard(input) {
        return Some(action);
    }
    let mut key = |modifiers, key| input.consume_key(modifiers, key);
    let action = if key(ALL, Key::B) {
        Action::SplitAll
    } else if key(ALL, Key::G) {
        Action::Unnest
    } else if key(Modifiers::COMMAND, Key::G) {
        Action::Nest
    } else if key(Modifiers::COMMAND, Key::B) || key(Modifiers::NONE, Key::S) {
        Action::Split
    } else if key(ALL, Key::Z) || key(Modifiers::COMMAND, Key::Y) {
        Action::Redo
    } else if key(Modifiers::COMMAND, Key::Z) {
        Action::Undo
    } else if key(Modifiers::COMMAND, Key::D) {
        Action::Duplicate
    } else if key(Modifiers::COMMAND, Key::T) {
        Action::Fade(None)
    } else if key(Modifiers::NONE, Key::M) {
        Action::Marker
    } else if key(Modifiers::SHIFT, Key::E) {
        Action::Roll
    } else if key(Modifiers::NONE, Key::D) {
        Action::Under
    } else {
        return None;
    };
    Some(action)
}

/// COMMAND+ALT+V, qui colle les réglages, ou ALT+flèche, qui décale d'une
/// trame (SV-466), pris ; `None` sans eux. COMMAND+ALT+V rend aussi un
/// `Event::Paste` dans eframe, retiré ici : il collerait les clips en
/// plus des réglages.
fn held_alt(input: &mut InputState) -> Option<Action> {
    if input.consume_key(LOOKS, Key::V) {
        input
            .events
            .retain(|event| !matches!(event, Event::Paste(_)));
        return Some(Action::PasteLooks);
    }
    if input.consume_key(Modifiers::ALT, Key::ArrowLeft) {
        return Some(Action::Nudge(-1));
    }
    input
        .consume_key(Modifiers::ALT, Key::ArrowRight)
        .then_some(Action::Nudge(1))
}

/// COMMAND+ALT+flèche, qui glisse le contenu du clip d'une trame, ou
/// ALT+virgule et ALT+point, qui le font coulisser (SV-468), pris ; `None`
/// sans eux. Lus avant ALT+flèche, qui décale.
fn glided(input: &mut InputState) -> Option<Action> {
    let found = [
        (LOOKS, Key::ArrowLeft, Glide::Slip, -1),
        (LOOKS, Key::ArrowRight, Glide::Slip, 1),
        (Modifiers::ALT, Key::Comma, Glide::Slide, -1),
        (Modifiers::ALT, Key::Period, Glide::Slide, 1),
    ]
    .into_iter()
    .find(|(modifiers, key, ..)| input.consume_key(*modifiers, *key))?;
    let (.., glide, frames) = found;
    Some(Action::Glide(glide, frames))
}

/// COMMAND+C ou COMMAND+V, en touche ou en événement du presse-papiers,
/// pris ; `None` sans eux.
fn clipboard(input: &mut InputState) -> Option<Action> {
    let mut found = None;
    input.events.retain(|event| {
        let action = match event {
            Event::Copy => Action::Copy,
            Event::Paste(_) => Action::Paste,
            _ => return true,
        };
        found = found.or(Some(action));
        false
    });
    if input.consume_key(Modifiers::COMMAND, Key::C) {
        found = found.or(Some(Action::Copy));
    }
    if input.consume_key(Modifiers::COMMAND, Key::V) {
        found = found.or(Some(Action::Paste));
    }
    found
}
