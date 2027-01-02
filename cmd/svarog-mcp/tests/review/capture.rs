//! L'image de la fenêtre sur le projet de test (SV-346), celle de son
//! panneau d'export (SV-352), celle de l'accueil (SV-355) et celle de ses
//! sous-titres (SV-354) : ce que `just capture` écrit dans
//! `target/captures/`, pour voir l'interface sans l'ouvrir sur un écran ;
//! et ce que le rasteriseur de `paint.rs` doit tenir pour qu'elle soit
//! fidèle.

use std::error::Error as StdError;
use std::path::Path;
use std::time::Duration;

use egui::{Color32, Rect, pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use svarog_review::{Phase, SystemFont};

use super::paint::{Painter, Picture};
use super::patience::patiently;
use super::shared_export::unfold;
use super::shared_media::leftmost;
use super::shared_subtitles::{attach_closed, read_and_choose};
use super::shared_title::ruler_zero;
use super::shown::Shown;
use super::{Bounded, Site, montage};

/// La fenêtre capturée, en points : un écran de 1600 × 900.
const SCREEN: [f32; 2] = [1600.0, 900.0];

/// Où `just capture` dépose l'image, sous le `target` du dépôt.
const PICTURE: &str = "../../target/captures/fenetre.png";

/// Où `just capture` dépose l'image du panneau d'export (SV-352).
const EXPORT: &str = "../../target/captures/export.png";

/// Où `just capture` dépose l'image des sous-titres (SV-354).
const SUBTITLES: &str = "../../target/captures/sous-titres.png";

/// Où la page Montage, menu Édition ouvert, s'écrit (SV-418).
const MENUS: &str = "../../target/captures/menus.png";

/// Ce qu'un rendu entier du projet de test peut durer sur un poste chargé.
const RENDER: Duration = Duration::from_secs(90);

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_window_on_the_test_montage_is_written_as_a_picture() -> Result<(), Box<dyn StdError>> {
    let site = Site::new("capture")?;
    if !montage::write(&site, "capture")? {
        return Ok(());
    }
    let runtime = Bounded::new()?;
    let painter = Painter::default();
    let builder = Harness::builder()
        .with_size(vec2(SCREEN[0], SCREEN[1]))
        .renderer(painter.clone());
    let mut shown = Shown::built(&site, site.server(), &runtime, builder)?;
    // La police du poste, comme le binaire la pose : sans elle, egui ne
    // dessine aucun texte.
    svarog_review::apply(&shown.harness.ctx, SystemFont::detect()?);
    shown.until_shown("Médias")?;
    // Un média choisi dans la liste, que `media_info` décrit (SV-349), et
    // le calque « Titre » choisi sur la timeline, que l'inspecteur montre
    // et change (SV-351).
    // Chaque attente suit un rendu d'image, qu'un poste chargé fait en plus
    // de dix secondes (SV-379) : la patience des rendus.
    pick(&mut shown, "voix.wav")?;
    patiently(&mut shown, |shown| shown.shows("Conteneur"))?;
    pick(&mut shown, "Titre")?;
    patiently(&mut shown, |shown| shown.shows("Texte"))?;
    // L'image du moniteur (SV-357), rendue par le serveur à la tête de
    // lecture.
    patiently(&mut shown, monitored)?;
    shown.harness.step();
    // Plan2 porté de la liste au-dessus de V1, à la fin de plan3, le dépôt
    // encore tenu : l'aperçu le montre là où il le poserait (SV-350).
    carry(&mut shown, "plan2.mp4", 360.0)?;
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(PICTURE);
    painter.paint(&shown.harness).save(&path)
}

/// Le média `label` porté de sa ligne dans la liste au-dessus de V1, à `x`
/// pixels du bord gauche du temps, sans être déposé ; puis l'image où
/// l'aperçu de cette position se dessine.
fn carry(shown: &mut Shown, label: &str, x: f32) -> Result<(), Box<dyn StdError>> {
    let from = leftmost(shown, label)?.center();
    let v1 = leftmost(shown, "V1")?.center().y;
    let over = pos2(ruler_zero(shown)?.left() + x, v1);
    shown.harness.hover_at(from);
    shown.harness.drag_at(from);
    shown.harness.hover_at(over);
    shown.harness.step();
    shown.harness.step();
    Ok(())
}

/// Le panneau d'export sur le projet de test, son rendu fini : le fichier,
/// sa durée et `Ouvrir le dossier`, au-dessus de l'écran de montage. Le
/// rendu est celui du serveur de la fenêtre, en attache enfant.
#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_export_panel_is_written_as_a_picture() -> Result<(), Box<dyn StdError>> {
    let site = Site::new("capture-export")?;
    if !montage::write(&site, "capture-export")? {
        return Ok(());
    }
    let runtime = Bounded::new()?;
    let painter = Painter::default();
    let builder = Harness::builder()
        .with_size(vec2(SCREEN[0], SCREEN[1]))
        .renderer(painter.clone());
    let mut shown = Shown::built(&site, site.server(), &runtime, builder)?;
    svarog_review::apply(&shown.harness.ctx, SystemFont::detect()?);
    shown.until_shown("Médias")?;
    // La première image du moniteur, composée par un serveur qui vient de
    // partir à côté de deux autres captures, a dépassé la patience
    // ordinaire au premier test de `just capture` (SV-546).
    shown.until_within(RENDER, monitored)?;
    unfold(&mut shown)?;
    let file = site.root.join("Vidéo de test.mp4");
    shown
        .harness
        .get_by_role_and_label(egui::accesskit::Role::TextInput, "Fichier")
        .focus();
    shown.harness.step();
    let written = file.to_str().ok_or("chemin hors UTF-8")?;
    shown
        .harness
        .get_by_role_and_label(egui::accesskit::Role::TextInput, "Fichier")
        .type_text(written);
    shown.harness.step();
    shown.harness.get_by_label("Lancer").click();
    shown.until_within(RENDER, |shown| shown.shows("fini"))?;
    shown.harness.step();
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(EXPORT);
    painter.paint(&shown.harness).save(&path)
}

