//! Le temps d'un clip (SV-428) en images : sur le projet de test, plan1
//! passe à l'envers, une image de plan2 se fige deux secondes à son début
//! et plan3 se rejoue en rampe montante, par `timeline_edit` ; la fenêtre
//! montre alors la carte « Temps » de plan1 (`target/captures/temps.png`),
//! puis le menu du clic droit de plan1 (`target/captures/temps-menu.png`).

use std::error::Error as StdError;
use std::path::Path;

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

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_clip_timing_is_written_as_pictures() -> Result<(), Box<dyn StdError>> {
    let site = Site::new("capture-temps")?;
    if !montage::write(&site, "capture-temps")? {
        return Ok(());
    }
    timed(&site)?;
    let captures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/captures");
    let runtime = Bounded::new()?;
    let painter = Painter::default();
    let builder = Harness::builder()
        .with_size(vec2(1600.0, 1200.0))
        .renderer(painter.clone());
    let mut shown = Shown::built(&site, site.server(), &runtime, builder)?;
    svarog_review::apply(&shown.harness.ctx, SystemFont::detect()?);
    shown.until_shown("Médias")?;
    patiently(&mut shown, |shown| shots(shown) > 0)?;
    choose_clip(&mut shown, "plan1.mp4")?;
    patiently(&mut shown, |shown| shown.shows("Temps"))?;
    if let Some(card) = shown.harness.query_all_by_label("Temps").last() {
        card.scroll_to_me();
    }
    answered(&mut shown)?;
    shown.harness.run_steps(20);
    painter
        .paint(&shown.harness)
        .save(&captures.join("temps.png"))?;
    // Le pavé est le plus bas des nœuds qui nomment plan1 : l'inspecteur
    // le nomme aussi, plus à droite.
    let top = |node: &egui_kittest::Node<'_>| node.rect().top();
    let nodes = shown.harness.query_all_by_label("plan1.mp4");
    let clip = nodes.max_by(|a, b| top(a).total_cmp(&top(b)));
    clip.ok_or("plan1 absent")?.click_secondary();
    shown.harness.run_steps(4);
    painter
        .paint(&shown.harness)
        .save(&captures.join("temps-menu.png"))?;
    if !shown.shows("Vitesse : rampe montante") {
        return Err("le menu n'offre pas le temps du clip".into());
    }
    Ok(())
}

/// Plan1 à l'envers, la première image de plan2 figée, plan3 en rampe,
/// puis le projet sauvé.
fn timed(site: &Site) -> Result<(), Box<dyn StdError>> {
    let mut author = Author::start(site, "temps.log")?;
    author.call(
        "project_open",
        &json!({ "path": written(&site.project())? }),
    )?;
    let read = author.call("timeline_inspect", &json!({}))?;
    let plans = plans(&read)?;
    let [first, second, third] = [&plans[0], &plans[1], &plans[2]];
    let reverse = json!({ "op": "set_clip", "clip_id": first["id"], "reverse": true });
    author.call("timeline_edit", &reverse)?;
    let ramp = json!({ "op": "set_clip", "clip_id": third["id"], "ramp": "rising" });
    author.call("timeline_edit", &ramp)?;
    let freeze = json!({
        "op": "insert", "track_id": second["track_id"], "at": second["position"],
        "source": { "media_id": second["media_id"], "start": second["source"]["start"] },
        "freeze": "2", "ripple_all_tracks": true,
    });
    author.call("timeline_edit", &freeze)?;
    author.call("project_save", &json!({}))?;
    author.call("project_close", &json!({}))?;
    author.finish()
}

/// Les trois clips de la piste de plan1, dans l'ordre de la piste.
fn plans(read: &Value) -> Result<Vec<Value>, Box<dyn StdError>> {
    let clips = read["clips"].as_array().ok_or("aucun clip")?;
    let first = clips
        .iter()
        .find(|clip| clip["position"] == json!("0/1"))
        .ok_or("plan1 absent")?;
    let mut row: Vec<Value> = clips
        .iter()
        .filter(|clip| clip["track_id"] == first["track_id"])
        .cloned()
        .collect();
    row.truncate(3);
    if row.len() < 3 {
        return Err("moins de trois plans".into());
    }
    Ok(row)
}
