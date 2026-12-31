//! L'image des temps forts d'une musique sur la timeline (SV-432) : le
//! projet de test, plus une piste Musique qui lit dix secondes de clics à
//! 120 BPM, le premier de chaque mesure accentué, générés par `lavfi` sous
//! la racine du serveur ; la fenêtre les demande au serveur
//! (`media_analyze`, op `beats`) et les dessine sur le clip. Ce que
//! `just capture` écrit dans `target/captures/temps-forts.png` ; et le
//! même projet, un clip vidéo glissé, les cibles de l'aimant tracées sur
//! la bande des pistes (SV-452) : `target/captures/aimant.png`.

use std::error::Error as StdError;
use std::path::Path;
use std::process::Command;

use egui::vec2;
use egui_kittest::kittest::Queryable;
use egui_kittest::{Harness, Node};
use serde_json::json;
use svarog_review::SystemFont;

use super::author::Author;
use super::capture_timeline::filled;
use super::hand::press;
use super::montage::{import, track, written};
use super::paint::Painter;
use super::shown::Shown;
use super::{Bounded, Site, montage};

/// Clics à 120 BPM depuis 0,25 s, un sur quatre plus fort.
const CLICKS: &str = "aevalsrc=exprs='(0.3+0.6*lt(mod(t-0.25\\,2)\\,0.5))*sin(2*PI*1000*t)\
*exp(-mod(t-0.25\\,0.5)/0.005)*gte(t\\,0.25)':s=48000:d=10";

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_bars_of_a_music_are_written_as_a_picture() -> Result<(), Box<dyn StdError>> {
    let (runtime, painter) = (Bounded::new()?, Painter::default());
    let Some(shown) = scored("capture-temps-forts", &runtime, &painter)? else {
        return Ok(());
    };
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/captures/temps-forts.png");
    painter.paint(&shown.harness).save(&path)
}

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_drag_snapped_to_the_beats_is_written_as_a_picture() -> Result<(), Box<dyn StdError>> {
    let (runtime, painter) = (Bounded::new()?, Painter::default());
    let Some(mut shown) = scored("capture-aimant", &runtime, &painter)? else {
        return Ok(());
    };
    let top = |node: &Node<'_>| node.rect().top();
    let from = shown
        .harness
        .query_all_by_label("plan3.mp4")
        .max_by(|a, b| top(a).total_cmp(&top(b)))
        .ok_or("« plan3.mp4 » absent")?
        .rect()
        .center();
    press(&mut shown, from, &[12.0, 30.0, 47.0]);
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/captures/aimant.png");
    painter.paint(&shown.harness).save(&path)
}

/// La fenêtre du projet de test `name` et de sa musique, l'album rempli,
/// peinte par `painter` ; `None` sans ffmpeg pour écrire le montage.
fn scored(
    name: &str,
    runtime: &Bounded,
    painter: &Painter,
) -> Result<Option<Shown>, Box<dyn StdError>> {
    let site = Site::new(name)?;
    if !montage::write(&site, name)? {
        return Ok(None);
    }
    music(&site)?;
    let builder = Harness::builder()
        .with_size(vec2(1600.0, 900.0))
        .renderer(painter.clone());
    let mut shown = Shown::built(&site, site.server(), runtime, builder)?;
    let album = site.dir.join("album");
    let window = shown.harness.state_mut().as_mut().ok_or("aucune fenêtre")?;
    window.keep_album(album.clone());
    svarog_review::apply(&shown.harness.ctx, SystemFont::detect()?);
    shown.until_shown("Musique")?;
    filled(&mut shown, &album)?;
    Ok(Some(shown))
}

/// La piste Musique et ses clics, posés de 0 à 10 s.
fn music(site: &Site) -> Result<(), Box<dyn StdError>> {
    let file = site.root.join("musique.wav");
    let status = Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi", "-i", CLICKS])
        .arg(&file)
        .status()?;
    if !status.success() {
        return Err(format!("ffmpeg a refusé les clics : {status}").into());
    }
    let mut author = Author::start(site, "musique.log")?;
    author.call(
        "project_open",
        &json!({ "path": written(&site.project())? }),
    )?;
    let lane = track(&mut author, "audio", "Musique")?;
    let media = import(&mut author, site, "musique.wav")?;
    let source = json!({ "media_id": media, "start": "0/1", "duration": "10/1" });
    let clip = json!({ "op": "insert", "track_id": lane, "at": "0/1", "source": source });
    author.call("timeline_edit", &clip)?;
    author.call("project_save", &json!({}))?;
    author.call("project_close", &json!({}))?;
    author.finish()
}
