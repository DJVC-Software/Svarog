//! L'image de la carte Transformation et de son menu « Fusion »
//! (SV-521) : le projet de test, puis, posé par le serveur comme l'agent
//! le pose, un dégradé de couleurs sur « V2 » de 0 à 3 s. Dans la
//! fenêtre, le clip choisi, le menu ouvert, puis « Écran » choisi : le
//! serveur écrit le mode, et le moniteur montre la composition qu'il rend,
//! le dégradé éclaircissant la mire au lieu de la couvrir. Ce que
//! `just capture` écrit dans `target/captures/fusion-menu.png`,
//! `fusion.png` et `fusion-1280.png`.

use std::error::Error as StdError;
use std::path::Path;
use std::process::Command;

use egui::accesskit::Role;
use egui::vec2;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::json;
use svarog_review::SystemFont;

use super::author::Author;
use super::capture_transform::{choose_clip, shots};
use super::montage::{import, track};
use super::paint::Painter;
use super::patience::{answered, patiently};
use super::shown::Shown;
use super::{Bounded, Site, montage};

/// Le nom du dégradé, tel que la timeline le montre.
const LIGHT: &str = "lumiere.mkv";

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_fusion_menu_is_written_as_pictures() -> Result<(), Box<dyn StdError>> {
    captured("fusion", vec2(1600.0, 1000.0), true)?;
    captured("fusion-1280", vec2(1280.0, 720.0), false)
}

/// Le dégradé fondu en écran dans une fenêtre de `window` ; l'image
/// `{name}.png`, et avant elle `fusion-menu.png` si `menu`.
fn captured(name: &str, window: egui::Vec2, menu: bool) -> Result<(), Box<dyn StdError>> {
    let site = Site::new(&format!("capture-{name}"))?;
    if !montage::write(&site, &format!("capture-{name}"))? {
        return Ok(());
    }
    laid(&site)?;
    let runtime = Bounded::new()?;
    let painter = Painter::default();
    let builder = Harness::builder()
        .with_size(window)
        .renderer(painter.clone());
    let mut shown = Shown::built(&site, site.server(), &runtime, builder)?;
    svarog_review::apply(&shown.harness.ctx, SystemFont::detect()?);
    shown.until_shown("Médias")?;
    patiently(&mut shown, |shown| shots(shown) > 0)?;
    choose_clip(&mut shown, LIGHT)?;
    patiently(&mut shown, |shown| shown.shows("Fusion"))?;
    answered(&mut shown)?;
    opened(&mut shown)?;
    if menu {
        save(&painter, &shown, "fusion-menu")?;
    }
    let before = shots(&shown);
    entry(&shown, "Écran")?.click();
    shown.harness.step();
    answered(&mut shown)?;
    // Relu du serveur : un refus aurait laissé le menu sur « Normal ».
    patiently(&mut shown, |shown| {
        shown.harness.query_all_by_label("Fusion").any(|node| {
            let node = node.accesskit_node();
            node.role() == Role::ComboBox && node.value().as_deref() == Some("Écran")
        })
    })?;
    patiently(&mut shown, |shown| shots(shown) > before)?;
    answered(&mut shown)?;
    shown.harness.run_steps(3);
    save(&painter, &shown, name)
}

/// Le menu « Fusion » amené dans la vue, puis ouvert.
fn opened(shown: &mut Shown) -> Result<(), Box<dyn StdError>> {
    let id = shown
        .harness
        .query_all_by_label("Fusion")
        .find(|node| node.accesskit_node().role() == Role::ComboBox)
        .map(|node| node.accesskit_node().id())
        .ok_or("pas de menu « Fusion »")?;
    shown.harness.get_by(|node| node.id() == id).scroll_to_me();
    shown.harness.run_steps(20);
    shown.harness.get_by(|node| node.id() == id).click();
    shown.harness.run_steps(3);
    Ok(())
}

/// L'entrée `title` du menu ouvert : le dernier nœud qui la nomme.
fn entry<'a>(
    shown: &'a Shown,
    title: &'a str,
) -> Result<egui_kittest::Node<'a>, Box<dyn StdError>> {
    shown
        .harness
        .query_all_by_label(title)
        .rfind(|node| node.accesskit_node().role() != Role::ComboBox)
        .ok_or_else(|| format!("pas d'entrée « {title} »").into())
}

/// L'image de la fenêtre dans `target/captures/{name}.png`.
fn save(painter: &Painter, shown: &Shown, name: &str) -> Result<(), Box<dyn StdError>> {
    let picture = format!("../../target/captures/{name}.png");
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(picture);
    painter.paint(&shown.harness).save(&path)
}

/// Le projet fermé de `site` rouvert : le dégradé sur une piste « V2 »
/// neuve, de 0 à 3 s, puis enregistré et fermé.
fn laid(site: &Site) -> Result<(), Box<dyn StdError>> {
    let file = site.root.join(LIGHT);
    let status = Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
        .arg("gradients=s=1280x720:r=24:d=3:speed=0.02:seed=7:c0=0x3040ff:c1=0xff6020")
        .args(["-c:v", "ffv1"])
        .arg(&file)
        .status()?;
    if !status.success() {
        return Err("le dégradé ne s'écrit pas".into());
    }
    let mut author = Author::start(site, "fusion.log")?;
    let project = site.project();
    let path = project.to_str().ok_or("chemin hors UTF-8")?;
    author.call("project_open", &json!({ "path": path }))?;
    let upper = track(&mut author, "video", "V2")?;
    let media = import(&mut author, site, LIGHT)?;
    let source = json!({ "media_id": media, "start": "0/1", "duration": "3/1" });
    let insert = json!({ "op": "insert", "track_id": upper, "at": "0/1", "source": source });
    author.call("timeline_edit", &insert)?;
    author.call("project_save", &json!({}))?;
    author.call("project_close", &json!({}))?;
    author.finish()
}
