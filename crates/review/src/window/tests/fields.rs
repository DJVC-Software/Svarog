//! Les champs de l'inspecteur d'un calque d'un choix à l'autre (SV-351,
//! `inspector.rs`, `inspector/sheet.rs`) : ce qu'ils tiennent d'un calque
//! ne passe pas à un autre, ni d'un choix au suivant.
//!
//! Le projet est celui de `titles.rs`, sur un écran large : sur V1, plan1
//! (clip 6) en [0, 120) pixels ; sur Titres, « Ouverture », le calque 12,
//! en [0, 80), et « Générique », le calque 11, en [320, 400).

use egui::{Key, Modifiers, vec2};
use egui_kittest::kittest::Queryable;
use serde_json::{Value, json};

use super::mouse::{on, press, release};
use super::rereading::busy;
use super::titles::{choose, layer_edits, retype, titled, titling};
use super::{Shown, TestResult, WIDE};
use crate::client::tests::bench::Bench;
use crate::client::tests::stub::{Answers, Mode, Reply};
use crate::client::tests::writing::{after, served};

/// Ce que montre le champ `label` de l'inspecteur.
fn value(shown: &Shown, label: &str) -> Option<String> {
    shown.harness.get_by_label(label).value()
}

/// Le texte d'« Ouverture » changé et validé, puis « Générique » choisi :
/// COMMAND+Z dans son texte n'y ramène rien d'« Ouverture », et Entrée
/// n'envoie rien.
///
/// La mutation qu'elle tue, dans `inspector/sheet.rs` : les champs nommés
/// sans leur calque, et l'historique d'annulation du texte d'« Ouverture »
/// rendu dans celui de « Générique ».
#[test]
fn command_z_in_a_field_brings_back_nothing_of_another_layer() -> TestResult {
    let mut shown = Shown::wide(titling)?;
    shown.until_shown("Générique")?;
    choose(&mut shown, "Ouverture")?;
    retype(&mut shown, "Texte", "Bienvenue")?;
    choose(&mut shown, "Générique")?;
    shown.harness.get_by_label("Texte").click();
    shown.harness.step();
    shown
        .harness
        .key_press_modifiers(Modifiers::COMMAND, Key::Z);
    shown.harness.step();
    assert_eq!(value(&shown, "Texte").as_deref(), Some("Générique"));
    shown.harness.key_press(Key::Enter);
    shown.harness.step();
    shown.until_answered()?;
    let update = json!({ "op": "update", "layer_id": "12", "content": "Bienvenue" });
    assert_eq!(layer_edits(&shown), [update]);
    Ok(())
}

/// Le projet titré ; relu après un `text_layer_edit`, « Ouverture » y est
/// en 1 s ; un `timeline_edit` ne reçoit jamais de réponse.
fn moving(method: &str, params: &Value, seen: &[(String, Value)]) -> Reply {
    match params["name"].as_str() {
        Some("timeline_inspect") if after(seen, "text_layer_edit") => served(|page| {
            titled(page);
            page["layers"][0]["range"]["start"] = json!("1/1");
        }),
        Some("timeline_edit") => Reply::Silent,
        _ => titling(method, params),
    }
}

/// « Ouverture » choisi, puis plan1 ; « Ouverture » tiré d'une seconde par
/// son corps, et relu là ; plan1 tiré, son écriture laissée en vol, et
/// « Ouverture » choisi de nouveau pendant ce vol : l'inspecteur montre le
/// début et la durée que la scène porte, et non ceux de son premier choix.
///
/// La mutation qu'elle tue, dans `inspector.rs` : les champs d'un calque
/// gardés pendant qu'un clip est choisi, et le début d'avant montré
/// jusqu'à la réponse.
#[test]
fn a_layer_chosen_again_during_a_call_shows_what_the_scene_carries() -> TestResult {
    let bench = Bench::serving(Mode::Serve, Answers::Seeing(moving))?;
    let mut shown = Shown::framed(bench, WIDE);
    shown.until_shown("Générique")?;
    let plan1 = on(&shown, "V1", 60.0)?;
    let opening = on(&shown, "Titres", 40.0)?;
    choose(&mut shown, "Ouverture")?;
    press(&mut shown, plan1, &[]);
    release(&mut shown, plan1);
    press(&mut shown, opening, &[20.0, 40.0]);
    release(&mut shown, opening + vec2(40.0, 0.0));
    shown.until_answered()?;
    press(&mut shown, plan1, &[20.0, 40.0]);
    release(&mut shown, plan1 + vec2(40.0, 0.0));
    choose(&mut shown, "Ouverture")?;
    assert!(busy(&shown), "le déplacement de plan1 n'est plus en vol");
    assert_eq!(value(&shown, "Début").as_deref(), Some("00:00:01.000"));
    assert_eq!(value(&shown, "Durée").as_deref(), Some("00:00:02.000"));
    Ok(())
}
