//! Le moniteur d'un bloc ouvert contre le vrai serveur (SV-551) : ouvert
//! d'un double-clic, le bloc montre au moniteur l'image de son contenu, à
//! sa tête de lecture à lui, et non celle du projet au même instant.
//!
//! Deux mires unies, sans perte : rouge sur V1 du projet de 0 à 2 s,
//! bleue sur V2 de 3 à 5 s, faite un bloc par le serveur comme l'agent
//! l'y ferait. À zéro, le projet montre le rouge ; le contenu du bloc, le
//! bleu.

use std::error::Error as StdError;
use std::process::Command;

use egui::vec2;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use serde_json::json;
use svarog_review::Phase;

use super::author::Author;
use super::montage::{import, track, written};
use super::patience::patiently;
use super::shown::Shown;
use super::{Bounded, Site, TestResult};

/// Chaque mire : sa couleur, sa piste, son début.
const PLAIN: [(&str, &str, &str); 2] = [("red", "V1", "0/1"), ("blue", "V2", "3/1")];

/// Écrit sous `site` le projet des deux mires, la bleue faite un bloc,
/// fermé ; `false` sans ffmpeg hors de `SVAROG_REQUIRE_FFMPEG`.
pub fn stacked(site: &Site) -> Result<bool, Box<dyn StdError>> {
    for (color, _, _) in PLAIN {
        let made = Command::new("ffmpeg")
            .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
            .arg(format!("color=c={color}:s=1920x1080:r=25:d=3"))
            .args(["-c:v", "ffv1"])
            .arg(site.root.join(format!("{color}.mkv")))
            .status();
        match made {
            Ok(status) if status.success() => {}
            _ if std::env::var_os("SVAROG_REQUIRE_FFMPEG").is_none() => return Ok(false),
            other => return Err(format!("ffmpeg n'a pas écrit la mire {color} : {other:?}").into()),
        }
    }
    let mut author = Author::start(site, "bloc.log")?;
    let project = json!({
        "path": written(&site.project())?,
        "name": "Bloc ouvert",
        "frame_rate": "25/1",
        "resolution": { "width": 1920, "height": 1080 },
    });
    author.call("project_new", &project)?;
    let mut last = json!(null);
    for (color, lane, at) in PLAIN {
        let lane = track(&mut author, "video", lane)?;
        let media = import(&mut author, site, &format!("{color}.mkv"))?;
        let source = json!({ "media_id": media, "start": "0/1", "duration": "2/1" });
        let insert = json!({ "op": "insert", "track_id": lane, "at": at, "source": source });
        last = author.call("timeline_edit", &insert)?["created_clip_ids"][0].clone();
    }
    author.call(
        "timeline_edit",
        &json!({ "op": "nest", "clip_ids": [last] }),
    )?;
    author.call("project_save", &json!({}))?;
    author.call("project_close", &json!({}))?;
    author.finish()?;
    Ok(true)
}

/// La couleur du pixel du centre de l'image que le moniteur montre.
fn center(shown: &Shown) -> Option<[u8; 3]> {
    let window = shown.harness.state().as_ref()?;
    let Phase::Attached(desk) = window.review().phase() else {
        return None;
    };
    let (shot, _) = desk.monitor().shot()?;
    let (width, height) = (shot.width as usize, shot.height as usize);
    let at = (height / 2 * width + width / 2) * 4;
    Some([
        *shot.rgba.get(at)?,
        *shot.rgba.get(at + 1)?,
        *shot.rgba.get(at + 2)?,
    ])
}

/// Vrai pour un rouge franc.
fn red(color: Option<[u8; 3]>) -> bool {
    color.is_some_and(|[r, _, b]| r > 200 && b < 60)
}

/// Vrai pour un bleu franc.
fn blue(color: Option<[u8; 3]>) -> bool {
    color.is_some_and(|[r, _, b]| b > 200 && r < 60)
}

/// Deux clics sur le pavé du bloc de la timeline, le nœud le plus à
/// droite qui le nomme, jusqu'à son fil d'Ariane.
pub fn open(shown: &mut Shown) -> TestResult {
    for _ in 0..2 {
        let left = |node: &egui_kittest::Node<'_>| node.rect().left();
        let nodes = shown.harness.query_all_by_label("Bloc 1");
        let node = nodes.max_by(|a, b| left(a).total_cmp(&left(b)));
        node.ok_or("« Bloc 1 » absent")?.click();
        shown.harness.step();
    }
    patiently(shown, |shown| {
        shown.harness.query_by_label("Projet").is_some()
    })
}

/// LE CRITÈRE : à zéro, le moniteur montre le rouge du projet ; le bloc
/// ouvert, il montre le bleu de son contenu, à zéro de son temps.
///
/// La mutation qu'elle tue, dans `crates/review/src/client/frame.rs` :
/// le bloc oublié dans la demande d'image, le projet rendu à sa place.
#[test]
fn the_monitor_of_an_open_block_shows_its_content() -> TestResult {
    let site = Site::new("bloc-moniteur")?;
    if !stacked(&site)? {
        return Ok(());
    }
    let runtime = Bounded::new()?;
    let builder = Harness::builder().with_size(vec2(1600.0, 1000.0));
    let mut shown = Shown::built(&site, site.server(), &runtime, builder)?;
    patiently(&mut shown, |shown| red(center(shown)))?;
    open(&mut shown)?;
    patiently(&mut shown, |shown| blue(center(shown)))?;
    Ok(())
}
