//! La piste guide (SV-485), en image : le projet de test, plus une piste
//! « Son tendance » qui lit vingt secondes de clics à 120 BPM, générés
//! par `lavfi`, depuis 4,4 s de leur source, et marquée guide. La rangée
//! porte sa teinte, l'étiquette « Guide », le casque allumé, sa forme
//! d'onde et ses temps forts ; son clip choisi, l'inspecteur dit le
//! passage à choisir dans l'application
//! (`target/captures/piste-guide.png`).

use std::error::Error as StdError;
use std::path::Path;
use std::process::Command;

use egui::vec2;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use serde_json::json;
use svarog_review::SystemFont;

use super::author::Author;
use super::capture_timeline::filled;
use super::montage::{import, track, written};
use super::paint::Painter;
use super::shown::Shown;
use super::{Bounded, Site, montage};

/// Clics à 120 BPM depuis 0,25 s, un sur quatre plus fort.
const CLICKS: &str = "aevalsrc=exprs='(0.3+0.6*lt(mod(t-0.25\\,2)\\,0.5))*sin(2*PI*1000*t)\
*exp(-mod(t-0.25\\,0.5)/0.005)*gte(t\\,0.25)':s=48000:d=20";

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_guide_track_is_written_as_a_picture() -> Result<(), Box<dyn StdError>> {
    let site = Site::new("capture-guide")?;
    if !montage::write(&site, "capture-guide")? {
        return Ok(());
    }
    guide(&site)?;
    let (runtime, painter) = (Bounded::new()?, Painter::default());
    let builder = Harness::builder()
        .with_size(vec2(1600.0, 900.0))
        .renderer(painter.clone());
    let mut shown = Shown::built(&site, site.server(), &runtime, builder)?;
    let album = site.dir.join("album");
    let window = shown.harness.state_mut().as_mut().ok_or("aucune fenêtre")?;
    window.keep_album(album.clone());
    svarog_review::apply(&shown.harness.ctx, SystemFont::detect()?);
    shown.until_shown("Son tendance")?;
    filled(&mut shown, &album)?;
    let left = |node: &egui_kittest::Node<'_>| node.rect().left();
    let clips = shown.harness.query_all_by_label("tendance.wav");
    let clip = clips.max_by(|a, b| left(a).total_cmp(&left(b)));
    clip.ok_or("« tendance.wav » absent")?.click();
    shown.harness.run_steps(4);
    assert!(shown.shows("dès 0:04.4"), "le passage n'est pas dit");
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/captures/piste-guide.png");
    painter.paint(&shown.harness).save(&path)
}

/// La piste « Son tendance », ses clics lus depuis 4,4 s, posés de 0 à
/// 10 s, et marquée guide.
fn guide(site: &Site) -> Result<(), Box<dyn StdError>> {
    let file = site.root.join("tendance.wav");
    let status = Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi", "-i", CLICKS])
        .arg(&file)
        .status()?;
    if !status.success() {
        return Err(format!("ffmpeg a refusé les clics : {status}").into());
    }
    let mut author = Author::start(site, "guide.log")?;
    author.call(
        "project_open",
        &json!({ "path": written(&site.project())? }),
    )?;
    let lane = track(&mut author, "audio", "Son tendance")?;
    let media = import(&mut author, site, "tendance.wav")?;
    let source = json!({ "media_id": media, "start": "22/5", "duration": "10/1" });
    let clip = json!({ "op": "insert", "track_id": lane, "at": "0/1", "source": source });
    author.call("timeline_edit", &clip)?;
    let marked = json!({ "op": "set_track", "track_id": lane, "guide": true });
    author.call("timeline_edit", &marked)?;
    author.call("project_save", &json!({}))?;
    author.call("project_close", &json!({}))?;
    author.finish()
}
