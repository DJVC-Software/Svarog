//! Les touches qui écrivent (SV-398, `window/grip/keyed.rs`) : S coupe
//! comme COMMAND+B, et l'une comme l'autre coupent toutes les pistes sans
//! clip choisi ; M pose un marqueur ; COMMAND+Z annule, COMMAND+MAJ+Z et
//! COMMAND+Y rétablissent. Chacune un seul appel, et aucune sous un champ
//! de texte.
//!
//! Le projet et ses abscisses sont décrits dans `mouse.rs` : un clic dans
//! la règle à 300 pixels pose la tête de lecture en 7,5 s, sur plan3 (clip
//! 8, piste 4) et sur la voix.

use std::error::Error as StdError;

use egui::{Key, Modifiers, pos2};
use egui_kittest::kittest::Queryable;
use serde_json::{Value, json};

use super::export::unfolded;
use super::mouse::{accepts, asked, edits, on, press, quiet, rect, release};
use super::screen::{calls, ranked};
use super::{Mode, Shown, TestResult};
use crate::client::tests::bench::like_main;
use crate::client::tests::stub::{Reply, Script};

/// Un clic à `x` pixels du bord gauche du temps : sur plan3 dans V1 si
/// `lane` le nomme, sinon dans la règle.
pub(super) fn click_at(shown: &mut Shown, lane: Option<&str>, x: f32) -> TestResult {
    let point = on(shown, "V1", x)?;
    let point = match lane {
        Some(_) => point,
        None => pos2(point.x, rect(shown, "00:00:00.000")?.center().y),
    };
    press(shown, point, &[]);
    release(shown, point);
    Ok(())
}

/// La scène lue, plan3 choisi si `chosen`, la tête de lecture en 7,5 s,
/// puis `modifiers`+`key` ; chaque `timeline_edit` que le bouchon a reçu.
fn keyed(chosen: bool, modifiers: Modifiers, key: Key) -> Result<Vec<Value>, Box<dyn StdError>> {
    let mut shown = Shown::new(Mode::Serve, accepts)?;
    shown.until_shown("voix.wav")?;
    if chosen {
        click_at(&mut shown, Some("V1"), 300.0)?;
    }
    click_at(&mut shown, None, 300.0)?;
    shown.harness.key_press_modifiers(modifiers, key);
    shown.harness.step();
    shown.until_answered()?;
    Ok(edits(&shown))
}

/// LE CRITÈRE : S coupe plan3, le clip choisi, à la tête de lecture.
///
/// La mutation qu'elle tue, dans `window/grip/keyed.rs` : S jamais lu.
#[test]
fn s_cuts_the_chosen_clip_at_the_playhead() -> TestResult {
    let cut = json!({ "op": "split", "track_id": "4", "at": "15/2" });
    assert_eq!(keyed(true, Modifiers::NONE, Key::S)?, [cut]);
    Ok(())
}

/// LE CRITÈRE : sans clip choisi, S coupe toutes les pistes, d'un seul
/// `split_all`.
///
/// La mutation qu'elle tue : la coupe sans clip choisi qui ne rend rien.
#[test]
fn s_with_nothing_chosen_cuts_every_track() -> TestResult {
    let all = json!({ "op": "split_all", "at": "15/2" });
    assert_eq!(keyed(false, Modifiers::NONE, Key::S)?, [all]);
    Ok(())
}

/// COMMAND+B sans clip choisi coupe aussi toutes les pistes.
///
/// La mutation qu'elle tue : COMMAND+B lu à part de S, sans le repli.
#[test]
fn command_b_with_nothing_chosen_cuts_every_track() -> TestResult {
    let all = json!({ "op": "split_all", "at": "15/2" });
    assert_eq!(keyed(false, Modifiers::COMMAND, Key::B)?, [all]);
    Ok(())
}

/// LE CRITÈRE : M pose un seul marqueur jaune à la tête de lecture.
///
/// La mutation qu'elle tue : le marqueur posé en zéro, et non à la tête de
/// lecture.
#[test]
fn m_sets_one_marker_at_the_playhead() -> TestResult {
    let marker = json!({ "op": "set_marker", "at": "15/2", "label": "Marqueur",
                         "color": "yellow" });
    assert_eq!(keyed(false, Modifiers::NONE, Key::M)?, [marker]);
    Ok(())
}

