//! Les images du connecteur venu d'une extension (SV-498) : Réglages, où
//! la carte Comptes montre Carnet à côté de Buffer et la carte Extensions
//! dit ce que Carnet fournit ; et Diffusion › Connexions, où sa clé se
//! colle. L'exemple `examples/extensions/carnet` n'est pas lancé : sa
//! fiche vient du manifeste. Ce que `just capture` écrit dans
//! `target/captures/`.

use std::error::Error as StdError;
use std::path::Path;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use egui::vec2;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use svarog_review::{Catalog, Outlets, Relay, SystemFont, Tabs, TabsConfig, Trust, scan};

use super::Bounded;
use super::capture_tabs::{Nobody, Showcase, now, pages_with};
use super::paint::Painter;

const SETTINGS: &str = "../../target/captures/connecteur-extension.png";
const CONNECTIONS: &str = "../../target/captures/connecteur-extension-connexions.png";

/// Les onglets, Carnet branché et activé, à `size`.
fn shown(
    runtime: &Bounded,
    painter: &Painter,
    size: [f32; 2],
) -> Result<Harness<'static, Tabs>, Box<dyn StdError>> {
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/extensions");
    let carnet: Vec<_> = scan(&examples)
        .into_iter()
        .filter(|found| found.folder == "carnet")
        .collect();
    let mut trust = Trust::default();
    for found in &carnet {
        trust.set(found, true);
    }
    let outlets = Outlets::new(&carnet, &std::env::temp_dir());
    let handle = runtime.runtime()?.handle().clone();
    let relay =
        Relay::new(handle, Arc::new(Showcase), Arc::new(Nobody), now).with_outlets(&outlets);
    let catalog = Catalog::new(examples, trust);
    let tabs = Tabs::new(TabsConfig::default(), pages_with(relay, catalog));
    let show = |ui: &mut egui::Ui, tabs: &mut Tabs| {
        tabs.show(ui, |ui| {
            egui::CentralPanel::default().show(ui, |ui| ui.label("écran de montage"));
            None
        });
    };
    let harness = Harness::builder()
        .with_size(vec2(size[0], size[1]))
        .renderer(painter.clone())
        .build_ui_state(show, tabs);
    svarog_review::apply(&harness.ctx, SystemFont::detect()?);
    Ok(harness)
}

/// Dessine jusqu'à ce que rien ne coure plus.
fn settle(harness: &mut Harness<'_, Tabs>) {
    for _ in 0..200 {
        harness.step();
        let running = ["Relève en cours…", "Lecture en cours…"];
        if running
            .iter()
            .all(|label| harness.query_by_label(label).is_none())
        {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    for _ in 0..3 {
        harness.step();
    }
}

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_extension_connector_is_written_as_pictures() -> Result<(), Box<dyn StdError>> {
    let runtime = Bounded::new()?;
    let painter = Painter::default();
    let mut harness = shown(&runtime, &painter, [1280.0, 2100.0])?;
    harness.step();
    harness.get_by_label("Diffusion").click();
    settle(&mut harness);
    harness.get_by_label("Connexions").click();
    settle(&mut harness);
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    painter.paint(&harness).save(&root.join(CONNECTIONS))?;
    if let Some(node) = harness.query_all_by_label("Réglages").next() {
        node.click();
    }
    settle(&mut harness);
    painter.paint(&harness).save(&root.join(SETTINGS))?;
    Ok(())
}
