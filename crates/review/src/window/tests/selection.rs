//! La sélection de plusieurs clips, copier, coller, dupliquer et le menu
//! du clic droit (SV-399, `window/grip/pick.rs`, `action.rs`, `menu.rs`,
//! `window/sweep.rs`) : choisir n'appelle rien, et chaque écriture part en
//! un seul appel.
//!
//! Le projet et ses abscisses sont décrits dans `mouse.rs` : sur V1 (piste
//! 4), plan1 (clip 6, média 0) sur [0, 120) pixels, plan2 (clip 7, média 1)
//! sur [120, 240), plan3 (clip 8) sur [240, 360), chacun jouant [1/2, 7/2)
//! de son média ; sur Voix (piste 5), la voix (clip 9) sur [40, 440).

use std::error::Error as StdError;

use egui::{Event, Key, Modifiers, Pos2};
use egui_kittest::kittest::Queryable;
use serde_json::{Value, json};

use super::export::unfolded;
use super::keyed::click_at;
use super::mouse::{accepts, asked, edits, on, quiet};
use super::{Mode, Shown, TestResult};
use crate::client::tests::stub::Reply;
use crate::client::tests::writing::served;

/// La scène lue sur `serve`.
pub(super) fn shown(serve: fn(&str, &Value) -> Reply) -> Result<Shown, Box<dyn StdError>> {
    let mut shown = Shown::new(Mode::Serve, serve)?;
    shown.until_shown("voix.wav")?;
    Ok(shown)
}

/// Un clic sur le clip `label`, `modifiers` tenus.
pub(super) fn click(shown: &mut Shown, label: &str, modifiers: Modifiers) {
    shown.harness.get_by_label(label).click_modifiers(modifiers);
    shown.harness.step();
}

/// `modifiers`+`key`, puis la réponse de l'écriture qui part peut-être.
pub(super) fn key(shown: &mut Shown, modifiers: Modifiers, pressed: Key) -> TestResult {
    shown.harness.key_press_modifiers(modifiers, pressed);
    shown.harness.step();
    shown.until_answered()
}

/// Un glissé de `from` à `to`, puis le relâchement.
fn sweep(shown: &mut Shown, from: Pos2, to: Pos2) {
    shown.harness.hover_at(from);
    shown.harness.drag_at(from);
    shown.harness.step();
    shown.harness.hover_at(to);
    shown.harness.step();
    shown.harness.step();
    shown.harness.drop_at(to);
    shown.harness.step();
}

/// LE CRITÈRE : un clic sur plan1, Maj+clic sur plan2, puis Suppr : les
/// deux partent d'un seul `ripple_delete_clips`.
///
/// La mutation qu'elle tue, dans `window/grip/pick.rs` : Maj+clic qui
/// remplace la sélection au lieu d'y ajouter.
#[test]
fn shift_click_adds_a_clip_and_delete_removes_both_in_one_call() -> TestResult {
    let mut shown = shown(accepts)?;
    click(&mut shown, "plan1.mp4", Modifiers::NONE);
    click(&mut shown, "plan2.mp4", Modifiers::SHIFT);
    key(&mut shown, Modifiers::NONE, Key::Delete)?;
    let scrap = json!({ "op": "ripple_delete_clips", "clip_ids": ["6", "7"] });
    assert_eq!(edits(&shown), [scrap]);
    Ok(())
}

/// Ctrl+clic sur un clip choisi le retire de la sélection.
///
/// La mutation qu'elle tue : le clic ajoutant qui ne retire jamais.
#[test]
fn command_click_takes_a_chosen_clip_out_of_the_selection() -> TestResult {
    let mut shown = shown(accepts)?;
    click(&mut shown, "plan1.mp4", Modifiers::NONE);
    click(&mut shown, "plan2.mp4", Modifiers::SHIFT);
    click(&mut shown, "plan1.mp4", Modifiers::COMMAND);
    key(&mut shown, Modifiers::NONE, Key::Delete)?;
    let scrap = json!({ "op": "ripple_delete_clips", "clip_ids": ["7"] });
    assert_eq!(edits(&shown), [scrap]);
    Ok(())
}

