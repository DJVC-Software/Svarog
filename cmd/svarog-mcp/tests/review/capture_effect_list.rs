//! L'image de la liste « Ajouter un effet » ouverte (SV-550) : les quatre
//! paquets d'effets du dépôt (Étalonnage, Rétro, Studio son, Voix nette)
//! copiés dans le dossier des données du serveur et activés, plan1
//! choisi, ses vingt-quatre effets rangés sous leur paquet. Ce que
//! `just capture` écrit dans `target/captures/liste-effets.png`, et
//! `liste-effets-1280.png` où la liste ne tient pas et défile.

use std::error::Error as StdError;
use std::fs;
use std::path::{Path, PathBuf};

use egui::vec2;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use svarog_review::{SystemFont, Trust, scan};

use super::capture_added::{extended, unrolled};
use super::capture_transform::{choose_clip, shots};
use super::paint::Painter;
use super::patience::{answered, patiently};
use super::shown::Shown;
use super::{Bounded, Site, montage};

const LARGE: &str = "../../target/captures/liste-effets.png";
const SMALL: &str = "../../target/captures/liste-effets-1280.png";

/// Les paquets d'effets du dépôt, par dossier.
const PACKAGES: [&str; 4] = ["etalonnage", "retro", "studio-son", "voix-nette"];

/// Le dossier `from` copié dans `into`, ses sous-dossiers aussi (les
/// modèles de Voix nette).
fn copied(from: &Path, into: &Path) -> Result<(), Box<dyn StdError>> {
    fs::create_dir_all(into)?;
    for entry in fs::read_dir(from)? {
        let path = entry?.path();
        let target = into.join(path.file_name().ok_or("un nom vide")?);
        if path.is_dir() {
            copied(&path, &target)?;
        } else {
            fs::copy(&path, &target)?;
        }
    }
    Ok(())
}

/// Le dossier des données de `site`, les quatre paquets posés et activés.
fn data(site: &Site) -> Result<PathBuf, Box<dyn StdError>> {
    let data = site.dir.join("donnees");
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/extensions");
    for package in PACKAGES {
        copied(
            &examples.join(package),
            &data.join("extensions").join(package),
        )?;
    }
    let mut trust = Trust::default();
    for found in scan(&data.join("extensions")) {
        trust.set(&found, true);
    }
    fs::write(data.join("extensions.json"), trust.write()?)?;
    Ok(data)
}

/// La liste « Ajouter un effet » ouverte, le pointeur sur son premier
/// choix pour que la barre pleine se voie.
fn opened(shown: &mut Shown) -> Result<(), Box<dyn StdError>> {
    answered(shown)?;
    shown.harness.get_by_label("Ajouter un effet").click();
    shown.harness.run_steps(4);
    let first = shown
        .harness
        .query_by_label("Roues de couleur · Étalonnage");
    first.ok_or("la liste ne s'ouvre pas")?.hover();
    shown.harness.run_steps(4);
    Ok(())
}

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_effect_list_is_written_as_pictures() -> Result<(), Box<dyn StdError>> {
    let site = Site::new("capture-liste-effets")?;
    if !montage::write(&site, "capture-liste-effets")? {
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
    opened(&mut shown)?;
    painter.paint(&shown.harness).save(&root.join(LARGE))?;
    shown.harness.key_press(egui::Key::Escape);
    shown.harness.set_size(vec2(1280.0, 720.0));
    shown.harness.run_steps(8);
    unrolled(&mut shown);
    opened(&mut shown)?;
    painter.paint(&shown.harness).save(&root.join(SMALL))?;
    Ok(())
}
