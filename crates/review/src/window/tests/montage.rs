//! Monter sans l'agent (SV-364) : Suppr et Maj+Suppr sur le clip choisi,
//! les commandes d'une piste sous son nom, `+ Piste`, et la vitesse d'un
//! clip dans l'inspecteur, chacun un seul `timeline_edit`.
//!
//! Le projet est celui de la vidéo de test (`mouse.rs`) : sur V1, la piste
//! 4, plan2 (clip 7) sur [120, 240) pixels ; sur Voix, la piste 5. Chaque
//! attendu est écrit à la main depuis ces nombres.

use egui::{Key, Modifiers};
use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::{Value, json};

use super::mouse::{accepts, edits, on, press, release};
use super::titles::retype;
use super::{Mode, Shown, TestResult};

/// Plan2 choisi d'un clic, puis `modifiers`+`key` pressée, et chaque
/// `timeline_edit` que le bouchon a reçu.
fn scrapped(modifiers: Modifiers, key: Key) -> Result<Vec<Value>, Box<dyn std::error::Error>> {
    let mut shown = Shown::new(Mode::Serve, accepts)?;
    shown.until_shown("voix.wav")?;
    let plan2 = on(&shown, "V1", 180.0)?;
    press(&mut shown, plan2, &[]);
    release(&mut shown, plan2);
    shown.harness.key_press_modifiers(modifiers, key);
    shown.harness.step();
    shown.until_answered()?;
    Ok(edits(&shown))
}

/// LE CRITÈRE : Suppr retire plan2 en refermant son trou.
///
/// La mutation qu'elle tue, dans `window/timeline.rs` : la touche jamais
/// lue.
#[test]
fn delete_removes_the_chosen_clip_and_closes_its_gap() -> TestResult {
    let scrap = json!({ "op": "ripple_delete_clips", "clip_ids": ["7"] });
    assert_eq!(scrapped(Modifiers::NONE, Key::Delete)?, [scrap]);
    Ok(())
}

/// LE CRITÈRE : Maj+Suppr retire plan2 en laissant son trou.
///
/// La mutation qu'elle tue, dans `window/grip/scrap.rs` : Suppr lu avant
/// Maj+Suppr, qui prend la touche sous Maj.
#[test]
fn shift_delete_removes_the_chosen_clip_and_leaves_its_gap() -> TestResult {
    let lift = json!({ "op": "lift_clips", "clip_ids": ["7"] });
    assert_eq!(scrapped(Modifiers::SHIFT, Key::Delete)?, [lift]);
    Ok(())
}

/// Retour arrière, la touche « delete » d'un Mac, retire comme Suppr.
#[test]
fn backspace_removes_the_chosen_clip_like_delete() -> TestResult {
    let scrap = json!({ "op": "ripple_delete_clips", "clip_ids": ["7"] });
    assert_eq!(scrapped(Modifiers::NONE, Key::Backspace)?, [scrap]);
    Ok(())
}

/// Un clic sur la commande `label` de la piste `lane`, puis la réponse.
fn command(shown: &mut Shown, lane: &str, label: &str) -> TestResult {
    let row = shown
        .harness
        .get_by_label(lane)
        .parent()
        .map(|row| row.accesskit_node().id());
    let target = shown
        .harness
        .query_all_by_label(label)
        .find(|node| node.parent().map(|row| row.accesskit_node().id()) == row)
        .ok_or_else(|| format!("« {label} » absent de {lane}"))?;
    target.click();
    shown.harness.step();
    shown.until_answered()
}

/// LE CRITÈRE : Voix se tait, V1 se verrouille, Voix se retire, chacune
/// d'un clic sous son nom, d'un seul `timeline_edit` qui ne nomme qu'elle.
///
/// Les mutations qu'elle tue, dans `window/rack.rs` : la bascule qui
/// renvoie l'état lu au lieu de son contraire ; les commandes d'une piste
/// rendues à une autre.
#[test]
fn a_track_mutes_locks_and_is_removed_from_its_commands() -> TestResult {
    let mut shown = Shown::new(Mode::Serve, accepts)?;
    shown.until_shown("voix.wav")?;
    command(&mut shown, "Voix", "Muette")?;
    command(&mut shown, "V1", "Verrouillée")?;
    command(&mut shown, "Voix", "Retirer la piste")?;
    let expected = [
        json!({ "op": "set_track", "track_id": "5", "muted": true }),
        json!({ "op": "set_track", "track_id": "4", "locked": true }),
        json!({ "op": "remove_track", "track_id": "5" }),
    ];
    assert_eq!(edits(&shown), expected);
    Ok(())
}