/// LE CRITÈRE : un rectangle tiré du vide de V1 jusqu'à la voix choisit
/// plan2, plan3 et la voix, sans appel ; Maj+Suppr les retire d'un seul
/// `lift_clips`.
///
/// La mutation qu'elle tue, dans `window/sweep.rs` : les rangées comptées
/// sans le défilement, ou le rectangle qui ne prend que la première piste.
#[test]
fn a_dragged_rectangle_chooses_the_clips_it_touches() -> TestResult {
    let mut shown = shown(accepts)?;
    let before = asked(&shown);
    let (from, to) = (on(&shown, "V1", 400.0)?, on(&shown, "Voix", 150.0)?);
    sweep(&mut shown, from, to);
    assert!(quiet(&shown), "un appel au balayage");
    assert_eq!(asked(&shown) - before, 0);
    key(&mut shown, Modifiers::SHIFT, Key::Delete)?;
    let lift = json!({ "op": "lift_clips", "clip_ids": ["7", "8", "9"] });
    assert_eq!(edits(&shown), [lift]);
    Ok(())
}

/// Un clic dans le vide des pistes vide la sélection : Suppr ne retire
/// plus rien.
#[test]
fn a_click_in_the_void_clears_the_selection() -> TestResult {
    let mut shown = shown(accepts)?;
    click(&mut shown, "plan2.mp4", Modifiers::NONE);
    let void = on(&shown, "V1", 400.0)?;
    shown.harness.hover_at(void);
    shown.harness.drag_at(void);
    shown.harness.step();
    shown.harness.drop_at(void);
    shown.harness.step();
    key(&mut shown, Modifiers::NONE, Key::Delete)?;
    assert!(quiet(&shown), "un retrait parti");
    assert_eq!(edits(&shown), Vec::<Value>::new());
    Ok(())
}

/// L'écrasement de plan1 copié, collé en 7,5 s sur V1.
fn pasted_plan1() -> Value {
    let source = json!({ "media_id": "0", "start": "1/2", "duration": "3/1" });
    json!({ "op": "overwrite", "track_id": "4", "at": "15/2", "source": source })
}

/// LE CRITÈRE : plan1 choisi, Ctrl+C, la tête de lecture en 7,5 s, Ctrl+V :
/// un seul `overwrite` de son média sur sa piste, à la tête de lecture.
///
/// La mutation qu'elle tue, dans `domain/edit/copy.rs` : le collage posé
/// au début du clip copié, et non à la tête de lecture.
#[test]
fn command_c_then_command_v_overwrites_the_copy_at_the_playhead() -> TestResult {
    let mut shown = shown(accepts)?;
    click(&mut shown, "plan1.mp4", Modifiers::NONE);
    key(&mut shown, Modifiers::COMMAND, Key::C)?;
    click_at(&mut shown, None, 300.0)?;
    key(&mut shown, Modifiers::COMMAND, Key::V)?;
    assert_eq!(edits(&shown), [pasted_plan1()]);
    Ok(())
}

/// Ce que rend eframe pour Ctrl+C et Ctrl+V, `Event::Copy` et
/// `Event::Paste`, copie et colle de même.
///
/// La mutation qu'elle tue, dans `window/grip/keyed.rs` : seules les
/// touches lues, et rien ne se copie dans la vraie fenêtre.
#[test]
fn the_clipboard_events_of_eframe_copy_and_paste_too() -> TestResult {
    let mut shown = shown(accepts)?;
    click(&mut shown, "plan1.mp4", Modifiers::NONE);
    shown.harness.event(Event::Copy);
    shown.harness.step();
    click_at(&mut shown, None, 300.0)?;
    shown.harness.event(Event::Paste("clip Svarog".to_owned()));
    shown.harness.step();
    shown.until_answered()?;
    assert_eq!(edits(&shown), [pasted_plan1()]);
    Ok(())
}

/// LE CRITÈRE : plan2 choisi, Ctrl+D insère sa copie juste après lui, en
/// 6 s sur V1, d'un seul `insert`.
///
/// La mutation qu'elle tue : la copie insérée au début du clip.
#[test]
fn command_d_inserts_a_copy_right_after_the_clip() -> TestResult {
    let mut shown = shown(accepts)?;
    click(&mut shown, "plan2.mp4", Modifiers::NONE);
    key(&mut shown, Modifiers::COMMAND, Key::D)?;
    let source = json!({ "media_id": "1", "start": "1/2", "duration": "3/1" });
    let insert = json!({ "op": "insert", "track_id": "4", "at": "6/1", "source": source });
    assert_eq!(edits(&shown), [insert]);
    Ok(())
}

