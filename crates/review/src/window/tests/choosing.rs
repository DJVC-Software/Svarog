//! Les listes de l'inspecteur autres que « Ajouter un effet » (SV-553) :
//! la forme d'une transition, le choix d'un effet d'extension, la piste
//! sous laquelle baisser et la réplique du punch-in. Chacune peut passer
//! les sept choix que le `ComboBox` d'egui montrait dans ses 200 points :
//! le dernier s'y atteint d'un clic, là où il se montre.
//!
//! Le projet est celui de la vidéo de test (`mouse.rs`) : sur V1 (piste
//! 4), plan2 (clip 7) sur [120, 240) pixels, et la coupe de 3 s, à 120
//! pixels, qui porte un fondu enchaîné ; la voix sur la piste 5.

use std::error::Error as StdError;
use std::fs;

use egui::accesskit::Role;
use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::{Value, json};

use super::extending::chosen;
use super::mouse::{accepts, edits, on, press, release};
use super::{Shown, TestResult};
use crate::client::tests::bench::{TEST_100, like_main, outcome};
use crate::client::tests::captioning::got;
use crate::client::tests::stub::Reply;
use crate::extension::{Offers, scan};

/// La coupe de 3 s de V1, telle que sa prise se nomme.
const CUT: &str = "Coupe de V1 à 00:00:03.000";

/// Un paquet d'effets dont le choix « Nuance » offre douze options.
pub(super) const HUES: &str = r#"
name = "teintes"
version = "0.1.0"
title = "Teintes"
description = "Une teinte parmi douze."
provides = ["effect"]

[[effects]]
id = "teinte"
title = "Teinte"
kind = "video"

[[effects.params]]
name = "hue"
title = "Nuance"
type = "choice"
default = "t06"
options = [
  { id = "t01", title = "Rouge", value = "0" },
  { id = "t02", title = "Orange", value = "30" },
  { id = "t03", title = "Jaune", value = "60" },
  { id = "t04", title = "Citron", value = "90" },
  { id = "t05", title = "Vert", value = "120" },
  { id = "t06", title = "Émeraude", value = "150" },
  { id = "t07", title = "Cyan", value = "180" },
  { id = "t08", title = "Azur", value = "210" },
  { id = "t09", title = "Bleu", value = "240" },
  { id = "t10", title = "Violet", value = "270" },
  { id = "t11", title = "Magenta", value = "300" },
  { id = "t12", title = "Rose d'une aube d'été sur la lagune, longue à lire", value = "330" },
]

[[effects.filters]]
name = "hue"
options = { h = "{hue}" }
"#;

/// Le dernier choix de la Nuance.
pub(super) const LAST_HUE: &str = "Rose d'une aube d'été sur la lagune, longue à lire";

/// Les effets du paquet des teintes, lus d'un dossier comme la fenêtre
/// lit celui des données.
pub(super) fn hues() -> Result<Offers, Box<dyn StdError>> {
    let dir = std::env::temp_dir().join(format!("svarog-teintes-{}", std::process::id()));
    fs::create_dir_all(dir.join("teintes"))?;
    fs::write(dir.join("teintes").join("extension.toml"), HUES)?;
    let offers = Offers::of(&scan(&dir));
    if offers.all().is_empty() {
        return Err("le paquet des teintes n'offre aucun effet".into());
    }
    Ok(offers)
}

/// [`accepts`], la page de `timeline_inspect` passée par `change`.
pub(super) fn paged(method: &str, params: &Value, change: fn(&mut Value)) -> Reply {
    if params["name"] != "timeline_inspect" {
        return accepts(method, params);
    }
    let Ok(mut page) = serde_json::from_str::<Value>(TEST_100) else {
        return Reply::Error;
    };
    change(&mut page);
    outcome(&page, false)
}

/// Le clip 7 portant la teinte.
pub(super) fn tinted(method: &str, params: &Value) -> Reply {
    paged(method, params, |page| {
        let tint = json!([{ "extension": "teintes", "effect": "teinte" }]);
        if let Some(clips) = page["clips"].as_array_mut() {
            for clip in clips.iter_mut().filter(|clip| clip["id"] == "7") {
                clip["extension_effects"] = tint.clone();
            }
        }
    })
}

/// La liste nommée `label` amenée dans la vue de l'inspecteur, puis
/// ouverte d'un clic.
pub(super) fn open(shown: &mut Shown, label: &str) -> TestResult {
    let list = |shown: &Shown| {
        shown
            .harness
            .query_all_by_label(label)
            .find(|node| node.accesskit_node().role() == Role::ComboBox)
            .map(|node| node.accesskit_node().id())
    };
    let id = list(shown).ok_or_else(|| format!("pas de liste « {label} »"))?;
    shown.harness.get_by(|node| node.id() == id).scroll_to_me();
    // Le défilement d'egui s'anime : quelques images pour qu'il arrive.
    shown.harness.run_steps(20);
    shown.harness.get_by(|node| node.id() == id).click();
    shown.harness.run_steps(4);
    Ok(())
}

/// Le choix `title` de la liste ouverte cliqué là où il se montre :
/// fermée, la liste montre déjà le choix en place, l'entrée est le
/// dernier nœud qui le nomme.
pub(super) fn pick(shown: &mut Shown, title: &str) -> TestResult {
    let entry = shown
        .harness
        .query_all_by_label(title)
        .rfind(|node| node.accesskit_node().role() != Role::ComboBox)
        .ok_or_else(|| format!("pas de choix « {title} »"))?;
    entry.click();
    shown.harness.step();
    Ok(())
}