/// La rangée des sous-titres sous les pistes du projet de test, et la
/// seconde réplique choisie dans l'inspecteur : les sous-titres que l'agent
/// y a attachés, lus par la fenêtre en attache enfant.
#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_subtitles_are_written_as_a_picture() -> Result<(), Box<dyn StdError>> {
    let site = Site::new("capture-sous-titres")?;
    if !montage::write(&site, "capture-sous-titres")? {
        return Ok(());
    }
    attach_closed(&site)?;
    let runtime = Bounded::new()?;
    let painter = Painter::default();
    let builder = Harness::builder()
        .with_size(vec2(SCREEN[0], SCREEN[1]))
        .renderer(painter.clone());
    let mut shown = Shown::built(&site, site.server(), &runtime, builder)?;
    svarog_review::apply(&shown.harness.ctx, SystemFont::detect()?);
    shown.until_shown("Médias")?;
    read_and_choose(&mut shown, "Trois plans,\ndeux fondsu.")?;
    shown.until(monitored)?;
    shown.harness.step();
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(SUBTITLES);
    painter.paint(&shown.harness).save(&path)
}

/// La page Montage à 1280 × 720, plan2 choisi, le menu Édition ouvert
/// (SV-418).
#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_edit_menu_is_written_as_a_picture() -> Result<(), Box<dyn StdError>> {
    let site = Site::new("capture-menus")?;
    if !montage::write(&site, "capture-menus")? {
        return Ok(());
    }
    let runtime = Bounded::new()?;
    let painter = Painter::default();
    let builder = Harness::builder()
        .with_size(vec2(1280.0, 720.0))
        .renderer(painter.clone());
    let mut shown = Shown::built(&site, site.server(), &runtime, builder)?;
    svarog_review::apply(&shown.harness.ctx, SystemFont::detect()?);
    shown.until_shown("Voix")?;
    // Plan2 sur la timeline, le plus à droite des nœuds qui le nomment.
    let right = |node: &egui_kittest::Node<'_>| node.rect().right();
    let clips = shown.harness.query_all_by_label("plan2.mp4");
    let clip = clips.max_by(|a, b| right(a).total_cmp(&right(b)));
    clip.ok_or("plan2 absent")?.click();
    shown.harness.step();
    shown.harness.get_by_label("Édition").click();
    shown.harness.run_steps(3);
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(MENUS);
    painter.paint(&shown.harness).save(&path)
}

/// Vrai si le moniteur de la fenêtre montre une image.
fn monitored(shown: &Shown) -> bool {
    let Some(window) = shown.harness.state().as_ref() else {
        return false;
    };
    let Phase::Attached(desk) = window.review().phase() else {
        return false;
    };
    desk.monitor().shot().is_some()
}

/// Un clic sur le plus à gauche des nœuds `label` : un média se nomme
/// comme ses clips, sa ligne étant à gauche, et un calque « Titre » comme
/// le bouton qui en pose un, à droite de la barre.
fn pick(shown: &mut Shown, label: &str) -> Result<(), String> {
    let left = |node: &egui_kittest::Node<'_>| node.rect().left();
    let nodes = shown.harness.query_all_by_label(label);
    let node = nodes.min_by(|a, b| left(a).total_cmp(&left(b)));
    node.ok_or_else(|| format!("« {label} » absent"))?.click();
    shown.harness.step();
    Ok(())
}

/// Une image de 40 × 40 où `fill` couvre le carré de 10 à 30.
fn square(fill: Color32) -> Picture {
    let painter = Painter::default();
    let mut harness = Harness::builder()
        .with_size(vec2(40.0, 40.0))
        .renderer(painter.clone())
        .build_ui(move |ui| {
            let square = Rect::from_min_max(pos2(10.0, 10.0), pos2(30.0, 30.0));
            ui.painter().rect_filled(square, 0.0, fill);
        });
    harness.step();
    painter.paint(&harness)
}

#[test]
fn a_filled_square_is_painted_inside_and_nowhere_else() {
    let picture = square(Color32::RED);
    assert_eq!(picture.at(20, 20), Some([255, 0, 0]));
    assert_eq!(picture.at(5, 5), Some([0, 0, 0]));
    assert_eq!(picture.at(35, 20), Some([0, 0, 0]));
}

#[test]
fn a_translucent_square_is_painted_once_along_its_diagonal() {
    // Blanc à moitié couvrant, prémultiplié : 128 sur le fond noir. Mêlé
    // deux fois, un pixel de la diagonale vaudrait 192.
    let picture = square(Color32::from_white_alpha(128));
    let inside = picture.at(20, 21);
    assert_eq!(inside, Some([128, 128, 128]));
    for step in 12..28 {
        assert_eq!(picture.at(step, step), inside, "({step}, {step})");
    }
}
