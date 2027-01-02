//! La carte « Effets d'extension » de l'inspecteur d'un clip (SV-510) :
//! chaque geste — ajouter, régler, éteindre, réordonner, retirer — part
//! en un seul `set_clip { extension_effects }`, la liste entière ; un
//! effet dont l'extension manque se dit et se retire encore.
//!
//! Les effets offerts sont ceux de l'exemple Rétro du dépôt
//! (`examples/extensions/retro`), lus comme la fenêtre les lit. Le projet
//! est celui de la vidéo de test (`mouse.rs`) : sur V1, plan2 (clip 7)
//! sur [120, 240) pixels ; sur Voix, la voix (clip 9) sur [40, 440).

use std::error::Error as StdError;
use std::fs;

use egui::Id;
use egui_kittest::kittest::Queryable;
use serde_json::{Value, json};

use super::mouse::{accepts, edits, on, press, quiet, release};
use super::titles::retype;
use super::{Shown, TestResult};
use crate::client::tests::bench::{TEST_100, outcome};
use crate::client::tests::stub::{Reply, Script};
use crate::extension::{Offers, scan};

/// Le manifeste de l'exemple Rétro.
const RETRO: &str = include_str!("../../../../../examples/extensions/retro/extension.toml");

/// Les cartes repliées pour que celle des effets d'extension tienne dans
/// la fenêtre : le repli tient au titre (`inspector/fold.rs`).
const FOLDED: [&str; 11] = [
    "Clip",
    "Audio",
    "Silences",
    "Transformation",
    "Couleur",
    "Effets",
    "Incrustation",
    "Masque",
    "Mouvement",
    "Effets audio",
    "Temps",
];

/// Les effets de l'extension Rétro, lus d'un dossier comme la fenêtre lit
/// celui des données.
pub(super) fn retro() -> Result<Offers, Box<dyn StdError>> {
    let dir = std::env::temp_dir().join(format!("svarog-retro-{}", std::process::id()));
    fs::create_dir_all(dir.join("retro"))?;
    fs::write(dir.join("retro").join("extension.toml"), RETRO)?;
    let offers = Offers::of(&scan(&dir));
    if offers.all().is_empty() {
        return Err("l'exemple Rétro n'offre aucun effet".into());
    }
    Ok(offers)
}

/// [`accepts`], le clip 7 portant `effects` dans la page que
/// `timeline_inspect` rend.
fn carrying(method: &str, params: &Value, effects: &Value) -> Reply {
    if params["name"] != "timeline_inspect" {
        return accepts(method, params);
    }
    let Ok(mut page) = serde_json::from_str::<Value>(TEST_100) else {
        return Reply::Error;
    };
    if let Some(clips) = page["clips"].as_array_mut() {
        for clip in clips.iter_mut().filter(|clip| clip["id"] == "7") {
            clip["extension_effects"] = effects.clone();
        }
    }
    outcome(&page, false)
}

/// Le clip 7 portant le grain puis l'écho de Rétro.
pub(super) fn both(method: &str, params: &Value) -> Reply {
    carrying(method, params, &two())
}

/// Le clip 7 portant un effet d'une extension absente.
fn gone(method: &str, params: &Value) -> Reply {
    let gone = json!([{ "extension": "absente", "effect": "flou" }]);
    carrying(method, params, &gone)
}

/// La fenêtre large servie par `script`, les effets `offers` offerts, le
/// clip sous `x` pixels de la piste `lane` choisi, les autres cartes
/// repliées.
pub(super) fn chosen(
    script: Script,
    offers: Offers,
    spot: (&str, f32),
) -> Result<Shown, Box<dyn StdError>> {
    chosen_in(Shown::wide(script)?, offers, spot)
}

/// [`chosen`], dans la fenêtre `shown` déjà faite.
pub(super) fn chosen_in(
    mut shown: Shown,
    offers: Offers,
    (lane, x): (&str, f32),
) -> Result<Shown, Box<dyn StdError>> {
    if let Some(window) = shown.harness.state_mut() {
        window.offers = offers;
    }
    shown.harness.ctx.data_mut(|data| {
        for title in FOLDED {
            data.insert_temp(Id::new(("inspecteur-section", title)), false);
        }
    });
    shown.until_shown("V1")?;
    let clip = on(&shown, lane, x)?;
    press(&mut shown, clip, &[]);
    release(&mut shown, clip);
    for _ in 0..50 {
        shown.harness.step();
        if quiet(&shown) {
            break;
        }
    }
    Ok(shown)
}

/// Le clic sur `label`, puis la réponse.
fn clicked(shown: &mut Shown, label: &str) -> TestResult {
    shown.harness.get_by_label(label).click();
    shown.harness.step();
    shown.until_answered()
}

