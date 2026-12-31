//! Les titres sur la fenêtre attachée au bouchon (SV-351) : `Titre` dans la
//! barre, un calque pris à la souris comme un clip, et l'inspecteur qui le
//! montre et le change.
//!
//! Le projet est celui de la vidéo de test (`mouse.rs`), auquel la page
//! ajoute, sous Voix, la piste Titres, la piste 10, et sur elle
//! « Ouverture », le calque 12, en [0, 80) pixels, et « Générique », le
//! calque 11, en [320, 400) : 0 à 2 s, puis 8 à 10 s. Chaque attendu est
//! écrit à la main depuis ces nombres.

use egui::accesskit::Role;
use egui::{Key, pos2, vec2};
use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::{Value, json};

use super::mouse::{accepts, asked, edits, on, press, quiet, rect, release};
use super::{FAMILY, Mode, Shown, TestResult};
use crate::client::tests::bench::outcome;
use crate::client::tests::stub::Reply;
use crate::client::tests::writing::served;

/// La piste Titres et ses deux calques, ajoutés à la page.
pub(super) fn titled(page: &mut Value) {
    let titles = json!({
        "clip_count": 0, "kind": "text", "layer_count": 2,
        "locked": false, "muted": false, "name": "Titres", "track_id": "10",
    });
    if let Some(tracks) = page["tracks"].as_array_mut() {
        tracks.push(titles);
    }
    let layer = |id: &str, content: &str, start: &str| {
        json!({
            "content": content, "id": id, "track_id": "10",
            "range": { "start": start, "duration": "2/1" },
        })
    };
    page["layers"] = json!([
        layer("12", "Ouverture", "0/1"),
        layer("11", "Générique", "8/1"),
    ]);
}

/// Le projet titré ; chaque écriture aboutit, et la relecture le rend
/// inchangé.
pub(super) fn titling(method: &str, params: &Value) -> Reply {
    let written = json!({
        "created_layer_ids": [], "duration": "11/1",
        "duration_display": "00:00:11.000", "history_position": 1,
    });
    match params["name"].as_str() {
        Some("timeline_inspect") => served(titled),
        Some("text_layer_edit") => outcome(&written, false),
        _ => accepts(method, params),
    }
}

/// Les arguments de chaque `text_layer_edit` que le bouchon a reçu.
pub(super) fn layer_edits(shown: &Shown) -> Vec<Value> {
    let record = shown.stub.record();
    let named = |(_, params): &&(String, Value)| params["name"] == "text_layer_edit";
    let arguments = |(_, params): &(String, Value)| params["arguments"].clone();
    record
        .requests
        .iter()
        .filter(named)
        .map(arguments)
        .collect()
}

/// Le bouton `Titre` de la barre.
fn titre(shown: &Shown) -> egui_kittest::Node<'_> {
    shown.harness.get_by_role_and_label(Role::Button, "Titre")
}

/// Un clic sur le calque `label` de la timeline, puis les deux images où
/// l'inspecteur le montre.
pub(super) fn choose(shown: &mut Shown, label: &str) -> TestResult {
    let block = rect(shown, label)?.center();
    press(shown, block, &[]);
    release(shown, block);
    shown.harness.step();
    Ok(())
}

/// LE CRITÈRE de `Titre`, sur l'écran étroit : la tête de lecture posée à
/// 2 s d'un clic dans la règle, `Titre` envoie un seul `create`, sur la
/// piste Titres, de 2 s à 5 s, au texte « Titre » et dans la famille que
/// le contexte du harnais dit dessiner.
///
/// Les mutations qu'elle tue, dans `window.rs` : le titre posé en zéro, et
/// non à la tête de lecture ; la famille lue du contexte remplacée par
/// celle de l'interface sous Windows, écrite en dur.
#[test]
fn titre_sends_one_create_at_the_playhead() -> TestResult {
    let mut shown = Shown::new(Mode::Serve, titling)?;
    shown.until_shown("Générique")?;
    let ruler = rect(&shown, "00:00:00.000")?.center().y;
    let tick = pos2(on(&shown, "V1", 80.0)?.x, ruler);
    press(&mut shown, tick, &[]);
    release(&mut shown, tick);
    titre(&shown).click();
    shown.harness.step();
    shown.until_answered()?;
    let style = json!({
        "font_family": FAMILY, "size_px": 64, "color": "#ffffffff", "align": "center",
    });
    let create = json!({
        "op": "create", "track_id": "10", "content": "Titre", "style": style,
        "range": { "start": "2/1", "duration": "3/1" },
    });
    assert_eq!(layer_edits(&shown), [create]);
    Ok(())
}

