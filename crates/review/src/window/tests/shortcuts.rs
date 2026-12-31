//! Le clavier qui mène la lecture, la tête de lecture et le zoom sans
//! écrire (SV-398, `window/keys.rs`, `window/input.rs`), et l'aide des
//! raccourcis (`window/help.rs`).
//!
//! Le projet et ses abscisses sont décrits dans `mouse.rs` : plans en
//! [0, 3), [3, 6) et [6, 9) s sur V1, voix en [1, 11) s ; un clic dans la
//! règle à 300 pixels pose la tête de lecture en 7,5 s.

use egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable;
use svarog_timeline::Timecode;

use super::export::{ticked, unfolded};
use super::keyed::click_at;
use super::mouse::{accepts, asked, quiet, rect, span};
use super::playing::{FILE, attached, reading, rendering, still};
use super::{Mode, Shown, TestResult};
use crate::domain::Reading;
use crate::window::help::TITLE;

/// La tête de lecture de la fenêtre.
fn playhead(shown: &Shown) -> Option<Timecode> {
    Some(shown.harness.state().as_ref()?.sight.playhead)
}

/// `modifiers`+`key`, puis une image.
fn key(shown: &mut Shown, modifiers: Modifiers, key: Key) {
    shown.harness.key_press_modifiers(modifiers, key);
    shown.harness.step();
}

/// La scène lue, la tête de lecture en 7,5 s.
fn at_seven_and_a_half() -> Result<Shown, Box<dyn std::error::Error>> {
    let mut shown = Shown::new(Mode::Serve, accepts)?;
    shown.until_shown("voix.wav")?;
    click_at(&mut shown, None, 300.0)?;
    Ok(shown)
}

/// LE CRITÈRE : Maj+flèche droite avance la tête de lecture d'une seconde,
/// Maj+flèche gauche la recule d'autant, sans aucun appel.
///
/// La mutation qu'elle tue, dans `window/keys.rs` : la flèche seule lue
/// avant Maj+flèche, qui ne bouge que d'une trame.
#[test]
fn shift_arrows_move_the_playhead_by_one_second() -> TestResult {
    let mut shown = at_seven_and_a_half()?;
    let before = asked(&shown);
    key(&mut shown, Modifiers::SHIFT, Key::ArrowRight);
    assert_eq!(playhead(&shown), Some(Timecode::new(17, 2)?));
    key(&mut shown, Modifiers::SHIFT, Key::ArrowLeft);
    key(&mut shown, Modifiers::SHIFT, Key::ArrowLeft);
    assert_eq!(playhead(&shown), Some(Timecode::new(13, 2)?));
    assert!(quiet(&shown), "une réponse de trop");
    assert_eq!(asked(&shown) - before, 0);
    Ok(())
}

/// LE CRITÈRE : flèche haut mène la tête de lecture à la coupe
/// précédente, flèche bas à la suivante, toutes pistes confondues.
///
/// La mutation qu'elle tue : haut et bas inversés.
#[test]
fn up_and_down_go_to_the_previous_and_next_cut() -> TestResult {
    let mut shown = at_seven_and_a_half()?;
    key(&mut shown, Modifiers::NONE, Key::ArrowUp);
    assert_eq!(playhead(&shown), Some(Timecode::new(6, 1)?));
    key(&mut shown, Modifiers::NONE, Key::ArrowUp);
    assert_eq!(playhead(&shown), Some(Timecode::new(3, 1)?));
    key(&mut shown, Modifiers::NONE, Key::ArrowDown);
    assert_eq!(playhead(&shown), Some(Timecode::new(6, 1)?));
    Ok(())
}

/// LE CRITÈRE : + zoome la timeline autour de la tête de lecture, sur
/// plan3, qui s'élargit des deux côtés ; - la ramène ; aucun appel.
///
/// La mutation qu'elle tue, dans `window/input.rs` : les touches jamais
/// lues hors du survol de la vue.
#[test]
fn plus_and_minus_zoom_the_timeline_without_a_call() -> TestResult {
    let mut shown = at_seven_and_a_half()?;
    let before = asked(&shown);
    // La règle change de repères au zoom : le clip se mesure à l'écran.
    let plan3 = rect(&shown, "plan3.mp4")?;
    key(&mut shown, Modifiers::NONE, Key::Plus);
    let zoomed = rect(&shown, "plan3.mp4")?;
    assert!(zoomed.width() > plan3.width(), "{zoomed:?}");
    assert!(zoomed.left() < plan3.left() && zoomed.right() > plan3.right());
    key(&mut shown, Modifiers::NONE, Key::Minus);
    assert_eq!(rect(&shown, "plan3.mp4")?, plan3);
    assert!(quiet(&shown), "une réponse de trop");
    assert_eq!(asked(&shown) - before, 0);
    Ok(())
}

/// La scène lue sur le bouchon qui rend la lecture, L pressé, puis des
/// images jusqu'à ce que la lecture parte.
fn rolling_by_l() -> Result<Shown, Box<dyn std::error::Error>> {
    let mut shown = Shown::seeing(rendering)?;
    attached(&mut shown)?;
    shown.harness.key_press(Key::L);
    ticked(&mut shown, |shown| still(shown).is_some())?;
    Ok(shown)
}