/// Le projet de test, dont l'historique peut défaire et refaire.
fn walkable(method: &str, params: &Value) -> Reply {
    let rank = json!({ "history_position": 1, "next_undo": "move",
                       "redo_position": 2, "next_redo": "move" });
    ranked(method, params, &rank)
}

/// `modifiers`+`key` pressé sur une scène que `serve` sert, puis la
/// réponse.
fn walked(serve: Script, modifiers: Modifiers, key: Key) -> Result<Shown, Box<dyn StdError>> {
    let mut shown = Shown::new(Mode::Serve, serve)?;
    shown.until_shown("voix.wav")?;
    shown.harness.key_press_modifiers(modifiers, key);
    shown.harness.step();
    shown.until_answered()?;
    Ok(shown)
}

/// LE CRITÈRE : COMMAND+Z envoie un seul `timeline_undo`, et rien d'autre.
///
/// La mutation qu'elle tue : COMMAND+Z lu après COMMAND+MAJ+Z mal ordonné,
/// qui rétablit.
#[test]
fn command_z_sends_one_undo() -> TestResult {
    let shown = walked(walkable, Modifiers::COMMAND, Key::Z)?;
    assert_eq!(calls(&shown, "timeline_undo"), [json!({})]);
    assert_eq!(calls(&shown, "timeline_redo"), Vec::<Value>::new());
    Ok(())
}

/// LE CRITÈRE : COMMAND+MAJ+Z envoie un seul `timeline_redo`.
///
/// La mutation qu'elle tue : COMMAND+Z lu avant COMMAND+MAJ+Z, qui prend
/// la touche sous MAJ et annule.
#[test]
fn command_shift_z_sends_one_redo() -> TestResult {
    let shown = walked(walkable, Modifiers::COMMAND | Modifiers::SHIFT, Key::Z)?;
    assert_eq!(calls(&shown, "timeline_redo"), [json!({})]);
    assert_eq!(calls(&shown, "timeline_undo"), Vec::<Value>::new());
    Ok(())
}

/// COMMAND+Y rétablit comme COMMAND+MAJ+Z.
#[test]
fn command_y_sends_one_redo() -> TestResult {
    let shown = walked(walkable, Modifiers::COMMAND, Key::Y)?;
    assert_eq!(calls(&shown, "timeline_redo"), [json!({})]);
    Ok(())
}

/// Sur un historique vide, COMMAND+Z n'envoie rien.
///
/// La mutation qu'elle tue : l'annulation partie sans lire l'historique.
#[test]
fn an_empty_history_makes_command_z_send_nothing() -> TestResult {
    let shown = walked(like_main, Modifiers::COMMAND, Key::Z)?;
    assert!(quiet(&shown), "une réponse de trop");
    assert_eq!(calls(&shown, "timeline_undo"), Vec::<Value>::new());
    Ok(())
}

/// LE CRITÈRE : plan3 choisi et la tête de lecture sur lui, le champ
/// `Fichier` de l'export tenant le clavier, ni S, ni M, ni COMMAND+Z, ni
/// COMMAND+MAJ+Z n'envoient quoi que ce soit.
///
/// La mutation qu'elle tue : la garde du champ de texte retirée de
/// `window/grip/keyed.rs`.
#[test]
fn no_writing_key_sends_anything_while_a_text_field_holds_the_keyboard() -> TestResult {
    let mut shown = Shown::new(Mode::Serve, walkable)?;
    shown.until_shown("voix.wav")?;
    click_at(&mut shown, Some("V1"), 300.0)?;
    click_at(&mut shown, None, 300.0)?;
    unfolded(&mut shown)?;
    shown
        .harness
        .get_by_role_and_label(egui::accesskit::Role::TextInput, "Fichier")
        .focus();
    shown.harness.step();
    let before = asked(&shown);
    let command_shift = Modifiers::COMMAND | Modifiers::SHIFT;
    for (modifiers, key) in [
        (Modifiers::NONE, Key::S),
        (Modifiers::NONE, Key::M),
        (Modifiers::COMMAND, Key::Z),
        (command_shift, Key::Z),
    ] {
        shown.harness.key_press_modifiers(modifiers, key);
        shown.harness.step();
    }
    assert!(quiet(&shown), "une écriture partie du champ");
    assert_eq!(asked(&shown) - before, 0);
    Ok(())
}