/// Sans piste de titres, `Titre` est inactif, et un clic n'envoie rien.
///
/// La mutation qu'elle tue, dans `window/bar.rs` : `Titre` actif sans
/// piste de titres.
#[test]
fn titre_is_inactive_without_a_title_track() -> TestResult {
    let mut shown = Shown::new(Mode::Serve, accepts)?;
    shown.until_shown("voix.wav")?;
    assert!(titre(&shown).accesskit_node().is_disabled());
    let before = asked(&shown);
    titre(&shown).click();
    shown.harness.step();
    assert!(quiet(&shown), "une réponse de trop");
    assert_eq!(asked(&shown), before);
    Ok(())
}

/// « Générique » tiré par son corps de 40 pixels : un seul `update` de son
/// intervalle, une seconde plus loin, et aucun `timeline_edit`.
///
/// La mutation qu'elle tue, dans `window/preview.rs` : les calques
/// dessinés sans prendre le pointeur, et rien ne part.
#[test]
fn a_layer_dragged_by_its_body_sends_one_update_of_its_range() -> TestResult {
    let mut shown = Shown::new(Mode::Serve, titling)?;
    shown.until_shown("Générique")?;
    let from = on(&shown, "Titres", 360.0)?;
    press(&mut shown, from, &[20.0, 40.0]);
    release(&mut shown, from + vec2(40.0, 0.0));
    shown.until_answered()?;
    let range = json!({ "start": "9/1", "duration": "2/1" });
    let update = json!({ "op": "update", "layer_id": "11", "range": range });
    assert_eq!(layer_edits(&shown), [update]);
    assert_eq!(edits(&shown), Vec::<Value>::new());
    Ok(())
}

/// Un calque choisi d'un clic : l'inspecteur montre en tête son texte,
/// sa piste et son début (SV-466), puis ses champs et sa fin, sans un
/// appel.
///
/// La mutation qu'elle tue, dans `window/inspector.rs` : le choix cherché
/// parmi les clips seuls, et l'inspecteur muet.
#[test]
fn a_layer_chosen_on_the_timeline_shows_in_the_inspector() -> TestResult {
    let mut shown = Shown::wide(titling)?;
    shown.until_shown("Générique")?;
    let before = layer_edits(&shown).len() + edits(&shown).len();
    choose(&mut shown, "Générique")?;
    let value = |label| shown.harness.get_by_label(label).value();
    assert_eq!(value("Texte").as_deref(), Some("Générique"));
    assert_eq!(value("Début").as_deref(), Some("00:00:08.000"));
    assert_eq!(value("Durée").as_deref(), Some("00:00:02.000"));
    // L'en-tête est au bord du panneau, que ses cartes élargissent : le
    // titre du panneau le borne, plutôt que sa largeur d'ouverture.
    let panel = shown.harness.get_by_label("Inspecteur").rect().left();
    for label in [
        "Générique",
        "Titres · 00:00:08.000",
        "00:00:10.000",
        "Retirer",
    ] {
        let mut nodes = shown.harness.query_all_by_label(label);
        let inspected = nodes.any(|node| node.rect().left() >= panel);
        assert!(inspected, "{label} : {:?}", shown.harness.root());
    }
    assert_eq!(layer_edits(&shown).len() + edits(&shown).len(), before);
    Ok(())
}

