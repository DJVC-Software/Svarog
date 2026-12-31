//! Le menu Montage, Coller les réglages et Maj+Z (SV-466,
//! `window/menus/montage.rs`, `window/commands.rs`) : chaque entrée mène
//! la logique de sa touche.
//!
//! Le projet et ses abscisses sont décrits dans `mouse.rs` : 40 pixels par
//! seconde, plans en [0, 3), [3, 6) et [6, 9) s sur V1, voix en [1, 11) s.

use egui::{Key, Modifiers};
use serde_json::json;

use super::TestResult;
use super::keyed::click_at;
use super::menus::{choose, grayed, unfold};
use super::mouse::{accepts, edits, span};
use super::selection::{key, shown};

/// LE CRITÈRE du menu : Montage › Poser l'entrée en 3 s, Poser la sortie
/// en 5 s, puis Extraire entre les points envoie le même `extract` que `'`.
///
/// La mutation qu'elle tue, dans `window/commands.rs` : une entrée des
/// points qui ne mène pas sa touche.
#[test]
fn the_montage_menu_sets_the_points_and_extracts_between_them() -> TestResult {
    let mut shown = shown(accepts)?;
    click_at(&mut shown, None, 120.0)?;
    choose(&mut shown, "Montage", "Poser l'entrée I")?;
    click_at(&mut shown, None, 200.0)?;
    choose(&mut shown, "Montage", "Poser la sortie O")?;
    choose(&mut shown, "Montage", "Extraire entre les points '")?;
    let range = json!({ "start": "3/1", "duration": "2/1" });
    assert_eq!(edits(&shown), [json!({ "op": "extract", "range": range })]);
    Ok(())
}

/// Sans points, l'extraction est grisée ; sans clip choisi, le fondu et
/// le décalage aussi.
///
/// La mutation qu'elle tue, dans `window/menus/montage.rs` : une entrée
/// offerte qui n'agirait sur rien.
#[test]
fn the_montage_menu_grays_what_has_nothing_to_act_on() -> TestResult {
    let mut shown = shown(accepts)?;
    unfold(&mut shown, "Montage");
    assert!(grayed(&shown, "Extraire entre les points '"));
    assert!(grayed(&shown, "Fondu enchaîné Ctrl+T"));
    assert!(grayed(&shown, "Décaler d'une image à droite Alt+Droite"));
    assert!(!grayed(&shown, "Couper toutes les pistes Ctrl+Maj+B"));
    Ok(())
}

/// Montage › Couper à la tête de lecture, rien de choisi, coupe toutes
/// les pistes comme S.
#[test]
fn the_montage_menu_cuts_like_s() -> TestResult {
    let mut shown = shown(accepts)?;
    click_at(&mut shown, None, 300.0)?;
    choose(&mut shown, "Montage", "Couper à la tête de lecture S")?;
    assert_eq!(edits(&shown), [json!({ "op": "split_all", "at": "15/2" })]);
    Ok(())
}

/// Coller les réglages est grisé tant que rien n'est copié.
#[test]
fn paste_looks_is_grayed_without_a_copy() -> TestResult {
    let mut shown = shown(accepts)?;
    unfold(&mut shown, "Édition");
    assert!(grayed(&shown, "Coller les réglages Ctrl+Alt+V"));
    Ok(())
}

/// Maj+Z fait ce que fait Affichage › Ajuster la timeline : après des
/// zooms, la voix tient de nouveau dans la vue.
///
/// La mutation qu'elle tue, dans `window/menus/keys.rs` : Maj+Z jamais lu.
#[test]
fn shift_z_fits_the_timeline() -> TestResult {
    let mut shown = shown(accepts)?;
    for _ in 0..3 {
        shown.harness.key_press(Key::Plus);
        shown.harness.step();
    }
    let width = shown.harness.ctx.content_rect().width();
    assert!(span(&shown, "voix.wav")?.1 > width);
    key(&mut shown, Modifiers::SHIFT, Key::Z)?;
    shown.harness.step();
    let (start, end) = span(&shown, "voix.wav")?;
    assert!(start >= 0.0 && end <= width, "{start} {end} {width}");
    Ok(())
}
