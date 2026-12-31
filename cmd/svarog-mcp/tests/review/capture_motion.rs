//! Les mouvements de caméra (SV-431) en images : plan1 du projet de test
//! reçoit deux punchs, un tremblement et une pulsation par `set_clip`,
//! puis la fenêtre montre sa carte « Mouvement » et les marques sur son
//! pavé (`target/captures/mouvement.png`) ; enfin le montage est exporté
//! par `render_start`, et ffmpeg en tire la trame au pic du premier punch,
//! posée à côté de celle d'avant (`target/captures/punch-export.png`).

use std::error::Error as StdError;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

use egui::vec2;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use serde_json::{Value, json};
use svarog_review::SystemFont;

use super::author::Author;
use super::capture_transform::{choose_clip, shots};
use super::montage::written;
use super::paint::Painter;
use super::patience::{answered, patiently};
use super::shown::Shown;
use super::{Bounded, Site, montage};

/// L'instant du premier punch, sur la piste.
const PEAK: &str = "1/2";

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_camera_moves_are_written_as_pictures() -> Result<(), Box<dyn StdError>> {
    let site = Site::new("capture-mouvement")?;
    if !montage::write(&site, "capture-mouvement")? {
        return Ok(());
    }
    let export = moved(&site)?;
    let captures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/captures");
    peak(&export, &captures.join("punch-export.png"))?;
    let runtime = Bounded::new()?;
    let painter = Painter::default();
    let builder = Harness::builder()
        .with_size(vec2(1600.0, 1500.0))
        .renderer(painter.clone());
    let mut shown = Shown::built(&site, site.server(), &runtime, builder)?;
    svarog_review::apply(&shown.harness.ctx, SystemFont::detect()?);
    shown.until_shown("Médias")?;
    patiently(&mut shown, |shown| shots(shown) > 0)?;
    choose_clip(&mut shown, "plan1.mp4")?;
    patiently(&mut shown, |shown| shown.shows("Mouvement"))?;
    if let Some(card) = shown.harness.query_all_by_label("Mouvement").last() {
        card.scroll_to_me();
    }
    answered(&mut shown)?;
    shown.harness.run_steps(20);
    painter
        .paint(&shown.harness)
        .save(&captures.join("mouvement.png"))
}

/// Les mouvements posés sur plan1, le projet sauvé, puis son export ;
/// le chemin du fichier rendu.
fn moved(site: &Site) -> Result<PathBuf, Box<dyn StdError>> {
    let mut author = Author::start(site, "mouvement.log")?;
    author.call(
        "project_open",
        &json!({ "path": written(&site.project())? }),
    )?;
    let read = author.call("timeline_inspect", &json!({}))?;
    let first = read["clips"]
        .as_array()
        .and_then(|clips| clips.iter().find(|clip| clip["position"] == json!("0/1")))
        .ok_or("plan1 absent")?;
    let motion = json!({
        "punch": [{ "at": PEAK }, { "at": "2", "strength": 20 }],
        "shake": [{ "at": "1.25", "duration": "0.5", "strength": 60 }],
        "pulse": { "at": ["0", "1", "1.5", "2.5"], "strength": 4 },
    });
    let set = json!({ "op": "set_clip", "clip_id": first["id"], "motion": motion });
    author.call("timeline_edit", &set)?;
    author.call("project_save", &json!({}))?;
    let output = site.root.join("export.mp4");
    let started = author.call(
        "render_start",
        &json!({ "output": output.to_string_lossy(), "preset": "youtube_1080p" }),
    )?;
    done(&mut author, &started["render_id"])?;
    author.call("project_close", &json!({}))?;
    author.finish()?;
    Ok(output)
}

/// Attend la fin du rendu `id`, deux minutes au plus.
fn done(author: &mut Author, id: &Value) -> Result<(), Box<dyn StdError>> {
    let deadline = Instant::now() + Duration::from_secs(120);
    loop {
        let read = author.call("render_status", &json!({ "render_id": id }))?;
        let status = &read["renders"][0]["status"];
        if status == "done" {
            return Ok(());
        }
        if status == "failed" || Instant::now() >= deadline {
            return Err(format!("rendu non fini : {read}").into());
        }
        thread::sleep(Duration::from_millis(250));
    }
}

/// La trame d'avant le punch et celle de son pic, côte à côte, réduites
/// de moitié, tirées de `export` par ffmpeg dans `picture`.
fn peak(export: &Path, picture: &Path) -> Result<(), Box<dyn StdError>> {
    // À 24 i/s, 0,5 s est la trame 12 ; la 11 est la dernière d'avant.
    let filters = "[0:v]select='eq(n\\,11)+eq(n\\,12)',scale=960:-2,tile=2x1";
    let status = Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-i"])
        .arg(export)
        .args(["-filter_complex", filters, "-frames:v", "1"])
        .arg(picture)
        .status()?;
    if !status.success() {
        return Err(format!("ffmpeg n'a pas tiré la trame : {status}").into());
    }
    Ok(())
}
