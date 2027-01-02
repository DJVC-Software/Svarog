//! Une liste de l'inspecteur ouverte, et la ligne d'un curseur avec unité
//! (SV-553) : la liste reste dans l'inspecteur, lisible ; la première
//! flèche mène au choix en cours ; aucune unité n'est coupée au bord.
//!
//! Les largeurs se mesurent dans la police du poste : sans elle, egui ne
//! mesure aucun glyphe. Le projet est celui de la vidéo de test
//! (`mouse.rs`) : sur V1, plan2 (clip 7) sur [120, 240) pixels.

use std::error::Error as StdError;
use std::fs;

use egui::panel::PanelState;
use egui::{Id, Key, Rect, vec2};
use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::{Value, json};

use super::choosing::{LAST_HUE, hues, open, paged, tinted};
use super::extending::{chosen, chosen_in};
use super::{Shown, TestResult};
use crate::SystemFont;
use crate::client::tests::bench::Bench;
use crate::client::tests::stub::{Answers, Mode, Reply};
use crate::extension::{Offers, scan};

/// La marge intérieure du panneau de côté.
const MARGIN: f32 = 12.0;
/// La largeur où un choix se lit, au moins, en points.
const LEGIBLE: f32 = 160.0;

/// Le manifeste de Studio son.
const STUDIO: &str = include_str!("../../../../../examples/extensions/studio-son/extension.toml");

/// Le dedans du panneau de l'inspecteur, sa marge ôtée.
fn inside(shown: &Shown) -> Result<Rect, Box<dyn StdError>> {
    let panel = PanelState::load(&shown.harness.ctx, Id::new("inspecteur"));
    Ok(panel
        .ok_or("pas de panneau de l'inspecteur")?
        .outer_rect
        .shrink(MARGIN))
}

/// La police du poste posée sur la fenêtre `shown`.
fn lettered(shown: &Shown) -> TestResult {
    crate::apply(&shown.harness.ctx, SystemFont::detect()?);
    Ok(())
}

/// LE CRITÈRE : la liste « Nuance » ouverte, son plus long choix plus
/// large que le bouton, chaque choix reste dans l'inspecteur, et assez
/// large pour se lire.
///
/// La mutation qu'elle tue, dans `inspector/dropdown.rs` : la liste
/// laissée à la largeur de son plus long choix, qu'egui ne borne qu'à
/// l'écran.
#[test]
fn an_open_list_stays_inside_the_inspector() -> TestResult {
    let mut shown = chosen(tinted, hues()?, ("V1", 180.0))?;
    lettered(&shown)?;
    shown.harness.run_steps(8);
    open(&mut shown, "Nuance")?;
    let inside = inside(&shown)?;
    for title in ["Rouge", "Émeraude", LAST_HUE] {
        let entry = shown
            .harness
            .query_all_by_label(title)
            .last()
            .ok_or_else(|| format!("pas de choix « {title} »"))?;
        let rect = entry.rect();
        assert!(
            inside.contains_rect(rect),
            "« {title} » {rect:?} hors de {inside:?}"
        );
        assert!(
            rect.width() >= LEGIBLE,
            "« {title} » large de {}",
            rect.width()
        );
    }
    Ok(())
}

/// LE CRITÈRE : depuis le bouton de « Nuance », la liste ouverte au
/// clavier, la première flèche donne le focus au choix en cours,
/// « Émeraude », sixième des douze.
///
/// La mutation qu'elle tue : la flèche laissée à egui, qui donne le focus
/// au widget le plus proche dans sa direction.
#[test]
fn the_first_arrow_focuses_the_current_choice() -> TestResult {
    let mut shown = chosen(tinted, hues()?, ("V1", 180.0))?;
    let button = shown
        .harness
        .query_all_by_label("Nuance")
        .find(|node| node.accesskit_node().role() == egui::accesskit::Role::ComboBox)
        .ok_or("pas de liste « Nuance »")?;
    button.focus();
    shown.harness.run_steps(2);
    shown.harness.key_press(Key::Enter);
    shown.harness.run_steps(2);
    shown.harness.key_press(Key::ArrowDown);
    shown.harness.run_steps(4);
    let current = shown
        .harness
        .query_all_by_label("Émeraude")
        .last()
        .ok_or("pas de choix « Émeraude »")?;
    assert!(current.is_focused(), "« Émeraude » n'a pas le focus");
    Ok(())
}

/// Les effets de Studio son, lus d'un dossier comme la fenêtre lit celui
/// des données.
fn studio() -> Result<Offers, Box<dyn StdError>> {
    let dir = std::env::temp_dir().join(format!("svarog-studio-{}", std::process::id()));
    fs::create_dir_all(dir.join("studio-son"))?;
    fs::write(dir.join("studio-son").join("extension.toml"), STUDIO)?;
    let offers = Offers::of(&scan(&dir));
    if offers.all().is_empty() {
        return Err("Studio son n'offre aucun effet".into());
    }
    Ok(offers)
}

/// Le clip 7 portant la hauteur de voix de Studio son.
fn pitched(method: &str, params: &Value) -> Reply {
    paged(method, params, |page| {
        let pitch = json!([{ "extension": "studio-son", "effect": "hauteur" }]);
        if let Some(clips) = page["clips"].as_array_mut() {
            for clip in clips.iter_mut().filter(|clip| clip["id"] == "7") {
                clip["extension_effects"] = pitch.clone();
            }
        }
    })
}

/// LE CRITÈRE : dans la petite fenêtre du guide, la Hauteur de Studio son
/// dit son unité « demi-tons » entière, dans l'inspecteur.
///
/// La mutation qu'elle tue, dans `inspector/gauge.rs` : le curseur à
/// largeur fixe, qui pousse l'unité hors des 400 points du panneau.
#[test]
fn a_long_unit_is_never_cut_at_the_inspector_edge() -> TestResult {
    let bench = Bench::serving(Mode::Serve, Answers::Each(pitched))?;
    let shown = Shown::framed(bench, vec2(1_280.0, 720.0));
    lettered(&shown)?;
    let mut shown = chosen_in(shown, studio()?, ("V1", 180.0))?;
    shown.harness.get_by_label("demi-tons").scroll_to_me();
    shown.harness.run_steps(20);
    let unit = shown.harness.get_by_label("demi-tons").rect();
    let inside = inside(&shown)?;
    assert!(unit.width() > 0.0, "l'unité n'a pas de largeur");
    assert!(
        inside.contains_rect(unit),
        "« demi-tons » {unit:?} hors de {inside:?}"
    );
    Ok(())
}