/// LE CRITÈRE : `+ Piste`, puis « Vidéo », ajoute une seconde piste
/// vidéo, « Vidéo 2 », au-dessus de V1 : le rendu superpose les pistes
/// vidéo (SV-401). Le choix propose aussi l'audio et les titres.
///
/// La mutation qu'elle tue, dans `window/rack.rs` : le choix tiré d'une
/// autre liste que celle du domaine, qui retirait la vidéo.
#[test]
fn plus_track_adds_a_second_video_track() -> TestResult {
    let mut shown = Shown::new(Mode::Serve, accepts)?;
    shown.until_shown("voix.wav")?;
    shown.harness.get_by_label("+ Piste").click();
    shown.harness.step();
    assert!(shown.harness.query_by_label("Titres").is_some());
    assert!(shown.harness.query_by_label("Audio").is_some());
    shown.harness.get_by_label("Vidéo").click();
    shown.harness.step();
    shown.until_answered()?;
    let added = json!({ "op": "add_track", "kind": "video", "name": "Vidéo 2" });
    assert_eq!(edits(&shown), [added]);
    Ok(())
}

/// LE CRITÈRE : plan2 choisi, sa vitesse montrée à 1, tapée « 0,5 » puis
/// Entrée : un seul `set_clip` à `1/2`. Suppr tapé dans le champ efface
/// ce qu'on tape et ne retire pas le clip.
///
/// Les mutations qu'elle tue, dans `window/inspector/clip.rs` : le champ
/// jamais validé ; et dans `window/grip/scrap.rs`, la touche lue sous un
/// champ de texte.
#[test]
fn a_speed_typed_in_the_inspector_sends_one_set_clip() -> TestResult {
    let mut shown = Shown::wide(accepts)?;
    shown.until_shown("V1")?;
    let plan2 = on(&shown, "V1", 180.0)?;
    press(&mut shown, plan2, &[]);
    release(&mut shown, plan2);
    shown.harness.step();
    let shown_speed = shown.harness.get_by_label("Vitesse").value();
    assert_eq!(shown_speed.as_deref(), Some("1"));
    retype(&mut shown, "Vitesse", "0,5")?;
    let speed = json!({ "op": "set_clip", "clip_id": "7", "speed": "1/2" });
    assert_eq!(edits(&shown), [speed]);
    Ok(())
}

/// LE CRITÈRE de SV-378 : glisser le volume de Voix de 20 points vers la
/// gauche le baisse de 40 %, en un seul `set_track` au relâchement, et
/// rien pendant le glissé.
///
/// La mutation qu'elle tue, dans `window/rack/volume.rs` : une écriture à
/// chaque image du glissé.
#[test]
fn dragging_the_volume_of_a_track_sends_one_set_track_on_release() -> TestResult {
    let mut shown = Shown::new(Mode::Serve, accepts)?;
    shown.until_shown("voix.wav")?;
    let row = shown
        .harness
        .get_by_label("Voix")
        .parent()
        .map(|row| row.accesskit_node().id());
    let level = shown
        .harness
        .query_all_by_label("Volume")
        .find(|node| node.parent().map(|row| row.accesskit_node().id()) == row)
        .ok_or("pas de volume sous Voix")?;
    let from = level.rect().center();
    press(&mut shown, from, &[-10.0, -20.0]);
    assert!(edits(&shown).is_empty(), "écrit pendant le glissé");
    release(&mut shown, from + egui::vec2(-20.0, 0.0));
    shown.until_answered()?;
    let expected = json!({ "op": "set_track", "track_id": "5", "volume": 60 });
    assert_eq!(edits(&shown), [expected]);
    Ok(())
}
