//! L'image de la carte « Essais » de l'Analyse (SV-462), sur le faux
//! Buffer riche de la capture de l'Analyse : un essai déclaré il y a 40
//! jours sur `cuisine.rapide`, dont les posts publiés depuis se sont
//! marqués, puis un essai déclaré à la main, accroche contre accroche. Ce que `just capture` écrit dans `target/captures/`, en
//! grande fenêtre et en 1280 × 720.

use std::error::Error as StdError;
use std::fs;

use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use serde_json::json;
use svarog_review::Tabs;

use super::Bounded;
use super::capture_analysis::rich::{now, tick};
use super::capture_analysis::{folder, press, reach, save, shown};
use super::capture_tabs::Forgets;

/// Les tailles de fenêtre capturées, et le suffixe de leurs images.
const SCREENS: [([f32; 2], &str); 2] = [([1600.0, 900.0], ""), ([1280.0, 720.0], "-1280")];
const DAY: i64 = 86_400;

/// L'essai déjà en cours, tel que la fenêtre l'aurait gardé.
fn ongoing() -> String {
    json!({
        "plans": [{
            "account": "tt1",
            "factor": "Hook",
            "levels": ["question", "stop-doing"],
            "target": 1.5,
            "per_arm": 30,
            "noise": 0.52,
            "declared": now() - 40 * DAY,
            "seed": 462,
            "kind": "order",
            "posts": []
        }]
    })
    .to_string()
}

/// Choisit `item` dans le menu qui montre `shown`.
fn choose(harness: &mut Harness<'_, Tabs>, shown: &str, item: &str) {
    if let Some(combo) = harness
        .get_all_by_role(Role::ComboBox)
        .find(|node| node.value().as_deref() == Some(shown))
    {
        combo.scroll_to_me();
    }
    steps(harness);
    if let Some(combo) = harness
        .get_all_by_role(Role::ComboBox)
        .find(|node| node.value().as_deref() == Some(shown))
    {
        combo.click();
    }
    steps(harness);
    if let Some(node) = harness.get_all_by_label(item).last() {
        node.click();
    }
    steps(harness);
}

fn steps(harness: &mut Harness<'_, Tabs>) {
    for _ in 0..3 {
        harness.step();
    }
}

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_trials_are_written_as_pictures() -> Result<(), Box<dyn StdError>> {
    for (size, suffix) in SCREENS {
        let runtime = Bounded::new()?;
        let dir = folder()?;
        fs::write(dir.join("cache").join("essais.json"), ongoing())?;
        tick(true);
        let (mut harness, painter) = shown(&runtime, size, &dir, Box::new(Forgets))?;
        reach(&mut harness, "Essais");
        save(&painter, &harness, "diffusion-analyse-essais", suffix)?;
        choose(&mut harness, "Facteur", "Accroche");
        choose(&mut harness, "Variante A", "Question directe");
        choose(&mut harness, "Variante B", "Interdiction");
        press(&mut harness, Role::Button, "Déclarer l'essai");
        reach(&mut harness, "Essais en cours");
        save(
            &painter,
            &harness,
            "diffusion-analyse-essais-declare",
            suffix,
        )?;
        fs::remove_dir_all(&dir)?;
    }
    Ok(())
}
