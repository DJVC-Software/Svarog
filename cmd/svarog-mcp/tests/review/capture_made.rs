//! Les images de la carte « Généré par … » (SV-513) : l'exemple Graphes
//! copié dans le dossier des données du serveur et activé, une courbe
//! générée par le vrai serveur et posée sur une piste au-dessus des plans ;
//! la carte du clip, prête, puis pendant la génération que l'unité tapée
//! relance ; et le menu « Nouveau média généré… ». Ce que `just capture`
//! écrit dans `target/captures/media-genere.png`,
//! `media-genere-en-cours.png` et `media-genere-menu.png`.

use std::error::Error as StdError;
use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use egui::vec2;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use serde_json::json;
use svarog_review::{SystemFont, Trust, scan};

use super::author::Author;
use super::capture_added::{extended, typed};
use super::capture_transform::{choose_clip, shots};
use super::montage::{track, written};
use super::paint::Painter;
use super::patience::{answered, patiently};
use super::shown::Shown;
use super::{Bounded, Site, montage};

const READY: &str = "../../target/captures/media-genere.png";
const RUNNING: &str = "../../target/captures/media-genere-en-cours.png";
const MENU: &str = "../../target/captures/media-genere-menu.png";

/// Au-delà, la première génération de la courbe a échoué en silence.
const GENERATION: Duration = Duration::from_secs(120);

/// Le dossier des données de `site`, l'exemple Graphes posé et activé.
fn data(site: &Site) -> Result<PathBuf, Box<dyn StdError>> {
    let data = site.dir.join("donnees");
    let graphes = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/extensions/graphes");
    let into = data.join("extensions").join("graphes");
    fs::create_dir_all(&into)?;
    for file in ["extension.toml", "README.md", "main.py", "charts.py"] {
        fs::copy(graphes.join(file), into.join(file))?;
    }
    let mut trust = Trust::default();
    for found in scan(&data.join("extensions")) {
        trust.set(&found, true);
    }
    fs::write(data.join("extensions.json"), trust.write()?)?;
    Ok(data)
}

/// La courbe posée, générée, puis placée de 0 à 6 s sur une piste
/// « Graphes » au-dessus de V1. Vingt secondes de recette : la génération
/// que la capture relance dure assez pour se voir en cours.
fn curve(site: &Site) -> Result<(), Box<dyn StdError>> {
    let mut author = Author::start(site, "courbe.log")?;
    author.call(
        "project_open",
        &json!({ "path": written(&site.project())? }),
    )?;
    let recipe = json!({ "extension": "graphes", "generator": "courbe", "duration": "20" });
    let posed = author.call("media_import", &json!({ "recipe": recipe }))?;
    let media = posed["media_id"].clone();
    let deadline = Instant::now() + GENERATION;
    loop {
        let info = author.call("media_info", &json!({ "media_id": media }))?;
        match info["generated"]["state"].as_str() {
            Some("ready") => break,
            Some("failed") => return Err(format!("courbe : {}", info["generated"]).into()),
            _ if Instant::now() > deadline => return Err("courbe jamais prête".into()),
            _ => thread::sleep(Duration::from_millis(250)),
        }
    }
    let graphs = track(&mut author, "video", "Graphes")?;
    let source = json!({ "media_id": media, "start": "0/1", "duration": "6/1" });
    let placed = json!({ "op": "insert", "track_id": graphs, "at": "0/1", "source": source });
    author.call("timeline_edit", &placed)?;
    author.call("project_save", &json!({}))?;
    author.call("project_close", &json!({}))?;
    author.finish()
}

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_generated_media_card_is_written_as_pictures() -> Result<(), Box<dyn StdError>> {
    let site = Site::new("capture-media-genere")?;
    if !montage::write(&site, "capture-media-genere")? {
        return Ok(());
    }
    let data = data(&site)?;
    curve(&site)?;
    let (runtime, painter) = (Bounded::new()?, Painter::default());
    let builder = Harness::builder()
        .with_size(vec2(1600.0, 1000.0))
        .renderer(painter.clone());
    let mut shown = Shown::built(&site, site.server(), &runtime, builder)?;
    svarog_review::apply(&shown.harness.ctx, SystemFont::detect()?);
    extended(&mut shown, &runtime, &data)?;
    shown.until_shown("Médias")?;
    patiently(&mut shown, |shown| shots(shown) > 0)?;
    choose_clip(&mut shown, "Courbe animée")?;
    patiently(&mut shown, |shown| shown.shows("Généré par Graphes animés"))?;
    answered(&mut shown)?;
    shown.harness.run_steps(4);
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    painter.paint(&shown.harness).save(&root.join(READY))?;
    typed(&mut shown, "Unité", "k€")?;
    // La part faite et l'estimation, et non la barre vide du départ.
    let running = |shown: &Shown| {
        let left = shown.harness.query_all_by_label_contains("s restantes");
        left.count() > 0
    };
    patiently(&mut shown, running)?;
    shown.harness.run_steps(2);
    painter.paint(&shown.harness).save(&root.join(RUNNING))?;
    menu(&mut shown)?;
    painter.paint(&shown.harness).save(&root.join(MENU))?;
    Ok(())
}

/// Fichier ouvert, « Nouveau média généré… » survolé : ses générateurs.
fn menu(shown: &mut Shown) -> Result<(), Box<dyn StdError>> {
    shown.harness.get_by_label("Fichier").click();
    shown.harness.run_steps(2);
    let entry = shown
        .harness
        .query_by_label_contains("Nouveau média généré…");
    entry.ok_or("« Nouveau média généré… » absent")?.hover();
    shown.harness.run_steps(4);
    patiently(shown, |shown| shown.shows("Barres qui montent"))?;
    shown.harness.run_steps(2);
    Ok(())
}