/// Plan1 lu à la vitesse 2 : ni copié, ni dupliqué ; aucun appel.
///
/// La mutation qu'elle tue, dans `domain/edit/copy.rs` : la vitesse jamais
/// lue, et une copie collée à une autre durée que l'original.
#[test]
fn a_clip_at_another_speed_is_neither_copied_nor_duplicated() -> TestResult {
    fn fast(method: &str, params: &Value) -> Reply {
        match params["name"].as_str() {
            Some("timeline_inspect") => served(|page| page["clips"][0]["speed"] = json!("2/1")),
            _ => accepts(method, params),
        }
    }
    let mut shown = shown(fast)?;
    click(&mut shown, "plan1.mp4", Modifiers::NONE);
    key(&mut shown, Modifiers::COMMAND, Key::C)?;
    key(&mut shown, Modifiers::COMMAND, Key::V)?;
    key(&mut shown, Modifiers::COMMAND, Key::D)?;
    assert!(quiet(&shown), "une écriture partie");
    assert_eq!(edits(&shown), Vec::<Value>::new());
    Ok(())
}

/// Un clic droit sur `label`, puis un clic sur l'entrée `entry` du menu,
/// et la réponse. Une entrée se nomme avec son raccourci, que le menu
/// montre en regard.
pub(super) fn from_menu(shown: &mut Shown, label: &str, entry: &str) -> TestResult {
    shown.harness.get_by_label(label).click_secondary();
    shown.harness.step();
    shown.harness.step();
    shown.harness.get_by_label(entry).click();
    shown.harness.step();
    shown.until_answered()
}

/// LE CRITÈRE : un clic droit sur plan2, que rien ne choisissait, puis
/// « Supprimer » : plan2 seul part, d'un seul `ripple_delete_clips`.
///
/// La mutation qu'elle tue, dans `window/grip.rs` : le clic droit qui ne
/// choisit pas, et le menu qui n'agit sur rien.
#[test]
fn the_right_click_menu_deletes_the_clip_it_opened_on() -> TestResult {
    let mut shown = shown(accepts)?;
    from_menu(&mut shown, "plan2.mp4", "Supprimer Suppr")?;
    let scrap = json!({ "op": "ripple_delete_clips", "clip_ids": ["7"] });
    assert_eq!(edits(&shown), [scrap]);
    Ok(())
}

/// LE CRITÈRE : plan1 et la voix choisis, « Lier la sélection » du menu de
/// la voix les lie d'un seul `link`.
///
/// La mutation qu'elle tue : le clic droit sur un clip choisi qui remplace
/// la sélection par lui seul.
#[test]
fn the_right_click_menu_links_the_selection() -> TestResult {
    let mut shown = shown(accepts)?;
    click(&mut shown, "plan1.mp4", Modifiers::NONE);
    click(&mut shown, "voix.wav", Modifiers::SHIFT);
    from_menu(&mut shown, "voix.wav", "Lier la sélection")?;
    let link = json!({ "op": "link", "clip_ids": ["6", "9"] });
    assert_eq!(edits(&shown), [link]);
    Ok(())
}

/// LE CRITÈRE : plan1 copié, le champ `Fichier` de l'export tenant le
/// clavier, ni Ctrl+V ni Ctrl+D n'écrivent.
///
/// La mutation qu'elle tue : la garde du champ de texte retirée de
/// `window/grip/keyed.rs`.
#[test]
fn no_paste_or_duplicate_while_a_text_field_holds_the_keyboard() -> TestResult {
    let mut shown = shown(accepts)?;
    click(&mut shown, "plan1.mp4", Modifiers::NONE);
    key(&mut shown, Modifiers::COMMAND, Key::C)?;
    unfolded(&mut shown)?;
    shown
        .harness
        .get_by_role_and_label(egui::accesskit::Role::TextInput, "Fichier")
        .focus();
    shown.harness.step();
    let before = asked(&shown);
    key(&mut shown, Modifiers::COMMAND, Key::V)?;
    key(&mut shown, Modifiers::COMMAND, Key::D)?;
    assert!(quiet(&shown), "une écriture partie du champ");
    assert_eq!(asked(&shown) - before, 0);
    Ok(())
}
