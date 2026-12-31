//! Roll, slip et slide à la souris (SV-482, `window/grip/hold.rs`,
//! `domain/grip/roll.rs`, `glide.rs`) : chaque glissé, simulé dans le
//! harnais, part en un seul `timeline_edit` au relâchement, et sa bulle
//! dit le geste et l'écart en images pendant qu'il dure.
//!
//! Le projet et ses abscisses sont décrits dans `mouse.rs` : plan1, plan2
//! et plan3 bout à bout sur V1, coupes en 120 et 240 pixels, chacun lisant
//! [1/2, 7/2) d'un média de 4 s ; la voix lit tout le sien. Un pixel vaut
//! 1/40 s, une trame 1/24 s : 12 pixels font 7 trames.

use egui::{CursorIcon, Event, Modifiers, Pos2, vec2};
use serde_json::{Value, json};

use super::mouse::{accepts, asked, edits, on, press, quiet, release};
use super::selection::shown;
use super::{Shown, TestResult};
use crate::client::tests::stub::Reply;
use crate::client::tests::writing::served;

/// Un glissé de `from` le long de `path`, `modifiers` tenus de l'appui au
/// relâchement en `from + to` ; puis la réponse.
fn dragged(
    shown: &mut Shown,
    from: Pos2,
    (path, to): (&[f32], f32),
    modifiers: Modifiers,
) -> TestResult {
    shown.harness.event(Event::ModifiersChanged(modifiers));
    press(shown, from, path);
    release(shown, from + vec2(to, 0.0));
    shown
        .harness
        .event(Event::ModifiersChanged(Modifiers::NONE));
    shown.until_answered()
}

