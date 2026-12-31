//! L'image de la fenêtre sur un montage à trois pistes vidéo (SV-401) : le
//! projet de test, puis, posés par le serveur comme l'agent les pose,
//! plan2 réduit dans un coin sur « V2 » — une image dans l'image — et un
//! logo png sur « V3 ». Le moniteur montre la composition que le serveur
//! rend. Ce que `just capture` écrit dans `target/captures/pistes.png`.

use std::error::Error as StdError;
use std::path::Path;
use std::process::Command;

use egui::vec2;
use egui_kittest::Harness;
use serde_json::{Value, json};
use svarog_review::{Phase, SystemFont};

use super::author::Author;
use super::paint::Painter;
use super::patience::{answered, patiently};
use super::shown::Shown;
use super::{Bounded, Site, montage};

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_stacked_video_tracks_are_written_as_a_picture() -> Result<(), Box<dyn StdError>> {
    let site = Site::new("capture-pistes")?;
    if !montage::write(&site, "capture-pistes")? {
        return Ok(());
    }
    stack(&site)?;
    let runtime = Bounded::new()?;
    let painter = Painter::default();
    let builder = Harness::builder()
        .with_size(vec2(1600.0, 900.0))
        .renderer(painter.clone());
    let mut shown = Shown::built(&site, site.server(), &runtime, builder)?;
    svarog_review::apply(&shown.harness.ctx, SystemFont::detect()?);
    shown.until_shown("Médias")?;
    patiently(&mut shown, |shown| shots(shown) > 0)?;
    answered(&mut shown)?;
    for _ in 0..3 {
        shown.harness.step();
    }
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/captures/pistes.png");
    painter.paint(&shown.harness).save(&path)
}

/// Le projet fermé de `site` rouvert : plan2 réduit sur V2, un logo sur
/// V3, chacun de 0 à 3 s ; puis enregistré et fermé.
fn stack(site: &Site) -> Result<(), Box<dyn StdError>> {
    let logo = site.root.join("logo.png");
    let status = Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "mandelbrot=size=320x180",
        ])
        .args(["-frames:v", "1"])
        .arg(&logo)
        .status()?;
    if !status.success() {
        return Err("le logo ne s'écrit pas".into());
    }
    let mut author = Author::start(site, "pistes.log")?;
    let project = site.project();
    let path = project.to_str().ok_or("chemin hors UTF-8")?;
    author.call("project_open", &json!({ "path": path }))?;
    let small = json!({ "scale": 40, "x": 520, "y": 260 });
    laid(&mut author, (site, "plan2.mp4"), ("V2", "1/2"), &small)?;
    let corner = json!({ "scale": 20, "x": -720, "y": -400 });
    laid(&mut author, (site, "logo.png"), ("V3", "0/1"), &corner)?;
    author.call("project_save", &json!({}))?;
    author.call("project_close", &json!({}))?;
    author.finish()
}

/// Une piste vidéo neuve `on.0`, le média `of.1` importé et posé de 0 à
/// 3 s, sa source commençant en `on.1`, puis transformé par `transform`.
fn laid(
    author: &mut Author,
    of: (&Site, &str),
    on: (&str, &str),
    transform: &Value,
) -> Result<(), Box<dyn StdError>> {
    let track = json!({ "op": "add_track", "kind": "video", "name": on.0 });
    let track = author.call("timeline_edit", &track)?["created_track_ids"][0].clone();
    let file = of.0.root.join(of.1);
    let file = file.to_str().ok_or("chemin hors UTF-8")?;
    let media = author.call("media_import", &json!({ "path": file }))?["media_id"].clone();
    let source = json!({ "media_id": media, "start": on.1, "duration": "3/1" });
    let insert = json!({ "op": "insert", "track_id": track, "at": "0/1", "source": source });
    let clip = author.call("timeline_edit", &insert)?["created_clip_ids"][0].clone();
    let set = json!({ "op": "set_clip", "clip_id": clip, "transform": transform });
    author.call("timeline_edit", &set).map(drop)
}

/// Les images que le moniteur de la fenêtre a reçues.
fn shots(shown: &Shown) -> u64 {
    let Some(window) = shown.harness.state().as_ref() else {
        return 0;
    };
    let Phase::Attached(desk) = window.review().phase() else {
        return 0;
    };
    desk.monitor().shot().map_or(0, |(_, rank)| rank)
}
