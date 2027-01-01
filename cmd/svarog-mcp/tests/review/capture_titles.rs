//! L'image de la carte « Généré par Titres animés » (SV-535) : le paquet
//! Titres copié dans le dossier des données du serveur et activé, un
//! bandeau bas généré par le vrai serveur et posé sur une piste au-dessus
//! des plans, puis choisi, la tête de lecture à 2 s. Ce que `just capture` écrit dans
//! `target/captures/titres-carte.png`.

use std::error::Error as StdError;
use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use egui::vec2;
use egui_kittest::Harness;
use serde_json::json;
use svarog_review::{SystemFont, Trust, scan};
use svarog_timeline::Timecode;

use super::author::Author;
use super::capture_added::extended;
use super::capture_keys::{lead, shot_at};
use super::capture_transform::{choose_clip, shots};
use super::montage::{track, written};
use super::paint::Painter;
use super::patience::{answered, patiently};
use super::shown::Shown;
use super::{Bounded, Site, montage};

const CARD: &str = "../../target/captures/titres-carte.png";

/// Au-delà, la génération du bandeau a échoué en silence.
const GENERATION: Duration = Duration::from_secs(120);

/// Le dossier des données de `site`, le paquet Titres posé et activé.
fn data(site: &Site) -> Result<PathBuf, Box<dyn StdError>> {
    let data = site.dir.join("donnees");
    let titles = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/extensions/titres");
    let into = data.join("extensions").join("titres");
    fs::create_dir_all(&into)?;
    for entry in fs::read_dir(&titles)? {
        let path = entry?.path();
        if path.is_file() {
            fs::copy(
                &path,
                into.join(path.file_name().ok_or("fichier sans nom")?),
            )?;
        }
    }
    let mut trust = Trust::default();
    for found in scan(&data.join("extensions")) {
        trust.set(&found, true);
    }
    fs::write(data.join("extensions.json"), trust.write()?)?;
    Ok(data)
}

/// Le bandeau posé, généré, puis placé de 0 à 5 s sur une piste
/// « Titres » au-dessus de V1.
fn banner(site: &Site) -> Result<(), Box<dyn StdError>> {
    let mut author = Author::start(site, "bandeau.log")?;
    author.call(
        "project_open",
        &json!({ "path": written(&site.project())? }),
    )?;
    let recipe = json!({ "extension": "titres", "generator": "bandeau" });
    let posed = author.call("media_import", &json!({ "recipe": recipe }))?;
    let media = posed["media_id"].clone();
    let deadline = Instant::now() + GENERATION;
    loop {
        let info = author.call("media_info", &json!({ "media_id": media }))?;
        match info["generated"]["state"].as_str() {
            Some("ready") => break,
            Some("failed") => return Err(format!("bandeau : {}", info["generated"]).into()),
            _ if Instant::now() > deadline => return Err("bandeau jamais prêt".into()),
            _ => thread::sleep(Duration::from_millis(250)),
        }
    }
    let titles = track(&mut author, "video", "Titres")?;
    let source = json!({ "media_id": media, "start": "0/1", "duration": "5/1" });
    let placed = json!({ "op": "insert", "track_id": titles, "at": "0/1", "source": source });
    author.call("timeline_edit", &placed)?;
    author.call("project_save", &json!({}))?;
    author.call("project_close", &json!({}))?;
    author.finish()
}

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_titles_card_is_written_as_a_picture() -> Result<(), Box<dyn StdError>> {
    let site = Site::new("capture-titres")?;
    if !montage::write(&site, "capture-titres")? {
        return Ok(());
    }
    let data = data(&site)?;
    banner(&site)?;
    let (runtime, painter) = (Bounded::new()?, Painter::default());
    let builder = Harness::builder()
        .with_size(vec2(1600.0, 1000.0))
        .renderer(painter.clone());
    let mut shown = Shown::built(&site, site.server(), &runtime, builder)?;
    svarog_review::apply(&shown.harness.ctx, SystemFont::detect()?);
    extended(&mut shown, &runtime, &data)?;
    shown.until_shown("Médias")?;
    patiently(&mut shown, |shown| shots(shown) > 0)?;
    choose_clip(&mut shown, "Bandeau bas")?;
    patiently(&mut shown, |shown| shown.shows("Généré par Titres animés"))?;
    // À 2 s, le bandeau est entré : le moniteur le montre sur le plan.
    lead(&mut shown, 2)?;
    let two = Timecode::new(2, 1)?;
    patiently(&mut shown, |shown| shot_at(shown) == Some(two))?;
    answered(&mut shown)?;
    shown.harness.run_steps(4);
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    painter.paint(&shown.harness).save(&root.join(CARD))?;
    Ok(())
}
