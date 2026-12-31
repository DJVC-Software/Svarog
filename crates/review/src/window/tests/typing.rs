//! Un champ de l'inspecteur qui tient le clavier (SV-351, `window.rs`,
//! `inspector/sheet.rs`) : il ne retient pas la relecture de suivi, reste
//! actif sous elle, et garde ce qu'on y tape ; Entrée n'y valide rien tant
//! qu'une écriture ne peut partir, sous un geste tenu par exemple.
//!
//! La relecture se suit sur la fenêtre jointe au serveur partagé que le
//! bouchon joue, sur un écran large : la ressource du projet de test porte,
//! sous Voix, la piste Titres, la piste 10, et sur elle « Ouverture », le
//! calque 12, de 0 à 2 s. Une image avance l'horloge d'egui de 1/64 s. Le
//! geste se tient sur la fenêtre attachée au bouchon de `titles.rs`.

use egui::{Key, vec2};
use egui_kittest::kittest::Queryable;
use serde_json::{Value, json};

use super::mouse::{edits, on, press, release};
use super::rereading::busy;
use super::titles::{choose, layer_edits, titling};
use super::{Shown, TestResult, WIDE};
use crate::client::tests::bench::{Bench, PATIENCE, current, like_main, outcome};
use crate::client::tests::stub::{Answers, Reply};

/// L'adresse que le serveur partagé notifie.
const PROJECT: &str = "svarog://project/current";

/// Deux secondes d'images : bien plus que l'espacement d'une relecture.
const TWO_SECONDS: usize = 128;

/// La piste Titres et « Ouverture », ajoutées à la ressource.
fn titled(state: &mut Value) {
    let titles = json!({
        "id": 10, "kind": "Text", "name": "Titres", "muted": false, "locked": false,
        "clips": [], "transitions": {},
        "layers": [{
            "id": 12, "range": { "start": "0/1", "duration": "2/1" }, "content": "Ouverture",
            "style": {
                "font_family": "Arial", "size_px": 64, "color": "#ffffffff",
                "outline": null, "background": null, "align": "Center",
            },
            "anchor": "Center", "position": ["1/2", "1/2"],
        }],
    });
    if let Some(tracks) = state["timeline"]["tracks"].as_array_mut() {
        tracks.push(titles);
    }
    state["timeline"]["ids"]["next"] = json!(13);
}

/// Le projet titré, lu de sa ressource ; une écriture de calque aboutit.
fn sharing(method: &str, params: &Value) -> Reply {
    let written = json!({
        "created_layer_ids": [], "duration": "11/1",
        "duration_display": "00:00:11.000", "history_position": 1,
    });
    match (method, params["name"].as_str()) {
        ("resources/read", _) => current(titled),
        (_, Some("text_layer_edit")) => outcome(&written, false),
        (_, Some("project_save")) => outcome(&json!({}), false),
        _ => like_main(method, params),
    }
}

/// Le champ du texte de l'inspecteur : ce qu'il montre, et s'il tient le
/// clavier.
fn text(shown: &Shown) -> (Option<String>, bool) {
    let field = shown.harness.get_by_label("Texte");
    (field.value(), field.is_focused())
}

/// Des images, sans attendre de réponse, jusqu'à ce que `done` soit vrai
/// de la fenêtre, deux secondes au plus.
fn frames_until(shown: &mut Shown, done: impl Fn(&Shown) -> bool) -> TestResult {
    for _ in 0..TWO_SECONDS {
        shown.harness.step();
        if done(shown) {
            return Ok(());
        }
    }
    Err(format!("jamais vu : {:?}", shown.harness.root()).into())
}

/// `text` tapé au début du texte du calque choisi : sans police, le clic
/// laisse le curseur au début du champ. Rend ce que le champ montre.
fn typed(shown: &mut Shown, text: &str) -> Option<String> {
    shown.harness.get_by_label("Texte").click();
    shown.harness.step();
    shown.harness.get_by_label("Texte").type_text(text);
    shown.harness.step();
    shown.harness.get_by_label("Texte").value()
}

