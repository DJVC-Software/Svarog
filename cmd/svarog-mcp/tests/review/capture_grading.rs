//! L'image de la carte « Effets d'extension » réglée par le paquet
//! Étalonnage (SV-540) : le paquet copié dans le dossier des données du
//! serveur et activé, plan1 choisi, les roues de couleur et le look
//! Teal & orange ajoutés depuis l'inspecteur, la force des hautes
//! lumières et des ombres tapée, la carte Stabilisation repliée ; chaque geste écrit par le vrai serveur,
//! puis le moniteur qui rend le plan ainsi étalonné. Ce que
//! `just capture` écrit dans `target/captures/etalonnage.png` et
//! `etalonnage-1280.png`.

use std::error::Error as StdError;
use std::fs;
use std::path::{Path, PathBuf};

use egui::{Id, vec2};
use egui_kittest::Harness;
use svarog_review::{SystemFont, Trust, scan};

use super::capture_added::{add, extended, typed, unrolled};
use super::capture_transform::{choose_clip, shots};
use super::paint::Painter;
use super::patience::{answered, patiently};
use super::shown::Shown;
use super::{Bounded, Site, montage};

const LARGE: &str = "../../target/captures/etalonnage.png";
const SMALL: &str = "../../target/captures/etalonnage-1280.png";

/// Le dossier des données de `site`, le paquet Étalonnage posé et activé.
fn data(site: &Site) -> Result<PathBuf, Box<dyn StdError>> {
    let data = site.dir.join("donnees");
    let package =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/extensions/etalonnage");
    let into = data.join("extensions").join("etalonnage");
    fs::create_dir_all(&into)?;
    for file in ["extension.toml", "README.md"] {
        fs::copy(package.join(file), into.join(file))?;
    }
    let mut trust = Trust::default();
    for found in scan(&data.join("extensions")) {
        trust.set(&found, true);
    }
    fs::write(data.join("extensions.json"), trust.write()?)?;
    Ok(data)
}

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_grading_card_is_written_as_pictures() -> Result<(), Box<dyn StdError>> {
    let site = Site::new("capture-etalonnage")?;
    if !montage::write(&site, "capture-etalonnage")? {
        return Ok(());
    }
    let data = data(&site)?;
    let mut server = site.server();
    server.env("SVAROG_DATA_DIR", &data);
    let (runtime, painter) = (Bounded::new()?, Painter::default());
    let builder = Harness::builder()
        .with_size(vec2(1600.0, 1000.0))
        .renderer(painter.clone());
    let mut shown = Shown::built(&site, server, &runtime, builder)?;
    svarog_review::apply(&shown.harness.ctx, SystemFont::detect()?);
    extended(&mut shown, &runtime, &data)?;
    shown.until_shown("Médias")?;
    patiently(&mut shown, |shown| shots(shown) > 0)?;
    choose_clip(&mut shown, "plan1.mp4")?;
    patiently(&mut shown, |shown| shown.shows("Effets d'extension"))?;
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    if let Err(error) = graded(&mut shown) {
        painter.paint(&shown.harness).save(&root.join(LARGE))?;
        return Err(error);
    }
    let before = shots(&shown);
    patiently(&mut shown, |shown| shots(shown) > before)?;
    answered(&mut shown)?;
    shown.harness.run_steps(4);
    painter.paint(&shown.harness).save(&root.join(LARGE))?;
    shown.harness.set_size(vec2(1280.0, 720.0));
    shown.harness.run_steps(8);
    unrolled(&mut shown);
    painter.paint(&shown.harness).save(&root.join(SMALL))?;
    Ok(())
}

/// Le look puis les roues ajoutés, la force des hautes lumières et des
/// ombres tapée ; la carte Stabilisation repliée.
fn graded(shown: &mut Shown) -> Result<(), Box<dyn StdError>> {
    shown.harness.ctx.data_mut(|memory| {
        memory.insert_temp(Id::new(("inspecteur-section", "Stabilisation")), false);
    });
    // Le look d'abord : ses deux lignes laissent « Ajouter un effet » en
    // vue, où les sept des roues le pousseraient sous le bord.
    add(shown, "Look Teal & orange · Étalonnage")?;
    add(shown, "Roues de couleur · Étalonnage")?;
    unrolled(shown);
    typed(shown, "Hautes lumières, force", "60")?;
    typed(shown, "Ombres, force", "40")
}
