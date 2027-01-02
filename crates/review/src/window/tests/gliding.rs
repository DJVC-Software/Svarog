//! Rouler, glisser, faire coulisser et choisir sous la tête de lecture
//! (SV-468, `window/grip/keyed.rs`, `domain/edit/glide.rs`) : chaque
//! écriture en un seul `timeline_edit`, et D sans aucune.
//!
//! Le projet et ses abscisses sont décrits dans `mouse.rs` : plans en
//! [0, 3), [3, 6) et [6, 9) s sur V1, la piste 4, voix (clip 9) en
//! [1, 11) s ; à 300 pixels, la tête de lecture tombe en 7,5 s, sur plan3
//! (clip 8). Chaque attendu est écrit à la main depuis ces nombres.

use egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable;
use serde_json::{Value, json};

use super::keyed::click_at;
use super::menus::{grayed, unfold};
use super::mouse::{accepts, edits, on, press, release};
use super::selection::shown;
use super::{Shown, TestResult};

/// Plan3 choisi si `chosen`, la tête de lecture en 7,5 s, puis
/// `modifiers`+`key` ; chaque `timeline_edit` que le bouchon a reçu.
fn keyed(modifiers: Modifiers, key: Key) -> Result<Vec<Value>, Box<dyn std::error::Error>> {
    let mut shown = shown(accepts)?;
    click_at(&mut shown, Some("V1"), 300.0)?;
    click_at(&mut shown, None, 300.0)?;
    shown.harness.key_press_modifiers(modifiers, key);
    shown.harness.step();
    shown.until_answered()?;
    Ok(edits(&shown))
}

/// L'opération, le clip et l'écart d'un `timeline_edit`.
fn named(edit: &Value) -> (&Value, &Value, &Value) {
    (&edit["op"], &edit["clip_id"], &edit["delta"])
}

/// Les clips choisis.
fn chosen(shown: &Shown) -> Vec<String> {
    let window = shown.harness.state().as_ref();
    let ids = window
        .map(|window| window.hand.chosen())
        .unwrap_or_default();
    ids.into_iter().map(|id| id.0).collect()
}

/// LE CRITÈRE : Ctrl+Alt+Gauche glisse le contenu de plan3 d'une image
/// vers le début, d'un seul `slip` qui dit ce que la scène a lu.
///
/// La mutation qu'elle tue, dans `window/grip/keyed.rs` : la touche lue
/// comme Alt+Gauche, qui décale le clip au lieu d'en glisser le contenu.
#[test]
fn control_alt_left_slips_the_chosen_clip_one_frame() -> TestResult {
    let edits = keyed(Modifiers::COMMAND | Modifiers::ALT, Key::ArrowLeft)?;
    let [slip] = edits.as_slice() else {
        return Err(format!("{edits:?}").into());
    };
    assert_eq!(named(slip), (&json!("slip"), &json!("8"), &json!("-1/24")));
    assert_eq!(slip["seen"]["position"], json!("6/1"));
    Ok(())
}

/// Alt+point fait coulisser plan3 d'une image vers la fin.
///
/// La mutation qu'elle tue, dans `client/write/request.rs` : un `slide`
/// écrit `slip`.
#[test]
fn alt_period_slides_the_chosen_clip_one_frame() -> TestResult {
    let edits = keyed(Modifiers::ALT, Key::Period)?;
    let [slide] = edits.as_slice() else {
        return Err(format!("{edits:?}").into());
    };
    assert_eq!(named(slide), (&json!("slide"), &json!("8"), &json!("1/24")));
    Ok(())
}

