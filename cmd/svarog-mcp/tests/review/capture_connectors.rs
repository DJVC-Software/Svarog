//! L'image de Réglages › Comptes (SV-495) : Buffer, son logo, son état
//! après une relève sur le faux Buffer, ce qu'il sait faire et ce qu'il ne
//! sait pas, grisé avec sa raison ; Mastodon et `YouTube` avec le logo de
//! leur réseau, et les réseaux fermés avec leur raison (SV-497) ; Zernio,
//! Upload-Post et Ayrshare avec leur glyphe, et les services sans
//! connecteur avec leur raison (SV-496). Ce que `just capture` écrit dans
//! `target/captures/reglages-comptes.png`, sans clé ni réseau.

use std::error::Error as StdError;
use std::path::Path;
use std::thread;
use std::time::Duration;

use egui::vec2;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use svarog_review::{SystemFont, Tabs, TabsConfig};

use super::Bounded;
use super::capture_tabs::open_pages;
use super::paint::Painter;

/// La fenêtre capturée, en points : assez haute pour la carte Comptes.
const SCREEN: [f32; 2] = [1600.0, 1900.0];
const PICTURE: &str = "../../target/captures/reglages-comptes.png";
/// Les cartes de Connexions : la clé Mastodon, le consentement `YouTube`
/// et la clé de chaque service (SV-496).
const CONNECTIONS: &str = "../../target/captures/connexions-reseaux.png";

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

/// Le harnais des onglets, les réseaux ouverts branchés, à la taille de
/// la capture.
fn shown(
    runtime: &Bounded,
    painter: &Painter,
) -> Result<Harness<'static, Tabs>, Box<dyn StdError>> {
    let tabs = Tabs::new(TabsConfig::default(), open_pages(runtime)?);
    let show = |ui: &mut egui::Ui, tabs: &mut Tabs| {
        tabs.show(ui, |ui| {
            egui::CentralPanel::default().show(ui, |ui| ui.label("écran de montage"));
            None
        });
    };
    let harness = Harness::builder()
        .with_size(vec2(SCREEN[0], SCREEN[1]))
        .renderer(painter.clone())
        .build_ui_state(show, tabs);
    svarog_review::apply(&harness.ctx, SystemFont::detect()?);
    Ok(harness)
}

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_accounts_settings_are_written_as_a_picture() -> Result<(), Box<dyn StdError>> {
    let runtime = Bounded::new()?;
    let painter = Painter::default();
    let mut harness = shown(&runtime, &painter)?;
    harness.step();
    // La relève d'abord : la carte dit alors « Relié ».
    harness.get_by_label("Diffusion").click();
    settle(&mut harness);
    if let Some(node) = harness.query_all_by_label("Réglages").next() {
        node.click();
    }
    settle(&mut harness);
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    painter.paint(&harness).save(&root.join(PICTURE))
}

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_network_connections_are_written_as_a_picture() -> Result<(), Box<dyn StdError>> {
    let runtime = Bounded::new()?;
    let painter = Painter::default();
    let mut harness = shown(&runtime, &painter)?;
    harness.step();
    harness.get_by_label("Diffusion").click();
    settle(&mut harness);
    harness.get_by_label("Connexions").click();
    settle(&mut harness);
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    painter.paint(&harness).save(&root.join(CONNECTIONS))
}
