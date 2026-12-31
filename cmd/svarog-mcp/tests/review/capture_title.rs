//! L'image de l'inspecteur d'un titre habillé (SV-423) : le calque
//! « Titre » du projet de test choisi sur la timeline, le modèle « `YouTube` »
//! posé d'un clic sur sa vignette, son ombre poussée d'un glissé, chacun
//! écrit par le serveur de la fenêtre et relu ; puis l'image que le
//! serveur rend du titre habillé. Ce que `just capture` écrit dans
//! `target/captures/titre-style.png`, et `titre-style-1280.png` sur un
//! écran de 1280 × 720 ; et la carte du style des sous-titres incrustés
//! (SV-424), dans `sous-titres-style.png`.

use std::error::Error as StdError;
use std::path::Path;

use egui::{Pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use serde_json::json;
use svarog_review::SystemFont;

use super::capture_transform::shots;
use super::hand::{press, release};
use super::paint::Painter;
use super::patience::{answered, patiently};
use super::shared_subtitles::{attach_burnt, read_and_choose};
use super::shared_title::{button, ruler_zero};
use super::shown::Shown;
use super::{Bounded, Site, montage};

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_title_style_is_written_as_a_picture() -> Result<(), Box<dyn StdError>> {
    captured("titre-style", vec2(1600.0, 900.0))?;
    captured("titre-style-1280", vec2(1280.0, 720.0))
}

/// L'inspecteur d'une réplique incrustée sous le modèle « `TikTok` », mot
/// à mot (SV-424) : la carte « Style des sous-titres », écrite dans
/// `target/captures/sous-titres-style.png` à 1280 × 720.
#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_subtitle_style_is_written_as_a_picture() -> Result<(), Box<dyn StdError>> {
    let site = Site::new("capture-sous-titres-style")?;
    if !montage::write(&site, "capture-sous-titres-style")? {
        return Ok(());
    }
    let karaoke = json!({ "words_per_group": 3, "accent": "#ffd400ff",
        "scale_percent": 115, "entrance": "pop" });
    let style = json!({ "font": "Liberation Sans", "size": 64, "margin": 60,
        "preset": "tiktok", "karaoke": karaoke });
    attach_burnt(&site, &style)?;
    let runtime = Bounded::new()?;
    let painter = Painter::default();
    let builder = Harness::builder()
        .with_size(vec2(1280.0, 720.0))
        .renderer(painter.clone());
    let mut shown = Shown::built(&site, site.server(), &runtime, builder)?;
    svarog_review::apply(&shown.harness.ctx, SystemFont::detect()?);
    shown.until_shown("Médias")?;
    read_and_choose(&mut shown, "Bienvenue.")?;
    patiently(&mut shown, |shown| shown.shows("Style des sous-titres"))?;
    for _ in 0..3 {
        shown.harness.step();
    }
    let picture = "../../target/captures/sous-titres-style.png";
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(picture);
    painter.paint(&shown.harness).save(&path)
}

/// Le titre habillé dans une fenêtre de `window` points, écrit dans
/// `target/captures/{name}.png`.
fn captured(name: &str, window: egui::Vec2) -> Result<(), Box<dyn StdError>> {
    let site = Site::new(&format!("capture-{name}"))?;
    if !montage::write(&site, &format!("capture-{name}"))? {
        return Ok(());
    }
    let runtime = Bounded::new()?;
    let painter = Painter::default();
    let builder = Harness::builder()
        .with_size(window)
        .renderer(painter.clone());
    let mut shown = Shown::built(&site, site.server(), &runtime, builder)?;
    svarog_review::apply(&shown.harness.ctx, SystemFont::detect()?);
    shown.until_shown("Médias")?;
    patiently(&mut shown, |shown| shots(shown) > 0)?;
    let at = on_titles(&shown)?;
    press(&mut shown, at, &[]);
    release(&mut shown, at);
    answered(&mut shown)?;
    patiently(&mut shown, |shown| shown.shows("Style du texte"))?;
    // Chaque écriture attend l'image qu'elle fait rendre au moniteur : la
    // suivante partirait sinon avant, et l'image montrerait l'avant-dernière.
    for label in ["YouTube", "Tiers inf."] {
        let before = shots(&shown);
        button(&mut shown, label)?;
        patiently(&mut shown, |shown| shots(shown) > before)?;
        answered(&mut shown)?;
    }
    for _ in 0..3 {
        shown.harness.step();
    }
    let picture = format!("../../target/captures/{name}.png");
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(picture);
    painter.paint(&shown.harness).save(&path)
}

/// Le milieu du calque « Titre », une seconde après zéro sur la piste
/// Titres : la rangée que nomme le plus à gauche des nœuds « Titres ».
pub(super) fn on_titles(shown: &Shown) -> Result<Pos2, Box<dyn StdError>> {
    let nodes = shown.harness.query_all_by_label("Titres");
    let left = |node: &egui_kittest::Node<'_>| node.rect().left();
    let name = nodes.min_by(|a, b| left(a).total_cmp(&left(b)));
    let row = name.ok_or("piste Titres absente")?.rect();
    Ok(Pos2::new(ruler_zero(shown)?.left() + 40.0, row.center().y))
}
