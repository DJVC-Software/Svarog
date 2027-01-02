//! Les effets et l'équilibre du son d'un clip dans l'inspecteur (SV-414) :
//! un effet glissé, la voix claire, « Normaliser » et « Baisser sous »,
//! chacun une seule écriture.
//!
//! Le projet est celui de la vidéo de test (`mouse.rs`) : sur V1 (piste
//! 4), plan2 (clip 7, média 1, source [0,5 s ; 3,5 s)) sur [120, 240)
//! pixels ; la voix sur la piste 5.

use egui::accesskit::Role;
use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::{Value, json};

use super::mouse::{accepts, edits, on, press, release};
use super::{Shown, TestResult};
use crate::client::tests::bench::outcome;
use crate::client::tests::stub::Reply;

/// [`accepts`], et une sonie de −20 LUFS à toute mesure.
fn measures(method: &str, params: &Value) -> Reply {
    if params["name"] == "media_analyze" && params["arguments"]["op"] == "loudness" {
        let measured = json!({ "media_id": "1", "integrated_lufs": -20.0, "peak_dbfs": -3.0 });
        return outcome(&measured, false);
    }
    accepts(method, params)
}

/// La fenêtre large, plan2 choisi d'un clic, le réglage `label` amené
/// dans la vue de l'inspecteur.
fn chosen(label: &str) -> Result<Shown, Box<dyn std::error::Error>> {
    let mut shown = Shown::wide(measures)?;
    shown.until_shown("V1")?;
    let plan2 = on(&shown, "V1", 180.0)?;
    press(&mut shown, plan2, &[]);
    release(&mut shown, plan2);
    shown.harness.step();
    let target = shown.harness.query_all_by_label(label).last();
    target.ok_or(format!("pas de « {label} »"))?.scroll_to_me();
    // Le défilement d'egui s'anime : quelques images pour qu'il arrive.
    shown.harness.run_steps(20);
    Ok(shown)
}

/// Les effets neutres de plan2, dont `changed` remplace des membres.
fn effects(changed: &Value) -> Value {
    let mut whole = json!({
        "low": 0, "mid": 0, "high": 0, "compress": 0, "denoise": 0, "clear_voice": false
    });
    if let (Some(whole), Some(changed)) = (whole.as_object_mut(), changed.as_object()) {
        whole.extend(changed.clone());
    }
    whole
}

/// Glisser les graves de 50 points vers la droite les monte de 5 dB, en
/// un seul `set_clip` au relâchement, les effets entiers.
///
/// La mutation qu'elle tue, dans `window/inspector/effects.rs` : l'effet
/// rangé sous une autre bande, ou envoyé à chaque image.
#[test]
fn dragging_the_bass_sends_one_whole_effects_on_release() -> TestResult {
    let mut shown = chosen("Graves")?;
    let knob = shown
        .harness
        .query_all_by_label("Graves")
        .find(|node| node.accesskit_node().role() == Role::Slider)
        .ok_or("pas de réglage des graves")?;
    let from = knob.rect().center();
    press(&mut shown, from, &[20.0, 50.0]);
    assert!(edits(&shown).is_empty(), "écrit pendant le glissé");
    release(&mut shown, from + egui::vec2(50.0, 0.0));
    shown.until_answered()?;
    let expected =
        json!({ "op": "set_clip", "clip_id": "7", "effects": effects(&json!({ "low": 5 })) });
    assert_eq!(edits(&shown), [expected]);
    Ok(())
}

/// Un clic sur la voix claire la met, d'un seul `set_clip`.
///
/// La mutation qu'elle tue : la bascule jamais lue, ou envoyée éteinte.
#[test]
fn a_click_on_clear_voice_sends_it_on() -> TestResult {
    let mut shown = chosen("Voix claire")?;
    shown.harness.get_by_label("Désactivée").click();
    shown.harness.step();
    shown.until_answered()?;
    let on = effects(&json!({ "clear_voice": true }));
    let expected = json!({ "op": "set_clip", "clip_id": "7", "effects": on });
    assert_eq!(edits(&shown), [expected]);
    Ok(())
}

/// « Normaliser » mesure la source du clip, puis pose le volume qui
/// l'amène à −14 LUFS : à −20 LUFS mesurés, six décibels de plus, 200 %,
/// en un seul `set_clip`.
///
/// La mutation qu'elle tue, dans `client/write.rs` et `domain/edit/mix.rs` :
/// la mesure sur tout le média plutôt que sur la source du clip, ou le
/// gain compté à l'envers.
#[test]
fn normalize_measures_the_clip_source_then_sends_one_volume() -> TestResult {
    let mut shown = chosen("Normaliser")?;
    shown
        .harness
        .get_by_role_and_label(Role::Button, "Normaliser")
        .click();
    shown.harness.step();
    shown.until_answered()?;
    // Le relevé rendu avant `edits`, qui le reprend : son verrou ne se
    // prend pas deux fois.
    let measured: Vec<Value> = {
        let record = shown.stub.record();
        let analyze = |(_, params): &&(String, Value)| params["name"] == "media_analyze";
        let arguments = |(_, params): &(String, Value)| params["arguments"].clone();
        record
            .requests
            .iter()
            .filter(analyze)
            .map(arguments)
            .collect()
    };
    let range = json!({ "start": "1/2", "duration": "3/1" });
    assert_eq!(
        measured,
        [json!({ "op": "loudness", "media_id": "1", "range": range })]
    );
    let expected = json!({ "op": "set_clip", "clip_id": "7", "volume": 200 });
    assert_eq!(edits(&shown), [expected]);
    Ok(())
}

/// Choisir la voix sous « Baisser sous » fait baisser V1 de 9 dB, la baisse
/// par défaut du domaine (SV-474), pendant ses clips, d'un seul `set_track`.
///
/// La mutation qu'elle tue, dans `window/inspector/leveling.rs` : le choix
/// jamais envoyé, ou posé sur la voix plutôt que sur la piste du clip, ou
/// la liste sans le nom de son libellé.
#[test]
fn choosing_a_track_under_which_to_duck_sends_one_set_track() -> TestResult {
    let mut shown = chosen("Baisser sous")?;
    // Nommée par son libellé (SV-546) : l'inspecteur a d'autres listes,
    // celle du punch-in (SV-502) ou de l'ajout d'un effet (SV-510).
    let list = shown
        .harness
        .query_all_by_label("Baisser sous")
        .find(|node| node.accesskit_node().role() == Role::ComboBox)
        .ok_or("pas de liste « Baisser sous »")?;
    list.click();
    shown.harness.run_steps(2);
    let choice = shown
        .harness
        .query_all_by_label("Voix")
        .last()
        .ok_or("pas de choix Voix")?;
    choice.click();
    shown.harness.step();
    shown.until_answered()?;
    let duck = json!({ "under": "5", "depth": 9 });
    let expected = json!({ "op": "set_track", "track_id": "4", "duck": duck });
    assert_eq!(edits(&shown), [expected]);
    Ok(())
}
