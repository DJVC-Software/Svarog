//! Une réplique levée au-dessus d'un sujet (SV-486) : un suivi simulé
//! pose le cadre d'un visage sur le bas du premier plan, `fix` lève
//! « Bienvenue. » au-dessus, et un calque coloré montre où est le cadre ;
//! la fenêtre lit le montage, la réplique choisie, sa ligne « Hauteur »
//! dans l'inspecteur. Ce que `just capture` écrit dans
//! `target/captures/sujet.png`.

use std::error::Error as StdError;
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use egui::{Key, vec2};
use egui_kittest::Harness;
use serde_json::{Value, json};
use svarog_render::FontIndex;
use svarog_review::SystemFont;
use svarog_timeline::Timecode;

use super::author::Author;
use super::paint::Painter;
use super::shared_subtitles::{attach_burnt, read_and_choose};
use super::shown::Shown;
use super::{Bounded, Site, montage};

/// Ce qu'un rendu du projet de test attend au plus.
const RENDERING: Duration = Duration::from_secs(180);

/// Où `just capture` dépose l'image.
const PICTURE: &str = "../../target/captures/sujet.png";

/// Le cadre du visage, en pour cent de l'image, sur tout le premier plan.
const FACE: (f64, f64, f64, f64) = (30.0, 58.0, 40.0, 36.0);

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_lifted_subtitle_is_written_as_a_picture() -> Result<(), Box<dyn StdError>> {
    let site = Site::new("capture-sujet")?;
    if !montage::write(&site, "capture-sujet")? {
        return Ok(());
    }
    let style = json!({ "font": "Liberation Sans", "size": 64, "margin": 60 });
    attach_burnt(&site, &style)?;
    lift(&site)?;
    let runtime = Bounded::new()?;
    let painter = Painter::default();
    let builder = Harness::builder()
        .with_size(vec2(1600.0, 900.0))
        .renderer(painter.clone());
    let mut shown = Shown::built(&site, site.server(), &runtime, builder)?;
    let window = shown.harness.state_mut().as_mut().ok_or("aucune fenêtre")?;
    window.draw_titles(Arc::new(FontIndex::detect()));
    svarog_review::apply(&shown.harness.ctx, SystemFont::detect()?);
    shown.until_shown("Médias")?;
    read_and_choose(&mut shown, "Bienvenue.")?;
    shown.harness.key_press(Key::Space);
    let at = Timecode::new(2, 1)?;
    shown.until_within(RENDERING, |shown| {
        let window = shown.harness.state().as_ref();
        let shot = window.and_then(|window| window.playing());
        shot.is_some_and(|(shot, _)| shot.at >= at)
    })?;
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(PICTURE);
    painter.paint(&shown.harness).save(&path)
}

/// Le suivi du premier plan écrit sous la racine de `site`, `fix` qui en
/// écarte les sous-titres, puis le calque qui montre le cadre : posé
/// après, `fix` ne l'a pas déplacé.
fn lift(site: &Site) -> Result<(), Box<dyn StdError>> {
    let mut author = Author::start(site, "sujet.log")?;
    let path = site.project();
    let path = path.to_str().ok_or("chemin hors UTF-8")?;
    author.call("project_open", &json!({ "path": path }))?;
    let page = author.call("timeline_inspect", &json!({ "track": "V1" }))?;
    let media = first_media(&page)?;
    let track = site.root.join("suivi.json");
    let (x, y, w, h) = FACE;
    let frames: Vec<Value> = (0..96)
        .map(|frame| json!({ "f": frame, "boxes": [{ "id": "visage", "x": x, "y": y, "w": w, "h": h }] }))
        .collect();
    fs::write(
        &track,
        json!({ "fps": 24, "width": 1920, "height": 1080, "frames": frames }).to_string(),
    )?;
    let avoid = json!([{ "track_file": track.to_string_lossy(), "media_id": media }]);
    author.call(
        "timeline_inspect",
        &json!({ "checks": true, "avoid": avoid, "fix": true }),
    )?;
    // Le calque recouvre le cadre : des lignes de blancs donnent à son
    // fond la taille de la boîte, 40 % sur 36 %.
    let blank = " ".repeat(44);
    let content = format!("{blank}\n\ncadre du visage\n\n{blank}");
    let marker = json!({ "op": "create", "track": "Repères",
        "range": { "start": "0/1", "duration": "3/1" }, "content": content,
        "position": { "x": "1/2", "y": "19/25" },
        "style": { "font_family": "Liberation Sans", "size_px": 64, "color": "#ffffffff",
            "background": "#e0603099", "align": "center" } });
    let repere = json!({ "op": "add_track", "kind": "text", "name": "Repères" });
    author.call("timeline_edit", &repere)?;
    author.call("text_layer_edit", &marker)?;
    author.call("project_save", &json!({}))?;
    author.call("project_close", &json!({}))?;
    author.finish()
}

/// Le média du premier clip de `page`.
fn first_media(page: &Value) -> Result<Value, Box<dyn StdError>> {
    let clip = page["clips"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|item| item.get("media_id").is_some())
        .ok_or_else(|| format!("aucun clip : {page}"))?;
    Ok(clip["media_id"].clone())
}