/// LE CRITÈRE : L lit le montage depuis la tête de lecture, L de
/// nouveau ne l'arrête pas, K l'arrête.
///
/// La mutation qu'elle tue, dans `window/keys.rs` : L qui bascule au lieu
/// de lire, et K jamais lu.
#[test]
fn l_plays_from_the_playhead_and_k_stops() -> TestResult {
    let mut shown = rolling_by_l()?;
    assert_eq!(shown.tapes.plays(), [(FILE.to_owned(), Timecode::ZERO)]);
    key(&mut shown, Modifiers::NONE, Key::L);
    assert!(matches!(reading(&shown), Some(Reading::Rolling { .. })));
    key(&mut shown, Modifiers::NONE, Key::K);
    assert_eq!(reading(&shown), Some(Reading::Stopped));
    Ok(())
}

/// LE CRITÈRE : K arrête la lecture ; à l'arrêt, K ne lit rien.
///
/// La mutation qu'elle tue : K qui bascule, et relance la lecture à
/// l'arrêt.
#[test]
fn k_stops_the_reading_and_plays_nothing_at_rest() -> TestResult {
    let mut shown = rolling_by_l()?;
    key(&mut shown, Modifiers::NONE, Key::K);
    assert_eq!(reading(&shown), Some(Reading::Stopped));
    key(&mut shown, Modifiers::NONE, Key::K);
    assert_eq!(reading(&shown), Some(Reading::Stopped));
    assert_eq!(shown.tapes.plays().len(), 1);
    Ok(())
}

/// LE CRITÈRE : le champ `Fichier` de l'export tenant le clavier, ni L,
/// ni +, ni Maj+flèche, ni flèche haut ne font quoi que ce soit. - n'y
/// est pas pressé : après +, il rendrait la vue d'avant, et cacherait un
/// zoom parti du champ.
///
/// La mutation qu'elle tue : la garde du champ de texte retirée de
/// `window/keys.rs` ou de `window/input.rs`.
#[test]
fn no_shortcut_acts_while_a_text_field_holds_the_keyboard() -> TestResult {
    let mut shown = at_seven_and_a_half()?;
    unfolded(&mut shown)?;
    shown
        .harness
        .get_by_role_and_label(egui::accesskit::Role::TextInput, "Fichier")
        .focus();
    shown.harness.step();
    let before = asked(&shown);
    let plan3 = span(&shown, "plan3.mp4")?;
    for (modifiers, pressed) in [
        (Modifiers::NONE, Key::L),
        (Modifiers::NONE, Key::Plus),
        (Modifiers::SHIFT, Key::ArrowRight),
        (Modifiers::NONE, Key::ArrowUp),
    ] {
        key(&mut shown, modifiers, pressed);
    }
    assert_eq!(playhead(&shown), Some(Timecode::new(15, 2)?));
    assert_eq!(span(&shown, "plan3.mp4")?, plan3);
    assert_eq!(reading(&shown), Some(Reading::Stopped));
    assert!(quiet(&shown), "une réponse de trop");
    assert_eq!(asked(&shown) - before, 0);
    Ok(())
}

/// LE CRITÈRE : « ? » ouvre l'aide des raccourcis, qui nomme la coupe de
/// toutes les pistes ; F1 la referme.
///
/// La mutation qu'elle tue, dans `window/help.rs` : le bouton qui ne
/// bascule rien.
#[test]
fn the_question_mark_opens_the_shortcut_help_and_f1_closes_it() -> TestResult {
    let mut shown = Shown::new(Mode::Serve, accepts)?;
    shown.until_shown("voix.wav")?;
    assert!(!shown.shows(TITLE));
    shown.harness.get_by_label("?").click();
    shown.harness.step();
    shown.harness.step();
    assert!(shown.shows(TITLE));
    assert!(shown.shows("Couper toutes les pistes"));
    key(&mut shown, Modifiers::NONE, Key::F1);
    shown.harness.step();
    assert!(!shown.shows(TITLE));
    Ok(())
}

/// L'aide nomme les gestes de SV-466.
///
/// La mutation qu'elle tue, dans `window/help.rs` : une famille oubliée.
#[test]
fn the_help_names_the_new_gestures() -> TestResult {
    let mut shown = Shown::new(Mode::Serve, accepts)?;
    shown.until_shown("voix.wav")?;
    key(&mut shown, Modifiers::NONE, Key::F1);
    shown.harness.step();
    for gesture in [
        "Ctrl+Alt+V",
        "Maj+Z",
        "Alt+X",
        "Maj+Haut, Maj+Bas",
        "Q",
        "W",
    ] {
        assert!(
            shown.harness.query_all_by_label(gesture).count() > 0,
            "{gesture}"
        );
    }
    Ok(())
}

/// L'aide nomme le roll, le rognage d'un côté de la coupe, le slip et le
/// slide à la souris (SV-482).
///
/// La mutation qu'elle tue, dans `window/help.rs` : un geste à la souris
/// que l'aide tait.
#[test]
fn the_help_names_the_mouse_roll_slip_and_slide() -> TestResult {
    let mut shown = Shown::new(Mode::Serve, accepts)?;
    shown.until_shown("voix.wav")?;
    key(&mut shown, Modifiers::NONE, Key::F1);
    shown.harness.step();
    for gesture in [
        "Glisser le centre de la coupe de deux clips",
        "Glisser à côté de la coupe, dans un clip",
        "Alt+glisser un clip",
        "Alt+Maj+glisser un clip",
    ] {
        assert!(shown.shows(gesture), "{gesture}");
    }
    Ok(())
}