/// L'agent écrit pendant que le champ du texte d'« Ouverture » tient le
/// clavier, ce qu'on y a tapé non validé : la relecture part, et le champ
/// garde le clavier et ce qu'on y a tapé, pendant le vol et après ; puis
/// Entrée l'envoie.
///
/// Les mutations qu'elle tue : dans `window.rs`, la relecture retenue tant
/// qu'un widget tient le clavier, et elle ne part jamais ; dans
/// `inspector/sheet.rs`, le champ grisé pendant le vol, qui perd le clavier
/// et, la relecture revenue, ce qu'on y avait tapé.
#[test]
fn a_reread_leaves_under_a_field_holding_the_keyboard_which_keeps_what_is_typed() -> TestResult {
    let mut shown = Shown::framed(Bench::sharing(Answers::Each(sharing))?, WIDE);
    shown.until_shown("Ouverture")?;
    choose(&mut shown, "Ouverture")?;
    let typing = typed(&mut shown, "Bonjour ").ok_or("champ sans valeur")?;
    assert_ne!(typing, "Ouverture");
    while shown.rings.try_recv().is_ok() {}
    shown.stub.notify(PROJECT);
    shown.rings.recv_timeout(PATIENCE)?;
    frames_until(&mut shown, busy)?;
    assert_eq!(text(&shown), (Some(typing.clone()), true));
    shown.until(|shown| !busy(shown))?;
    assert_eq!(text(&shown), (Some(typing.clone()), true));
    shown.harness.key_press(Key::Enter);
    shown.harness.step();
    shown.until(|shown| !busy(shown))?;
    let update = json!({ "op": "update", "layer_id": "12", "content": typing });
    assert_eq!(layer_edits(&shown), [update]);
    Ok(())
}

/// Le texte d'« Ouverture » tapé, puis plan1 tiré de 40 pixels : Entrée
/// pressée pendant que le glissé est tenu n'envoie rien, et le champ garde
/// le clavier et ce qu'on y a tapé ; relâché, le glissé envoie son seul
/// déplacement, et Entrée, une fois la réponse venue, le texte.
///
/// Les mutations qu'elle tue, dans `inspector/sheet.rs` : Entrée toujours
/// la touche qui rend le clavier, et le texte part sous le geste tenu, dont
/// le relâchement se perd ; le champ grisé sous le geste, dont la perte du
/// clavier, Entrée pressée, se lit comme une validation.
#[test]
fn enter_validates_nothing_while_a_gesture_is_held() -> TestResult {
    let mut shown = Shown::wide(titling)?;
    shown.until_shown("Générique")?;
    let plan1 = on(&shown, "V1", 60.0)?;
    choose(&mut shown, "Ouverture")?;
    let typing = typed(&mut shown, "Bonjour ").ok_or("champ sans valeur")?;
    press(&mut shown, plan1, &[20.0, 40.0]);
    shown.harness.key_press(Key::Enter);
    shown.harness.step();
    // Partie, l'écriture du texte serait en vol : sa réponse attendue, le
    // bouchon l'aurait comptée.
    shown.until_answered()?;
    assert_eq!(layer_edits(&shown), Vec::<Value>::new());
    assert_eq!(text(&shown), (Some(typing.clone()), true));
    release(&mut shown, plan1 + vec2(40.0, 0.0));
    shown.until_answered()?;
    let moved = json!({ "op": "move", "clip_id": "6", "track_id": "4", "at": "1/1" });
    assert_eq!(edits(&shown), [moved]);
    assert_eq!(text(&shown), (Some(typing.clone()), true));
    shown.harness.key_press(Key::Enter);
    shown.harness.step();
    shown.until_answered()?;
    let update = json!({ "op": "update", "layer_id": "12", "content": typing });
    assert_eq!(layer_edits(&shown), [update]);
    Ok(())
}
