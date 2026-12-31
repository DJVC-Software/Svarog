//! Ce qui retient une coupe au clavier, COMMAND+B ou COMMAND+MAJ+B : un
//! geste tenu (SV-242, SV-240, SV-344), pendant lequel aucun appel ne part,
//! et dont le relâchement envoie l'écriture, seule ; un champ de texte qui
//! tient le clavier, celui du fichier d'un export (SV-352).
//!
//! Pendant un appel en vol, aucune épreuve d'ici ne verrait la main
//! retenir une coupe : le modèle refuse alors toute proposition, d'où
//! qu'elle vienne (`Review::propose`, éprouvé dans `domain/tests/`,
//! `writing.rs` et `rereading.rs`).
//!
//! Le projet et ses abscisses sont décrits dans `mouse.rs`.

use egui::{Key, Modifiers, Pos2, pos2, vec2};
use egui_kittest::kittest::Queryable;
use serde_json::json;

use super::export::unfolded;
use super::mouse::{accepts, asked, edits, on, press, quiet, rect, release};
use super::{Mode, Shown, TestResult};

/// Plan3 choisi d'un clic, la tête de lecture posée en 7,5 s sur lui, sur
/// la voix aussi, d'un clic dans la règle ; rend le milieu de plan3.
fn chosen(shown: &mut Shown) -> Result<Pos2, String> {
    let middle = on(shown, "V1", 300.0)?;
    press(shown, middle, &[]);
    release(shown, middle);
    let tick = pos2(middle.x, rect(shown, "00:00:00.000")?.center().y);
    press(shown, tick, &[]);
    release(shown, tick);
    Ok(middle)
}

/// Plan3 choisi, la tête de lecture sur lui, puis `modifiers`+B pressé
/// pendant qu'un glissé de plan3 est tenu : rien ne part, et le
/// relâchement envoie l'écriture du glissé, et elle seule.
fn nothing_cut_while_held(modifiers: Modifiers) -> TestResult {
    let mut shown = Shown::new(Mode::Serve, accepts)?;
    shown.until_shown("voix.wav")?;
    let middle = chosen(&mut shown)?;
    let before = asked(&shown);

    press(&mut shown, middle, &[4.0, 8.0, 12.0]);
    shown.harness.key_press_modifiers(modifiers, Key::B);
    shown.harness.step();
    assert!(quiet(&shown), "un appel parti pendant le geste");
    assert_eq!(asked(&shown) - before, 0);
    release(&mut shown, middle + vec2(12.0, 0.0));
    shown.until_answered()?;
    // 12 pixels depuis 6 s font 63/10 s, aimantés sur la trame 151.
    let moved = json!({ "op": "move", "clip_id": "8", "track_id": "4", "at": "151/24" });
    assert_eq!(edits(&shown), [moved]);
    Ok(())
}

/// COMMAND+B pressé pendant qu'un glissé de plan3 est tenu n'envoie rien.
///
/// La mutation qu'elle tue, dans `window/grip.rs` : la coupe au clavier
/// admise pendant un geste ; elle part sous le glissé, et l'écriture du
/// relâchement, refusée par l'appel en vol, se perd sans un mot.
#[test]
fn command_b_cuts_nothing_while_a_gesture_is_held() -> TestResult {
    nothing_cut_while_held(Modifiers::COMMAND)
}

/// COMMAND+MAJ+B pressé pendant qu'un glissé de plan3 est tenu n'envoie
/// rien. L'épreuve de COMMAND+B ne le dit pas : egui ne tient pas une
/// touche pressée sans MAJ pour COMMAND+MAJ+B (`Modifiers::matches_logically`).
///
/// La mutation qu'elle tue, dans `window/grip.rs` : la coupe de toutes les
/// pistes admise pendant un geste ; elle part en 15/2 s sous le glissé, et
/// l'écriture du relâchement, refusée par l'appel en vol, se perd sans un
/// mot.
#[test]
fn command_shift_b_cuts_nothing_while_a_gesture_is_held() -> TestResult {
    nothing_cut_while_held(Modifiers::COMMAND | Modifiers::SHIFT)
}

/// Plan3 choisi, la tête de lecture sur lui, puis le champ `Fichier` du
/// panneau d'export pris au clavier : ni COMMAND+B ni COMMAND+MAJ+B ne
/// coupent, et aucun appel ne part. Un `TextEdit` d'egui laisse passer
/// ces touches, et taper le fichier couperait sinon plan3, ou toutes les
/// pistes.
///
/// Les mutations qu'elle tue, dans `window/grip.rs` : la garde du champ
/// retirée de la coupe du clip choisi ; puis de celle de toutes les pistes.
#[test]
fn no_key_cuts_while_the_file_field_holds_the_keyboard() -> TestResult {
    let mut shown = Shown::new(Mode::Serve, accepts)?;
    shown.until_shown("voix.wav")?;
    chosen(&mut shown)?;
    unfolded(&mut shown)?;
    shown
        .harness
        .get_by_role_and_label(egui::accesskit::Role::TextInput, "Fichier")
        .focus();
    shown.harness.step();
    let before = asked(&shown);
    for modifiers in [Modifiers::COMMAND, Modifiers::COMMAND | Modifiers::SHIFT] {
        shown.harness.key_press_modifiers(modifiers, Key::B);
        shown.harness.step();
    }
    assert!(quiet(&shown), "une coupe partie du champ");
    assert_eq!(asked(&shown) - before, 0);
    Ok(())
}
