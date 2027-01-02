//! Les images des transitions d'un paquet (SV-552) : le vrai paquet
//! Transitions+ du dépôt posé dans le dossier des données du serveur et
//! activé, l'onglet Transitions ouvert sur son intertitre, « Diagonale
//! haut gauche » lâchée sur la coupe de 3 s et choisie à l'inspecteur ;
//! puis sa liste « Forme » ouverte sur le paquet ; en grande fenêtre et
//! en 1280 × 720. Ce que `just capture` écrit dans
//! `target/captures/transitions-paquet.png`, `transitions-paquet-liste.png`
//! et `transitions-paquet-1280.png`.
//!
//! Le serveur est le vrai : il lit le paquet au démarrage, accepte la
//! pose, et `timeline_inspect` rend la référence que l'inspecteur nomme.

use std::error::Error as StdError;
use std::fs;
use std::path::{Path, PathBuf};

use egui::accesskit::Role;
use egui::vec2;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use svarog_review::{SystemFont, Trust, scan};

use super::capture_added::extended;
use super::hand::{answered, release};
use super::paint::Painter;
use super::patience::{busy, patiently};
use super::shown::Shown;
use super::{Bounded, Site, montage};

const LARGE: &str = "../../target/captures/transitions-paquet.png";
const LISTED: &str = "../../target/captures/transitions-paquet-liste.png";
const SMALL: &str = "../../target/captures/transitions-paquet-1280.png";

/// La coupe de 3 s de V1, telle que sa prise se nomme.
const CUT: &str = "Coupe de V1 à 00:00:03.000";
/// La transition posée.
const DIAGONAL: &str = "Diagonale haut gauche";

/// Le dossier des données de `site`, Transitions+ posé et activé.
fn data(site: &Site) -> Result<PathBuf, Box<dyn StdError>> {
    let data = site.dir.join("donnees");
    let package = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/extensions/transitions-plus/extension.toml");
    let folder = data.join("extensions").join("transitions-plus");
    fs::create_dir_all(&folder)?;
    fs::copy(package, folder.join("extension.toml"))?;
    let mut trust = Trust::default();
    for found in scan(&data.join("extensions")) {
        trust.set(&found, true);
    }
    fs::write(data.join("extensions.json"), trust.write()?)?;
    Ok(data)
}

/// La vignette `name` amenée dans la vue, puis lâchée sur la coupe.
fn dropped(shown: &mut Shown, name: &str) -> Result<(), Box<dyn StdError>> {
    let tile = |shown: &Shown| {
        shown
            .harness
            .get_by_role_and_label(Role::Button, name)
            .rect()
            .center()
    };
    shown
        .harness
        .get_by_role_and_label(Role::Button, name)
        .scroll_to_me();
    shown.harness.run_steps(20);
    let (from, cut) = (tile(shown), shown.harness.get_by_label(CUT).rect().center());
    shown.harness.hover_at(from);
    shown.harness.drag_at(from);
    shown.harness.hover_at(cut);
    shown.harness.step();
    release(shown, cut);
    answered(shown)?;
    patiently(shown, |shown| !busy(shown))
}

/// La coupe choisie : l'inspecteur la nomme par le titre du paquet.
fn picked(shown: &mut Shown) -> Result<(), Box<dyn StdError>> {
    shown.harness.get_by_label(CUT).click();
    shown.harness.step();
    patiently(shown, |shown| shown.shows("Retirer la transition"))?;
    // La vignette, et le titre de l'inspecteur : le serveur a gardé la
    // référence, que la fenêtre a relue.
    if shown.harness.query_all_by_label(DIAGONAL).count() < 2 {
        return Err("l'inspecteur ne nomme pas la transition du paquet".into());
    }
    Ok(())
}

/// La liste « Forme » ouverte, la transition posée survolée.
fn listed(shown: &mut Shown) {
    shown
        .harness
        .get_by_role_and_label(Role::ComboBox, "Forme")
        .click();
    shown.harness.run_steps(4);
    let entry = format!("{DIAGONAL} · Transitions+");
    shown.harness.get_by_label(&entry).scroll_to_me();
    shown.harness.run_steps(8);
    shown.harness.get_by_label(&entry).hover();
    shown.harness.run_steps(4);
}

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_transition_package_is_written_as_pictures() -> Result<(), Box<dyn StdError>> {
    let site = Site::new("capture-transitions-paquet")?;
    if !montage::write(&site, "capture-transitions-paquet")? {
        return Ok(());
    }
    let data = data(&site)?;
    let mut server = site.server();
    server.env("SVAROG_DATA_DIR", &data);
    let (runtime, painter) = (Bounded::new()?, Painter::default());
    let builder = Harness::builder()
        .with_size(vec2(1600.0, 900.0))
        .renderer(painter.clone());
    let mut shown = Shown::built(&site, server, &runtime, builder)?;
    svarog_review::apply(&shown.harness.ctx, SystemFont::detect()?);
    extended(&mut shown, &runtime, &data)?;
    shown.until_shown("Médias")?;
    patiently(&mut shown, |shown| shown.shows(CUT))?;
    shown
        .harness
        .get_by_role_and_label(Role::Button, "Transitions")
        .click();
    shown.harness.step();
    dropped(&mut shown, DIAGONAL)?;
    picked(&mut shown)?;
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    painter.paint(&shown.harness).save(&root.join(LARGE))?;
    listed(&mut shown);
    painter.paint(&shown.harness).save(&root.join(LISTED))?;
    shown.harness.key_press(egui::Key::Escape);
    shown.harness.set_size(vec2(1280.0, 720.0));
    shown.harness.run_steps(8);
    painter.paint(&shown.harness).save(&root.join(SMALL))?;
    Ok(())
}