/// Les clips, bords et écarts des `trim` d'un lot.
fn trims(batch: &Value) -> Vec<(&Value, &Value, &Value)> {
    let ops = batch["ops"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    ops.iter()
        .map(|op| (&op["clip_id"], &op["edge"], &op["delta"]))
        .collect()
}

/// Vrai si un nœud de la fenêtre porte `label`.
fn says(shown: &Shown, label: &str) -> bool {
    use egui_kittest::kittest::Queryable;
    shown.harness.query_by_label(label).is_some()
}

/// LE CRITÈRE, la zone de roll : le bord d'entrée de plan3 touche plan2 ;
/// pris à un pixel de leur coupe, en son centre, et tiré de 12 pixels, il
/// roule leur coupe de 7 images, d'un seul lot de deux `trim`,
/// plan3 raccourci d'abord. Pendant le glissé, rien ne part, le curseur
/// est la colonne du roll et la bulle dit « +7 images ».
///
/// Les mutations qu'elle tue, dans `window/grip/hold.rs` : le bord commun
/// pris pour un rognage, qui n'envoie qu'un `trim` ; dans
/// `window/timeline/bubble.rs`, la bulle muette sur un roll.
#[test]
fn dragging_the_shared_edge_of_two_clips_rolls_their_cut_in_one_call() -> TestResult {
    let mut shown = shown(accepts)?;
    let before = asked(&shown);
    let from = on(&shown, "V1", 241.0)?;
    press(&mut shown, from, &[6.0, 12.0]);
    assert_eq!(asked(&shown) - before, 0, "un appel pendant le glissé");
    assert!(says(&shown, "Rouler la coupe · +7 images"));
    let cursor = shown.harness.output().platform_output.cursor_icon;
    assert_eq!(cursor, CursorIcon::ResizeColumn);
    release(&mut shown, from + vec2(12.0, 0.0));
    shown.until_answered()?;
    assert!(quiet(&shown), "une réponse de trop");
    let edits = edits(&shown);
    let [batch] = edits.as_slice() else {
        return Err(format!("{edits:?}").into());
    };
    let seven = json!("7/24");
    let expected = [
        (&json!("8"), &json!("in"), &seven),
        (&json!("7"), &json!("out"), &seven),
    ];
    assert_eq!(trims(batch), expected);
    Ok(())
}

/// Le bord commun de plan2 et plan3 pris du côté de `side`, à cinq pixels
/// de la coupe en 240 et hors de sa zone de roll, tiré de 12 pixels : un
/// seul `trim` `plain` de ce clip, sans lot, promis au survol par le
/// curseur du rognage, et la bulle qui dit `told` pendant le glissé.
fn trimmed_from_the_side(side: f32, told: &str) -> Result<Vec<Value>, Box<dyn std::error::Error>> {
    let mut shown = shown(accepts)?;
    let from = on(&shown, "V1", 240.0 + side)?;
    shown.harness.hover_at(from);
    shown.harness.step();
    let cursor = shown.harness.output().platform_output.cursor_icon;
    assert_eq!(cursor, CursorIcon::ResizeHorizontal);
    press(&mut shown, from, &[6.0, 12.0]);
    {
        use egui_kittest::kittest::Queryable;
        let bubble = shown.harness.query_by_label_contains(told);
        assert!(bubble.is_some(), "la bulle ne dit pas « {told} »");
    }
    release(&mut shown, from + vec2(12.0, 0.0));
    shown.until_answered()?;
    assert!(quiet(&shown), "une réponse de trop");
    Ok(edits(&shown)
        .iter()
        .map(|edit| json!([edit["op"], edit["clip_id"], edit["edge"], edit["delta"]]))
        .collect())
}

/// LE CRITÈRE, le côté droit : à cinq pixels dans plan3, le bord commun
/// rogne le début de plan3 seul, comme avant SV-482, et la bulle le dit.
///
/// La mutation qu'elle tue, dans `window/grip/hold.rs` : toute la bande
/// d'un bord commun prise pour la zone de roll.
#[test]
fn the_right_side_of_a_shared_edge_trims_the_clip_after_it_alone() -> TestResult {
    let edits = trimmed_from_the_side(5.0, "Rogner le début · ")?;
    assert_eq!(edits, [json!(["trim", "8", "in", "7/24"])]);
    Ok(())
}

/// LE CRITÈRE, le côté gauche : à cinq pixels dans plan2, le bord commun
/// rogne la fin de plan2 seule, et la bulle le dit.
///
/// La mutation qu'elle tue, dans `window/grip/hold.rs` : la zone de roll
/// mesurée depuis un seul des deux clips.
#[test]
fn the_left_side_of_a_shared_edge_trims_the_clip_before_it_alone() -> TestResult {
    let edits = trimmed_from_the_side(-5.0, "Rogner la fin · ")?;
    assert_eq!(edits, [json!(["trim", "7", "out", "7/24"])]);
    Ok(())
}

/// LE CRITÈRE : la coupe tirée d'une seconde s'arrête à la demi-seconde
/// que la source de plan2 laisse au-delà de sa fin, la bulle le dit, et le
/// roll part arrêté là au lieu d'être refusé au relâcher.
///
/// La mutation qu'elle tue, dans `domain/grip/room.rs` : la limite jamais
/// lue, qui envoie 1 s que le serveur refuse en `source_exhausted`.
#[test]
fn a_roll_dragged_past_the_media_stops_at_its_end() -> TestResult {
    let mut shown = shown(accepts)?;
    let from = on(&shown, "V1", 239.0)?;
    press(&mut shown, from, &[20.0, 40.0]);
    assert!(says(&shown, "Rouler la coupe · +12 images · limite"));
    release(&mut shown, from + vec2(40.0, 0.0));
    shown.until_answered()?;
    let edits = edits(&shown);
    let [batch] = edits.as_slice() else {
        return Err(format!("{edits:?}").into());
    };
    let half = json!("1/2");
    let expected = [
        (&json!("8"), &json!("in"), &half),
        (&json!("7"), &json!("out"), &half),
    ];
    assert_eq!(trims(batch), expected);
    Ok(())
}

/// LE CRITÈRE : Alt+glisser plan3 de 12 pixels en glisse le contenu de 7
/// images, d'un seul `slip`, qui dit ce que la scène a lu.
///
/// La mutation qu'elle tue, dans `window/grip/hold.rs` : le corps sous Alt
/// qui ne prend rien, ou qui déplace le clip.
#[test]
fn alt_dragging_a_clip_slips_its_content_in_one_call() -> TestResult {
    let mut shown = shown(accepts)?;
    let from = on(&shown, "V1", 300.0)?;
    dragged(&mut shown, from, (&[6.0, 12.0], 12.0), Modifiers::ALT)?;
    let edits = edits(&shown);
    let [slip] = edits.as_slice() else {
        return Err(format!("{edits:?}").into());
    };
    assert_eq!(
        (&slip["op"], &slip["clip_id"], &slip["delta"]),
        (&json!("slip"), &json!("8"), &json!("7/24"))
    );
    assert_eq!(slip["seen"]["position"], json!("6/1"));
    Ok(())
}

/// LE CRITÈRE : Alt+Maj+glisser plan2 de 12 pixels le fait coulisser de 7
/// images entre plan1 et plan3, d'un seul `slide`.
///
/// La mutation qu'elle tue, dans `window/grip/hold.rs` : Maj jamais lu
/// sous Alt, qui glisse le contenu au lieu de faire coulisser.
#[test]
fn alt_shift_dragging_a_clip_slides_it_in_one_call() -> TestResult {
    let mut shown = shown(accepts)?;
    let from = on(&shown, "V1", 180.0)?;
    dragged(
        &mut shown,
        from,
        (&[6.0, 12.0], 12.0),
        Modifiers::ALT | Modifiers::SHIFT,
    )?;
    let edits = edits(&shown);
    let [slide] = edits.as_slice() else {
        return Err(format!("{edits:?}").into());
    };
    assert_eq!(
        (&slide["op"], &slide["clip_id"], &slide["delta"]),
        (&json!("slide"), &json!("7"), &json!("7/24"))
    );
    Ok(())
}

/// LE CRITÈRE : la voix lit tout son média ; Alt+glisser ne trouve rien à
/// glisser, la bulle dit « 0 image · limite » et le relâchement n'envoie
/// rien.
///
/// La mutation qu'elle tue, dans `domain/grip/glide.rs` : l'écart borné
/// jamais retenu, qui envoie un `slip` que le serveur refuse.
#[test]
fn a_slip_of_a_clip_that_plays_its_whole_media_sends_nothing() -> TestResult {
    let mut shown = shown(accepts)?;
    let before = asked(&shown);
    let from = on(&shown, "Voix", 200.0)?;
    shown.harness.event(Event::ModifiersChanged(Modifiers::ALT));
    press(&mut shown, from, &[6.0, 12.0]);
    assert!(says(&shown, "Glisser le contenu · 0 image · limite"));
    release(&mut shown, from + vec2(12.0, 0.0));
    shown
        .harness
        .event(Event::ModifiersChanged(Modifiers::NONE));
    assert!(quiet(&shown), "une réponse après le relâchement");
    assert_eq!(asked(&shown) - before, 0);
    Ok(())
}

/// V1 verrouillée : le bord commun ne roule rien, et rien ne part.
///
/// La mutation qu'elle tue, dans `domain/grip/roll.rs` : le verrou jamais
/// lu, et le lot qui part se faire refuser.
#[test]
fn a_roll_on_a_locked_track_sends_nothing() -> TestResult {
    fn locked(method: &str, params: &Value) -> Reply {
        match params["name"].as_str() {
            Some("timeline_inspect") => served(|page| page["tracks"][0]["locked"] = json!(true)),
            _ => accepts(method, params),
        }
    }
    let mut shown = shown(locked)?;
    let before = asked(&shown);
    let from = on(&shown, "V1", 241.0)?;
    press(&mut shown, from, &[6.0, 12.0]);
    release(&mut shown, from + vec2(12.0, 0.0));
    assert!(quiet(&shown), "une réponse après le relâchement");
    assert_eq!(asked(&shown) - before, 0);
    Ok(())
}

/// LE CRITÈRE : le menu Montage nomme les gestes à la souris, roll et
/// rognage d'un bord commun compris, et
/// comment les faire.
///
/// La mutation qu'elle tue, dans `window/menus/montage.rs` : les gestes à
/// la souris tus du menu.
#[test]
fn the_montage_menu_names_the_mouse_gestures() -> TestResult {
    let mut shown = shown(accepts)?;
    super::menus::unfold(&mut shown, "Montage");
    for said in [
        "Rouler la coupe : glisser le centre du bord commun de deux clips",
        "Rogner un clip seul : glisser son bord, à côté de la coupe",
        "Glisser le contenu : Alt+glisser le clip",
        "Faire coulisser : Alt+Maj+glisser le clip",
    ] {
        assert!(says(&shown, said), "{said}");
    }
    Ok(())
}