/// LE CRITÈRE : Maj+E roule jusqu'à 7,5 s la coupe de 6 s, entre plan2
/// et plan3 : plan3 raccourcit d'abord, puis plan2 s'allonge, en un lot.
///
/// La mutation qu'elle tue, dans `domain/edit/glide.rs` : l'ordre qui
/// allongerait plan2 sur plan3, refusé par le serveur.
#[test]
fn shift_e_rolls_the_nearest_cut_to_the_playhead() -> TestResult {
    let edits = keyed(Modifiers::SHIFT, Key::E)?;
    let [batch] = edits.as_slice() else {
        return Err(format!("{edits:?}").into());
    };
    assert_eq!(batch["op"], json!("batch"));
    let ops = batch["ops"].as_array().ok_or("pas de lot")?;
    let trims: Vec<(&Value, &Value, &Value)> = ops
        .iter()
        .map(|op| (&op["clip_id"], &op["edge"], &op["delta"]))
        .collect();
    let half = json!("3/2");
    let expected = [
        (&json!("8"), &json!("in"), &half),
        (&json!("7"), &json!("out"), &half),
    ];
    assert_eq!(trims, expected);
    Ok(())
}

/// LE CRITÈRE : sans rien de choisi, D choisit plan3, le clip de V1 sous
/// la tête de lecture, sans rien écrire.
///
/// La mutation qu'elle tue, dans `window/grip/pick.rs` : D jamais lu.
#[test]
fn d_chooses_the_clip_under_the_playhead() -> TestResult {
    let mut shown = shown(accepts)?;
    click_at(&mut shown, None, 300.0)?;
    shown.harness.key_press(Key::D);
    shown.harness.run_steps(2);
    assert_eq!(chosen(&shown), ["8"]);
    assert_eq!(edits(&shown), Vec::<Value>::new());
    Ok(())
}

/// La voix choisie, D reste sur sa piste : la voix, pas plan3 au-dessus.
///
/// La mutation qu'elle tue, dans `window/grip/pick.rs` : la première
/// piste prise même quand un clip est choisi ailleurs.
#[test]
fn d_stays_on_the_track_of_the_chosen_clip() -> TestResult {
    let mut shown = shown(accepts)?;
    let voice = on(&shown, "Voix", 100.0)?;
    press(&mut shown, voice, &[]);
    release(&mut shown, voice);
    click_at(&mut shown, None, 300.0)?;
    shown.harness.key_press(Key::D);
    shown.harness.run_steps(2);
    assert_eq!(chosen(&shown), ["9"]);
    Ok(())
}

/// Sans clip choisi, rouler, glisser et faire coulisser sont grisés au
/// menu Montage ; choisir sous la tête ne l'est pas.
///
/// La mutation qu'elle tue, dans `window/menus/montage.rs` : une entrée
/// offerte qui ne ferait rien.
#[test]
fn without_a_chosen_clip_the_glides_are_grayed() -> TestResult {
    let mut shown = shown(accepts)?;
    unfold(&mut shown, "Montage");
    for entry in [
        "Rouler la coupe jusqu'à la tête Maj+E",
        "Glisser le contenu d'une image à gauche Ctrl+Alt+Gauche",
        "Faire coulisser d'une image à droite Alt+.",
    ] {
        assert!(grayed(&shown, entry), "{entry}");
    }
    assert!(!grayed(&shown, "Choisir le clip sous la tête D"));
    Ok(())
}

/// Montage › Faire coulisser à gauche part comme Alt+virgule.
///
/// La mutation qu'elle tue, dans `window/commands.rs` : l'entrée menée
/// comme sa voisine de droite.
#[test]
fn the_montage_menu_slides_like_its_key() -> TestResult {
    let mut shown = shown(accepts)?;
    click_at(&mut shown, Some("V1"), 300.0)?;
    unfold(&mut shown, "Montage");
    // Sous le bas de l'écran de l'épreuve, le menu défile (SV-546).
    let entry = "Faire coulisser d'une image à gauche Alt+,";
    shown.harness.get_by_label(entry).scroll_to_me();
    shown.harness.run_steps(10);
    shown.harness.get_by_label(entry).click();
    shown.harness.step();
    shown.until_answered()?;
    let edits = edits(&shown);
    let [slide] = edits.as_slice() else {
        return Err(format!("{edits:?}").into());
    };
    assert_eq!(
        named(slide),
        (&json!("slide"), &json!("8"), &json!("-1/24"))
    );
    Ok(())
}
