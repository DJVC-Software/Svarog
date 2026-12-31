//! Les fenêtres détachées (SV-456) sur le projet de test : la fenêtre
//! principale allégée du moniteur et de l'inspecteur, et le moniteur dans
//! sa fenêtre. Ce que `just capture` écrit dans `target/captures/`.
//!
//! **`egui_kittest` n'ouvre qu'une fenêtre** : egui y dessine chaque
//! fenêtre détachée flottante dans la principale, par le même code que
//! dans sa fenêtre native, sous une barre de titre d'egui à la place de
//! celle du bureau. Sur la première image, les deux fenêtres parties sont
//! réduites dans le coin bas droit ; sur la seconde, le moniteur occupe
//! tout le harnais, comme il occuperait un second écran.
//!
//! Puis, à 1600 et à 1280 de large (SV-467) : le moniteur seul détaché,
//! la timeline en pleine hauteur ; et l'inspecteur masqué.

use std::error::Error as StdError;
use std::path::Path;
use std::time::Duration;

use egui::vec2;
use egui_kittest::Harness;
use svarog_review::{Phase, SystemFont, Tabs, TabsConfig, Window};

use super::capture_tabs::pages;
use super::paint::Painter;
use super::shown::Shown;
use super::{Bounded, Site, montage};

/// La fenêtre principale capturée, en points.
const SCREEN: [f32; 2] = [1600.0, 900.0];
/// Le moniteur dans sa fenêtre, en points.
const MONITOR: [f32; 2] = [1120.0, 720.0];
/// La principale, le moniteur et l'inspecteur partis.
const MAIN: &str = "../../target/captures/fenetres-principale.png";
/// Le moniteur dans sa fenêtre.
const DETACHED: &str = "../../target/captures/fenetre-moniteur.png";
/// La principale à 1280 de large.
const SMALL: [f32; 2] = [1280.0, 720.0];
/// Le moniteur seul détaché, réduit dans le coin, à chaque largeur.
const ALONE: [(&str, [f32; 2], &[u8]); 2] = [
    (
        "../../target/captures/moniteur-detache.png",
        SCREEN,
        br#"{"order":[],"windows":[{"pane":"monitor","at":[1180,600],"size":[400,220]}]}"#,
    ),
    (
        "../../target/captures/moniteur-detache-1280.png",
        SMALL,
        br#"{"order":[],"windows":[{"pane":"monitor","at":[900,470],"size":[360,200]}]}"#,
    ),
];
/// L'inspecteur masqué, à chaque largeur.
const MASKED: [(&str, [f32; 2]); 2] = [
    ("../../target/captures/inspecteur-masque.png", SCREEN),
    ("../../target/captures/inspecteur-masque-1280.png", SMALL),
];

/// Ce que l'image du moniteur peut mettre à venir sur un poste chargé.
const PATIENCE: Duration = Duration::from_secs(90);

type Shell = (Tabs, Window);

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_detached_windows_are_written_as_pictures() -> Result<(), Box<dyn StdError>> {
    let main = br#"{"order":[],"windows":[
        {"pane":"monitor","at":[1180,560],"size":[400,240]},
        {"pane":"inspector","at":[860,600],"size":[300,200]}]}"#;
    capture("capture-fenetres", main, SCREEN, MAIN)?;
    let alone = br#"{"order":[],"windows":[{"pane":"monitor","at":[0,0],"size":[1104,676]}]}"#;
    capture("capture-fenetre-moniteur", alone, MONITOR, DETACHED)?;
    for (rank, (picture, extent, layout)) in ALONE.into_iter().enumerate() {
        capture(
            &format!("capture-moniteur-detache-{rank}"),
            layout,
            extent,
            picture,
        )?;
    }
    let masked = br#"{"order":[],"windows":[],"masked":["inspector"]}"#;
    for (rank, (picture, extent)) in MASKED.into_iter().enumerate() {
        capture(
            &format!("capture-inspecteur-masque-{rank}"),
            masked,
            extent,
            picture,
        )?;
    }
    Ok(())
}

/// La fenêtre de montage du projet de test, les onglets autour réglés par
/// `layout`, dans un harnais de `extent` ; son image écrite en `picture`.
fn capture(
    test: &str,
    layout: &[u8],
    extent: [f32; 2],
    picture: &str,
) -> Result<(), Box<dyn StdError>> {
    let site = Site::new(test)?;
    if !montage::write(&site, test)? {
        return Ok(());
    }
    let runtime = Bounded::new()?;
    let mut shown = Shown::built(&site, site.server(), &runtime, Harness::builder())?;
    // Avant sa première image : aucune texture n'est encore à ce harnais.
    let window = shown.harness.state_mut().take().ok_or("fenêtre absente")?;
    let tabs = Tabs::new(TabsConfig::read(layout), pages(&runtime)?);
    let painter = Painter::default();
    let mut harness = Harness::builder()
        .with_size(vec2(extent[0], extent[1]))
        .renderer(painter.clone())
        .build_ui_state(show, (tabs, window));
    svarog_review::apply(&harness.ctx, SystemFont::detect()?);
    while !monitored(&harness) {
        shown
            .rings
            .recv_timeout(PATIENCE)
            .map_err(|_| "image du moniteur jamais venue")?;
        harness.step();
    }
    harness.run_steps(4);
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(picture);
    painter.paint(&harness).save(&path)
}

/// Une image : les onglets, et la fenêtre de montage dans leur page.
fn show(ui: &mut egui::Ui, (tabs, window): &mut Shell) {
    tabs.show(ui, |ui| {
        window.ui(ui);
        window.take_published()
    });
}

/// Vrai si le moniteur a son image.
fn monitored(harness: &Harness<'_, Shell>) -> bool {
    let Phase::Attached(desk) = harness.state().1.review().phase() else {
        return false;
    };
    desk.monitor().shot().is_some()
}
