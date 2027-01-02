//! L'image de la timeline avec un bloc imbriqué (SV-525) : le projet de
//! test, puis, posés par le serveur comme l'agent les pose, deux dégradés
//! sur « V2 » (0 à 2 s) et « V3 » (1 à 3 s). Dans la fenêtre, les deux
//! choisis, puis Ctrl+G : le serveur en fait « Bloc 1 » et le pré-rend.
//! Ce que `just capture` écrit dans `target/captures/imbrique-en-cours.png`
//! (le pavé voilé tant que le pré-rendu tourne, s'il se voit),
//! `imbrique.png` (le bloc prêt) et `bloc-ouvert.png` (le bloc ouvert par
//! un double-clic, son fil d'Ariane au-dessus des pistes, SV-526 ; le
//! dégradé du bas choisi dans le bloc, que l'inspecteur règle, et le
//! moniteur sur l'image du contenu du bloc, SV-551).

use std::error::Error as StdError;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use egui::{Key, Modifiers, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use serde_json::json;
use svarog_review::SystemFont;

use super::author::Author;
use super::capture_transform::{choose_clip, shots};
use super::montage::{import, track};
use super::paint::Painter;
use super::patience::{answered, patiently};
use super::shown::Shown;
use super::{Bounded, Site, montage};

/// Les deux dégradés : leur nom, leurs couleurs, leur piste, leur début.
const LAID: [(&str, &str, &str, &str); 2] = [
    ("bas.mkv", "c0=0x3040ff:c1=0xff6020", "V2", "0/1"),
    ("haut.mkv", "c0=0x20c060:c1=0xf0e040", "V3", "1/1"),
];

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_nested_block_is_written_as_pictures() -> Result<(), Box<dyn StdError>> {
    let site = Site::new("capture-imbrique")?;
    if !montage::write(&site, "capture-imbrique")? {
        return Ok(());
    }
    laid(&site)?;
    let (runtime, painter) = (Bounded::new()?, Painter::default());
    let builder = Harness::builder()
        .with_size(vec2(1600.0, 1000.0))
        .renderer(painter.clone());
    let mut shown = Shown::built(&site, site.server(), &runtime, builder)?;
    svarog_review::apply(&shown.harness.ctx, SystemFont::detect()?);
    shown.until_shown("Médias")?;
    patiently(&mut shown, |shown| shots(shown) > 0)?;
    choose_clip(&mut shown, "bas.mkv")?;
    added(&mut shown, "haut.mkv")?;
    shown
        .harness
        .key_press_modifiers(Modifiers::COMMAND, Key::G);
    shown.harness.step();
    answered(&mut shown)?;
    patiently(&mut shown, |shown| {
        shown.harness.query_all_by_label("Bloc 1").next().is_some()
    })?;
    rendered(&painter, &mut shown)?;
    let before = shots(&shown);
    opened(&mut shown)?;
    inspected(&mut shown, before)?;
    save(&painter, &shown, "bloc-ouvert")
}

/// Le bloc pris en image pendant son pré-rendu, s'il se voit, puis prêt.
fn rendered(painter: &Painter, shown: &mut Shown) -> Result<(), Box<dyn StdError>> {
    if shown
        .harness
        .query_all_by_label_contains("pré-rendu")
        .next()
        .is_some()
    {
        save(painter, shown, "imbrique-en-cours")?;
    }
    patiently(shown, |shown| {
        shown
            .harness
            .query_all_by_label_contains("pré-rendu")
            .next()
            .is_none()
    })?;
    shown.harness.run_steps(6);
    save(painter, shown, "imbrique")
}

/// Un double-clic sur le pavé du bloc, jusqu'à son fil d'Ariane (SV-526).
fn opened(shown: &mut Shown) -> Result<(), Box<dyn StdError>> {
    for _ in 0..2 {
        let left = |node: &egui_kittest::Node<'_>| node.rect().left();
        let nodes = shown.harness.query_all_by_label("Bloc 1");
        let node = nodes.max_by(|a, b| left(a).total_cmp(&left(b)));
        node.ok_or("« Bloc 1 » absent")?.click();
        shown.harness.step();
    }
    patiently(shown, |shown| {
        shown.harness.query_by_label("Projet").is_some()
    })?;
    shown.harness.run_steps(6);
    Ok(())
}

/// Le moniteur sur une image de plus que les `before` d'avant
/// l'ouverture, celle du contenu du bloc, puis le dégradé du bas choisi
/// dans le bloc ouvert (SV-551).
fn inspected(shown: &mut Shown, before: u64) -> Result<(), Box<dyn StdError>> {
    patiently(shown, |shown| shots(shown) > before)?;
    settled(shown)?;
    choose_clip(shown, "bas.mkv")?;
    shown.harness.run_steps(6);
    Ok(())
}

/// Des images jusqu'à ce que le moniteur n'en reçoive plus pendant deux
/// secondes : une image du projet encore en vol à l'ouverture passe
/// avant celle du bloc, qui part à sa réponse (`domain/monitor.rs`).
fn settled(shown: &mut Shown) -> Result<(), Box<dyn StdError>> {
    let deadline = Instant::now() + Duration::from_secs(60);
    let (mut seen, mut since) = (shots(shown), Instant::now());
    while since.elapsed() < Duration::from_secs(2) {
        if Instant::now() > deadline {
            return Err("le moniteur reçoit sans fin".into());
        }
        shown.harness.step();
        std::thread::sleep(Duration::from_millis(20));
        if shots(shown) != seen {
            (seen, since) = (shots(shown), Instant::now());
        }
    }
    Ok(())
}

/// Maj+clic sur le clip `label` de la timeline : le plus à droite des
/// nœuds qui le nomment, la bibliothèque le nommant aussi.
fn added(shown: &mut Shown, label: &str) -> Result<(), Box<dyn StdError>> {
    let left = |node: &egui_kittest::Node<'_>| node.rect().left();
    let nodes = shown.harness.query_all_by_label(label);
    let node = nodes.max_by(|a, b| left(a).total_cmp(&left(b)));
    let node = node.ok_or_else(|| format!("« {label} » absent"))?;
    node.click_modifiers(Modifiers::SHIFT);
    shown.harness.step();
    Ok(())
}

/// L'image de la fenêtre dans `target/captures/{name}.png`.
fn save(painter: &Painter, shown: &Shown, name: &str) -> Result<(), Box<dyn StdError>> {
    let picture = format!("../../target/captures/{name}.png");
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(picture);
    painter.paint(&shown.harness).save(&path)
}

/// Le projet fermé de `site` rouvert : chaque dégradé de [`LAID`] sur sa
/// piste neuve, 2 s, puis enregistré et fermé.
fn laid(site: &Site) -> Result<(), Box<dyn StdError>> {
    let mut author = Author::start(site, "imbrique.log")?;
    let project = site.project();
    let path = project.to_str().ok_or("chemin hors UTF-8")?;
    author.call("project_open", &json!({ "path": path }))?;
    for (name, colors, lane, at) in LAID {
        gradient(site, name, colors)?;
        let lane = track(&mut author, "video", lane)?;
        let media = import(&mut author, site, name)?;
        let source = json!({ "media_id": media, "start": "0/1", "duration": "2/1" });
        let insert = json!({ "op": "insert", "track_id": lane, "at": at, "source": source });
        author.call("timeline_edit", &insert)?;
    }
    author.call("project_save", &json!({}))?;
    author.call("project_close", &json!({}))?;
    author.finish()
}

/// Un dégradé de 3 s aux couleurs `colors`, écrit sous la racine de `site`.
fn gradient(site: &Site, name: &str, colors: &str) -> Result<(), Box<dyn StdError>> {
    let status = Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
        .arg(format!(
            "gradients=s=1280x720:r=24:d=3:speed=0.02:seed=7:{colors}"
        ))
        .args(["-c:v", "ffv1"])
        .arg(site.root.join(name))
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("le dégradé {name} ne s'écrit pas").into())
    }
}
