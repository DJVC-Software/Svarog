//! Ce que coupe le clavier quand un widget le tient (SV-344, SV-351,
//! `window/grip.rs`) : un champ de texte arrête COMMAND+MAJ+B, qui
//! couperait toutes les pistes sous un texte qu'on tape ; un bouton que Tab
//! a pris n'arrête ni COMMAND+B ni COMMAND+MAJ+B.
//!
//! Les projets et leurs abscisses sont décrits dans `mouse.rs` et
//! `titles.rs`.

use std::error::Error as StdError;

use egui::accesskit::Role;
use egui::{Key, Modifiers, pos2};
use egui_kittest::kittest::{AccessKitNode, NodeT, Queryable};
use serde_json::{Value, json};

use super::mouse::{accepts, edits, on, press, rect, release};
use super::titles::{choose, titling};
use super::{Mode, Shown, TestResult};

/// COMMAND+MAJ+B, la coupe de toutes les pistes.
const ALL: Modifiers = Modifiers::COMMAND.plus(Modifiers::SHIFT);

/// Vrai du nœud qui tient le clavier.
fn holds_the_keyboard(node: &AccessKitNode<'_>) -> bool {
    node.is_focused()
}

/// Plan3 choisi, la tête de lecture en 7,5 s sur lui, sur la voix aussi,
/// puis Tab, qui donne le clavier au premier widget qui le prend, un
/// bouton : `modifiers`+B pressé alors, et chaque `timeline_edit` que le
/// bouchon a reçu.
fn cut_under_a_focused_button(modifiers: Modifiers) -> Result<Vec<Value>, Box<dyn StdError>> {
    let mut shown = Shown::new(Mode::Serve, accepts)?;
    shown.until_shown("voix.wav")?;
    let middle = on(&shown, "V1", 300.0)?;
    press(&mut shown, middle, &[]);
    release(&mut shown, middle);
    let tick = pos2(middle.x, rect(&shown, "00:00:00.000")?.center().y);
    press(&mut shown, tick, &[]);
    release(&mut shown, tick);
    shown.harness.key_press(Key::Tab);
    shown.harness.step();
    let focused = shown.harness.query_all_by(holds_the_keyboard);
    let roles: Vec<Role> = focused.map(|node| node.accesskit_node().role()).collect();
    assert_eq!(roles, [Role::Button]);
    shown.harness.key_press_modifiers(modifiers, Key::B);
    shown.harness.step();
    shown.until_answered()?;
    Ok(edits(&shown))
}

/// COMMAND+B coupe plan3 à la tête de lecture, un bouton tenant le clavier.
///
/// La mutation qu'elle tue, dans `window/grip.rs` : la coupe muette tant
/// qu'un widget, quel qu'il soit, tient le clavier.
#[test]
fn command_b_cuts_the_chosen_clip_while_a_button_holds_the_keyboard() -> TestResult {
    let cut = json!({ "op": "split", "track_id": "4", "at": "15/2" });
    assert_eq!(cut_under_a_focused_button(Modifiers::COMMAND)?, [cut]);
    Ok(())
}

/// COMMAND+MAJ+B coupe toutes les pistes à la tête de lecture, un bouton
/// tenant le clavier.
///
/// La mutation qu'elle tue, dans `window/grip.rs` : la coupe de toutes les
/// pistes muette tant qu'un widget, et non un champ de texte, tient le
/// clavier.
#[test]
fn command_shift_b_cuts_every_track_while_a_button_holds_the_keyboard() -> TestResult {
    let cut = json!({ "op": "split_all", "at": "15/2" });
    assert_eq!(cut_under_a_focused_button(ALL)?, [cut]);
    Ok(())
}

/// COMMAND+MAJ+B tapé pendant que le champ du texte tient le clavier ne
/// coupe rien : aucun `timeline_edit`.
///
/// La mutation qu'elle tue, dans `window/grip.rs` : la touche lue sous un
/// champ qui tient le clavier, et la coupe de toutes les pistes part.
#[test]
fn command_shift_b_typed_in_a_field_cuts_nothing() -> TestResult {
    let mut shown = Shown::wide(titling)?;
    shown.until_shown("Générique")?;
    choose(&mut shown, "Ouverture")?;
    shown.harness.get_by_label("Texte").click();
    shown.harness.step();
    shown.harness.key_press_modifiers(ALL, Key::B);
    shown.harness.step();
    // Partie, la coupe serait en vol : sa réponse attendue, le bouchon
    // l'aurait comptée.
    shown.until_answered()?;
    assert_eq!(edits(&shown), Vec::<Value>::new());
    Ok(())
}
