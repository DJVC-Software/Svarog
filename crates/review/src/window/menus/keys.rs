//! Les touches propres aux menus (SV-418), lues avant l'écran pour
//! qu'elles mènent la même commande que leur entrée.

use egui::{Context, Event, InputState, Key, Modifiers};

use super::Command;
use super::windows::MASKABLE;
use crate::split::Pane;

/// La commande d'une touche propre aux menus, prise ; rien sous un champ
/// de texte, où Ctrl+A sélectionne le texte et non les clips.
pub(crate) fn keys(ctx: &Context) -> Option<Command> {
    let typing = ctx.text_edit_focused();
    ctx.input_mut(|input| {
        let mut key = |key| input.consume_key(Modifiers::COMMAND, key);
        let command = if key(Key::N) {
            Command::NewProject
        } else if key(Key::O) {
            Command::OpenProject
        } else if key(Key::I) {
            Command::Import
        } else if key(Key::E) {
            Command::Export
        } else if key(Key::W) {
            Command::CloseProject
        } else if key(Key::Q) {
            Command::Quit
        } else if !typing && key(Key::A) {
            Command::SelectAll
        } else if !typing && cut(input) {
            Command::Cut
        } else if !typing && input.consume_key(Modifiers::SHIFT, Key::Z) {
            // Comme Resolve : toute la timeline dans la vue (SV-466).
            Command::Fit
        } else {
            Command::Mask(panel(input)?)
        };
        Some(command)
    })
}

/// Ctrl+X, en touche ou en `Event::Cut`, la forme qu'eframe lui donne,
/// pris ; faux sans lui.
fn cut(input: &mut InputState) -> bool {
    let before = input.events.len();
    input.events.retain(|event| *event != Event::Cut);
    let evented = input.events.len() < before;
    input.consume_key(Modifiers::COMMAND, Key::X) || evented
}

/// F2, F3 ou F4, qui masquent ou réaffichent les sources, le moniteur
/// ou l'inspecteur (SV-467), pris ; `None` sans eux.
fn panel(input: &mut InputState) -> Option<Pane> {
    let keys = [Key::F2, Key::F3, Key::F4];
    let pressed = keys
        .into_iter()
        .position(|key| input.consume_key(Modifiers::NONE, key))?;
    MASKABLE.get(pressed).map(|(pane, _)| *pane)
}