/// Chaque champ du calque choisi est plus large que la cellule minimale de
/// la grille, `interact_size` d'egui : le panneau prenant la largeur de son
/// contenu, un champ s'y réduisait, et un instant y perdait son dernier
/// chiffre (`just capture`).
///
/// La mutation qu'elle tue, dans `window/inspector/sheet.rs` : le plancher
/// de la largeur d'un champ retiré.
#[test]
fn the_fields_of_a_chosen_layer_are_wider_than_the_smallest_cell() -> TestResult {
    let mut shown = Shown::wide(titling)?;
    shown.until_shown("Générique")?;
    choose(&mut shown, "Ouverture")?;
    let ctx = &shown.harness.ctx;
    let smallest = ctx.style_of(ctx.theme()).spacing.interact_size.x;
    for label in ["Texte", "Début", "Durée"] {
        let width = shown.harness.get_by_label(label).rect().width();
        assert!(width > smallest, "{label} : {width} points");
    }
    Ok(())
}

/// Le texte remplacé dans l'inspecteur, puis Entrée : un seul `update` de
/// son texte ; puis un début tapé, et Entrée : un seul `update` de son
/// intervalle, sa durée gardée.
///
/// La mutation qu'elle tue, dans `window/inspector/sheet.rs` : Entrée
/// jamais lue, et rien ne part.
#[test]
fn each_field_validated_with_enter_sends_one_update_of_that_field() -> TestResult {
    let mut shown = Shown::wide(titling)?;
    shown.until_shown("Générique")?;
    choose(&mut shown, "Ouverture")?;
    retype(&mut shown, "Texte", "Bienvenue")?;
    retype(&mut shown, "Début", "00:00:01.000")?;
    let range = json!({ "start": "1/1", "duration": "2/1" });
    let updates = [
        json!({ "op": "update", "layer_id": "12", "content": "Bienvenue" }),
        json!({ "op": "update", "layer_id": "12", "range": range }),
    ];
    assert_eq!(layer_edits(&shown), updates);
    Ok(())
}

/// Le champ `label` vidé, `text` tapé à sa place, Entrée, puis la réponse.
///
/// Vidé touche à touche, en arrière puis en avant : sans police, le
/// harnais ne mesure aucun glyphe, et ni COMMAND+A ni Fin ne déplacent le
/// curseur, que le clic laisse au début ; avec une police, il le laisse où
/// il tombe. Les deux effacements couvrent les deux cas.
pub(super) fn retype(shown: &mut Shown, label: &str, text: &str) -> TestResult {
    shown.harness.get_by_label(label).click();
    shown.harness.step();
    let typed = shown
        .harness
        .get_by_label(label)
        .value()
        .unwrap_or_default();
    for key in [Key::Backspace, Key::Delete] {
        for _ in typed.chars() {
            shown.harness.key_press(key);
        }
    }
    shown.harness.step();
    shown.harness.get_by_label(label).type_text(text);
    shown.harness.step();
    shown.harness.key_press(Key::Enter);
    shown.harness.step();
    shown.until_answered()
}

/// `Retirer` envoie un seul `delete` du calque choisi.
///
/// La mutation qu'elle tue, dans `window/inspector/sheet.rs` : `Retirer`
/// jamais lu.
#[test]
fn retirer_sends_one_delete_of_the_chosen_layer() -> TestResult {
    let mut shown = Shown::wide(titling)?;
    shown.until_shown("Générique")?;
    choose(&mut shown, "Ouverture")?;
    shown.harness.get_by_label("Retirer").click();
    shown.harness.step();
    shown.until_answered()?;
    let delete = json!({ "op": "delete", "layer_id": "12" });
    assert_eq!(layer_edits(&shown), [delete]);
    Ok(())
}

/// LE CRITÈRE de SV-380 : Suppr sur un titre choisi envoie le même
/// `delete` que `Retirer`, et aucun `timeline_edit`.
///
/// La mutation qu'elle tue, dans `window/grip/scrap.rs` : seul le clip
/// choisi retiré, le titre ignoré.
#[test]
fn delete_removes_the_chosen_layer() -> TestResult {
    let mut shown = Shown::wide(titling)?;
    shown.until_shown("Générique")?;
    choose(&mut shown, "Ouverture")?;
    shown.harness.key_press(Key::Delete);
    shown.harness.step();
    shown.until_answered()?;
    let delete = json!({ "op": "delete", "layer_id": "12" });
    assert_eq!(layer_edits(&shown), [delete]);
    assert!(edits(&shown).is_empty(), "{:?}", edits(&shown));
    Ok(())
}