/// Ce que `set_clip` envoie pour le clip 7 et `effects`.
fn sent(effects: &Value) -> Value {
    json!({ "op": "set_clip", "clip_id": "7", "extension_effects": effects })
}

/// Le grain puis l'écho de Rétro, tels que le clip 7 les porte.
fn two() -> Value {
    json!([
        { "extension": "retro", "effect": "grain" },
        { "extension": "retro", "effect": "echo" },
    ])
}

/// LE CRITÈRE : choisir « Grain » dans « Ajouter un effet » l'ajoute à
/// ses valeurs par défaut, d'un seul `set_clip`.
///
/// La mutation qu'elle tue, dans `inspector/added.rs` : l'effet rangé
/// sous le titre de l'extension, ou la liste réduite au nouvel effet.
#[test]
fn adding_an_offered_effect_sends_the_list_with_it() -> TestResult {
    let mut shown = chosen(accepts, retro()?, ("V1", 180.0))?;
    shown.harness.get_by_label("Ajouter un effet").click();
    shown.harness.run_steps(2);
    clicked(&mut shown, "Grain · Rétro")?;
    let grain = json!([{ "extension": "retro", "effect": "grain" }]);
    assert_eq!(edits(&shown), [sent(&grain)]);
    Ok(())
}

/// Une piste son ne se voit offrir que l'écho : le grain n'a pas d'image
/// où s'appliquer.
#[test]
fn an_audio_clip_is_offered_only_sound_effects() -> TestResult {
    let mut shown = chosen(accepts, retro()?, ("Voix", 200.0))?;
    shown.harness.get_by_label("Ajouter un effet").click();
    shown.harness.run_steps(2);
    let count = |label| shown.harness.query_all_by_label(label).count();
    assert_eq!(count("Écho · Rétro"), 1, "l'écho offert");
    assert_eq!(count("Grain · Rétro"), 0, "le grain offert");
    Ok(())
}

/// Décocher « Grain » l'éteint sans le retirer, la liste entière partie.
#[test]
fn unchecking_an_effect_turns_it_off_and_keeps_it() -> TestResult {
    let mut shown = chosen(both, retro()?, ("V1", 180.0))?;
    clicked(&mut shown, "Grain")?;
    let off = json!([
        { "extension": "retro", "effect": "grain", "enabled": false },
        { "extension": "retro", "effect": "echo" },
    ]);
    assert_eq!(edits(&shown), [sent(&off)]);
    Ok(())
}

/// « ↓ » sous le grain le passe après l'écho : l'ordre est celui du rendu.
#[test]
fn moving_an_effect_down_swaps_it_with_the_next() -> TestResult {
    let mut shown = chosen(both, retro()?, ("V1", 180.0))?;
    let down = shown.harness.query_all_by_label("↓").next();
    let at = down
        .map(|node| node.rect().center())
        .ok_or("aucun bouton ↓")?;
    press(&mut shown, at, &[]);
    release(&mut shown, at);
    shown.until_answered()?;
    let swapped = json!([
        { "extension": "retro", "effect": "echo" },
        { "extension": "retro", "effect": "grain" },
    ]);
    assert_eq!(edits(&shown), [sent(&swapped)]);
    Ok(())
}

/// La force tapée du grain part en entier, l'autre effet inchangé.
#[test]
fn a_typed_amount_is_sent_as_the_effect_value() -> TestResult {
    let mut shown = chosen(both, retro()?, ("V1", 180.0))?;
    retype(&mut shown, "Force", "40")?;
    let set = json!([
        { "extension": "retro", "effect": "grain", "values": { "amount": 40 } },
        { "extension": "retro", "effect": "echo" },
    ]);
    assert_eq!(edits(&shown), [sent(&set)]);
    Ok(())
}

/// LE CRITÈRE : sans l'extension, l'effet se dit absent et ignoré au
/// rendu, et « Retirer » l'ôte encore de la liste.
#[test]
fn an_effect_of_a_missing_extension_is_told_and_can_be_removed() -> TestResult {
    let mut shown = chosen(gone, Offers::default(), ("V1", 180.0))?;
    let told = shown
        .harness
        .query_by_label_contains("Extension absente")
        .is_some();
    assert!(told, "l'absence tue");
    clicked(&mut shown, "Retirer")?;
    assert_eq!(edits(&shown), [sent(&json!([]))]);
    Ok(())
}

/// Sans effet sur le clip ni extension qui en offre, la carte n'est pas
/// là.
#[test]
fn without_offers_or_effects_the_card_is_absent() -> TestResult {
    let shown = chosen(accepts, Offers::default(), ("V1", 180.0))?;
    let count = shown
        .harness
        .query_all_by_label("Effets d'extension")
        .count();
    assert_eq!(count, 0);
    Ok(())
}
