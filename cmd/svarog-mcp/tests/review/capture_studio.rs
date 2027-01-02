//! L'image de la carte « Effets d'extension » avec le paquet « Studio
//! son » (SV-548) : l'exemple copié dans le dossier des données du serveur
//! et activé, la voix choisie, la réverbération, l'écho, la voix
//! d'appareil et la hauteur de voix ajoutés depuis l'inspecteur, le
//! mélange tapé ; chaque geste écrit par le vrai serveur, qui le juge
//! contre le manifeste. Ce que `just capture` écrit dans
//! `target/captures/studio-son.png` et `studio-son-1280.png`.

use std::error::Error as StdError;
use std::fs;
use std::path::{Path, PathBuf};

use egui::{Id, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use svarog_review::{SystemFont, Trust, scan};

use super::capture_added::{add, extended, typed, unrolled};
use super::capture_transform::{choose_clip, shots};
use super::paint::Painter;
use super::patience::{answered, patiently};
use super::shown::Shown;
use super::{Bounded, Site, montage};

const LARGE: &str = "../../target/captures/studio-son.png";
const SMALL: &str = "../../target/captures/studio-son-1280.png";

/// Le dossier des données de `site`, le paquet posé et activé.
fn data(site: &Site) -> Result<PathBuf, Box<dyn StdError>> {
    let data = site.dir.join("donnees");
    let package =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/extensions/studio-son");
    let into = data.join("extensions").join("studio-son");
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
fn the_sound_studio_card_is_written_as_pictures() -> Result<(), Box<dyn StdError>> {
    let site = Site::new("capture-studio-son")?;
    if !montage::write(&site, "capture-studio-son")? {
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
    choose_clip(&mut shown, "voix.wav")?;
    folded(&mut shown);
    patiently(&mut shown, |shown| shown.shows("Effets d'extension"))?;
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    for effect in [
        "Réverbération · Studio son",
        "Écho · Studio son",
        "Voix d'appareil · Studio son",
        // Huitième de la liste : caché sous les sept premiers avant SV-550.
        "Hauteur de voix · Studio son",
    ] {
        if let Err(error) = add(&mut shown, effect) {
            painter.paint(&shown.harness).save(&root.join(LARGE))?;
            return Err(error);
        }
    }
    typed(&mut shown, "Mélange", "70")?;
    answered(&mut shown)?;
    shown.harness.run_steps(4);
    painter.paint(&shown.harness).save(&root.join(LARGE))?;
    small(&mut shown, &painter, root)
}

/// La même carte à 1280 points, l'inspecteur défilé.
fn small(shown: &mut Shown, painter: &Painter, root: &Path) -> Result<(), Box<dyn StdError>> {
    shown.harness.set_size(vec2(1280.0, 720.0));
    shown.harness.run_steps(8);
    unrolled(shown);
    // Le pointeur qui a fait défiler reste sinon sur un curseur, qui
    // montrerait la valeur survolée.
    if let Some(title) = shown.harness.query_by_label("Inspecteur") {
        title.hover();
    }
    shown.harness.run_steps(4);
    painter.paint(&shown.harness).save(&root.join(SMALL))?;
    Ok(())
}

/// La carte Stabilisation repliée aussi, pour que celle des effets
/// d'extension se voie sans défiler à 1600 points.
fn folded(shown: &mut Shown) {
    shown.harness.ctx.data_mut(|memory| {
        memory.insert_temp(Id::new(("inspecteur-section", "Stabilisation")), false);
    });
    shown.harness.run_steps(2);
}