/// LE CRITÈRE : la forme d'une transition offre vingt-trois choix ; le
/// dernier, « Rideau vertical », se choisit d'un clic là où il se montre.
///
/// La mutation qu'elle tue, dans `inspector/shape.rs` : la liste laissée
/// au `ComboBox` d'egui, dont le clic sur un choix caché ferme la liste.
#[test]
fn the_last_shape_of_a_transition_is_chosen_where_it_shows() -> TestResult {
    let mut shown = Shown::wide(accepts)?;
    shown.until_shown("V1")?;
    shown.harness.get_by_label(CUT).click();
    shown.harness.run_steps(2);
    open(&mut shown, "Forme")?;
    pick(&mut shown, "Rideau vertical")?;
    shown.until_answered()?;
    let kinds: Vec<Value> = edits(&shown).iter().map(|e| e["kind"].clone()).collect();
    assert_eq!(kinds, [json!("curtain_vertical")]);
    Ok(())
}

/// LE CRITÈRE : le choix « Nuance » d'un effet d'extension offre douze
/// options ; la dernière se choisit d'un clic là où elle se montre.
///
/// La mutation qu'elle tue, dans `inspector/control.rs` : le choix
/// laissé au `ComboBox` d'egui.
#[test]
fn the_last_option_of_an_extension_choice_is_chosen_where_it_shows() -> TestResult {
    let mut shown = chosen(tinted, hues()?, ("V1", 180.0))?;
    open(&mut shown, "Nuance")?;
    pick(&mut shown, LAST_HUE)?;
    shown.until_answered()?;
    let tint = json!([{ "extension": "teintes", "effect": "teinte",
                        "values": { "hue": "t12" } }]);
    let sent = json!({ "op": "set_clip", "clip_id": "7", "extension_effects": tint });
    assert_eq!(edits(&shown), [sent]);
    Ok(())
}

/// Neuf pistes son de plus, vides, sous la voix.
fn crowded(method: &str, params: &Value) -> Reply {
    paged(method, params, |page| {
        if let Some(tracks) = page["tracks"].as_array_mut() {
            for rank in 1..=9 {
                tracks.push(json!({
                    "clip_count": 0, "kind": "audio", "layer_count": 0, "locked": false,
                    "muted": false, "name": format!("Son {rank}"), "track_id": format!("{}", 20 + rank),
                }));
            }
        }
    })
}

/// LE CRITÈRE : avec dix pistes qui sonnent, « Baisser sous » offre onze
/// choix ; le dernier, « Son 9 », se choisit d'un clic là où il se montre.
#[test]
fn the_last_track_to_duck_under_is_chosen_where_it_shows() -> TestResult {
    let mut shown = Shown::wide(crowded)?;
    shown.until_shown("V1")?;
    let plan2 = on(&shown, "V1", 180.0)?;
    press(&mut shown, plan2, &[]);
    release(&mut shown, plan2);
    shown.harness.run_steps(4);
    open(&mut shown, "Baisser sous")?;
    pick(&mut shown, "Son 9")?;
    shown.until_answered()?;
    let duck = json!({ "under": "29", "depth": 9 });
    let expected = json!({ "op": "set_track", "track_id": "4", "duck": duck });
    assert_eq!(edits(&shown), [expected]);
    Ok(())
}

/// Douze répliques, une par seconde.
fn twelve() -> String {
    (1..=12)
        .map(|n| format!("{n}\n00:00:{n:02},000 --> 00:00:{n:02},500\nRéplique {n}\n"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Le bouchon : les douze répliques sous `fr`, le reste comme la vidéo de
/// test.
fn spoken(method: &str, params: &Value, _: &[(String, Value)]) -> Reply {
    match params["name"].as_str() {
        Some("subtitles_get") => got(&twelve()),
        Some("timeline_edit") => accepts(method, params),
        _ => like_main(method, params),
    }
}

/// LE CRITÈRE : avec douze répliques lues, la liste du punch-in offre
/// treize choix ; la dernière réplique se choisit d'un clic là où elle se
/// montre, et la liste la montre choisie.
#[test]
fn the_last_cue_of_the_punch_in_is_chosen_where_it_shows() -> TestResult {
    let mut shown = Shown::wide_seeing(spoken)?;
    shown.until_shown("Voix")?;
    super::subtitles::validate(&mut shown, "fr");
    shown.until_shown("Réplique 12")?;
    let plan2 = on(&shown, "V1", 180.0)?;
    press(&mut shown, plan2, &[]);
    release(&mut shown, plan2);
    shown.harness.run_steps(4);
    open(&mut shown, "Réplique")?;
    pick(&mut shown, "12 · Réplique 12")?;
    shown.harness.run_steps(2);
    let list = shown
        .harness
        .query_all_by_label("Réplique")
        .find(|node| node.accesskit_node().role() == Role::ComboBox)
        .ok_or("pas de liste « Réplique »")?;
    let value = list.accesskit_node().value();
    assert_eq!(value.as_deref(), Some("12 · Réplique 12"));
    Ok(())
}
