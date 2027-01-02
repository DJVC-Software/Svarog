//! L'image de l'inspecteur d'un clip réglé et du moniteur qui le montre :
//! plan1 choisi sur la timeline du projet de test, des réglages glissés
//! dans la section « Transformation » (SV-396) ou « Couleur » (SV-397),
//! chacun écrit par le serveur de la fenêtre et relu ; puis l'image que
//! le serveur rend du montage réglé. Ce que `just capture` écrit dans
//! `target/captures/transformation.png`, `couleur.png`, `effets.png`
//! (SV-446) et `masque.png` (SV-447).

use std::error::Error as StdError;
use std::path::Path;

use egui::accesskit::Role;
use egui::vec2;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use svarog_review::{Phase, SystemFont};

use super::paint::Painter;
use super::patience::{answered, patiently};
use super::shown::Shown;
use super::{Bounded, Site, montage};

/// La largeur de la fenêtre capturée, en points : celle d'un écran de
/// 1600 × 900.
const WIDTH: f32 = 1600.0;

/// Un réglage glissé : son libellé, les points glissés vers la droite, et
/// la valeur que le serveur doit en relire.
type Gesture = (&'static str, f32, f64);

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_clip_transform_is_written_as_a_picture() -> Result<(), Box<dyn StdError>> {
    let gestures = [
        ("Échelle", -40.0, 60.0),
        ("Position X", 60.0, 120.0),
        ("Rotation", 20.0, 20.0),
        ("Opacité", -20.0, 80.0),
    ];
    captured("transformation", 900.0, &[], &gestures)
}

/// La section « Couleur » sous la transformation : un écran plus haut
/// pour la montrer sans défiler, l'en-tête et les cartes de l'inspecteur
/// (SV-410) compris.
#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_clip_color_is_written_as_a_picture() -> Result<(), Box<dyn StdError>> {
    let gestures = [
        ("Saturation", -60.0, 40.0),
        ("Température", -100.0, 4500.0),
        ("Contraste", 30.0, 130.0),
    ];
    captured("couleur", 1500.0, &[], &gestures)
}

/// La carte « Effets » (SV-446) sous la couleur : flou, vignette et noir
/// et blanc, et le moniteur qui les montre.
#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_clip_picture_effects_are_written_as_a_picture() -> Result<(), Box<dyn StdError>> {
    let gestures = [
        ("Flou", 20.0, 10.0),
        ("Vignette", 120.0, 60.0),
        ("Noir et blanc", 160.0, 80.0),
    ];
    captured("effets", 1900.0, &[], &gestures)
}

/// Les cartes « Incrustation » et « Masque » (SV-447) : un fond vert posé
/// d'un bouton, une ellipse élargie au contour adouci, et le moniteur qui
/// la dessine et la rend.
#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_clip_key_and_mask_are_written_as_a_picture() -> Result<(), Box<dyn StdError>> {
    let gestures = [("Largeur", 40.0, 60.0), ("Contour adouci", 60.0, 30.0)];
    captured("masque", 2400.0, &["Vert", "Ellipse"], &gestures)
}

/// plan1 dont les boutons `buttons` sont cliqués, puis réglé par
/// `gestures`, chacun relu ; puis l'image de la fenêtre haute de `height`
/// points, écrite dans `target/captures/{name}.png`.
fn captured(
    name: &str,
    height: f32,
    buttons: &[&str],
    gestures: &[Gesture],
) -> Result<(), Box<dyn StdError>> {
    let site = Site::new(&format!("capture-{name}"))?;
    if !montage::write(&site, &format!("capture-{name}"))? {
        return Ok(());
    }
    let runtime = Bounded::new()?;
    let painter = Painter::default();
    let builder = Harness::builder()
        .with_size(vec2(WIDTH, height))
        .renderer(painter.clone());
    let mut shown = Shown::built(&site, site.server(), &runtime, builder)?;
    svarog_review::apply(&shown.harness.ctx, SystemFont::detect()?);
    shown.until_shown("Médias")?;
    patiently(&mut shown, |shown| shots(shown) > 0)?;
    choose_clip(&mut shown, "plan1.mp4")?;
    patiently(&mut shown, |shown| shown.shows("Transformation"))?;
    for label in buttons {
        answered(&mut shown)?;
        let button = shown.harness.query_by_label(label);
        button.ok_or_else(|| format!("« {label} » absent"))?.click();
        shown.harness.step();
    }
    for (label, points, _) in gestures {
        drag(&mut shown, label, *points)?;
    }
    // Relus du serveur : un refus aurait remis chaque réglage à ce que la
    // scène portait.
    for (label, _, expected) in gestures {
        let read = value(&shown, label)?;
        assert!((read - expected).abs() < 0.5, "{label} : {read}");
    }
    let before = shots(&shown);
    patiently(&mut shown, |shown| shots(shown) > before)?;
    answered(&mut shown)?;
    for _ in 0..3 {
        shown.harness.step();
    }
    let picture = format!("../../target/captures/{name}.png");
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(picture);
    painter.paint(&shown.harness).save(&path)
}

/// Les images que le moniteur de la fenêtre a reçues.
pub(super) fn shots(shown: &Shown) -> u64 {
    let Some(window) = shown.harness.state().as_ref() else {
        return 0;
    };
    let Phase::Attached(desk) = window.review().phase() else {
        return 0;
    };
    desk.monitor().shot().map_or(0, |(_, rank)| rank)
}

/// Un clic sur le clip `label` de la timeline : le plus à droite des
/// nœuds qui le nomment, la ligne de son média étant à gauche.
pub(super) fn choose_clip(shown: &mut Shown, label: &str) -> Result<(), Box<dyn StdError>> {
    let left = |node: &egui_kittest::Node<'_>| node.rect().left();
    let nodes = shown.harness.query_all_by_label(label);
    let node = nodes.max_by(|a, b| left(a).total_cmp(&left(b)));
    node.ok_or_else(|| format!("« {label} » absent"))?.click();
    shown.harness.step();
    Ok(())
}

/// La place du réglage `label`, et la valeur qu'il
/// montre.
fn dial(shown: &Shown, label: &str) -> Result<(egui::Rect, Option<f64>), String> {
    shown
        .harness
        .query_all_by_label(label)
        .find(|node| node.accesskit_node().role() == Role::Slider)
        .map(|node| (node.rect(), node.accesskit_node().numeric_value()))
        .ok_or_else(|| format!("pas de réglage « {label} »"))
}

/// La valeur que le réglage `label` montre.
pub(super) fn value(shown: &Shown, label: &str) -> Result<f64, Box<dyn StdError>> {
    Ok(dial(shown, label)?.1.ok_or("sans valeur")?)
}

/// Le réglage `label` amené dans la vue, puis glissé de `points` vers la
/// droite, une fois la fenêtre libre ; puis la réponse de l'écriture.
pub(super) fn drag(shown: &mut Shown, label: &str, points: f32) -> Result<(), Box<dyn StdError>> {
    // Un réglage ne prend le pointeur qu'une fois l'appel en vol répondu.
    answered(shown)?;
    // L'inspecteur défile : sous son bord, un réglage a sa place mais ne
    // reçoit aucun glissé (le suivi du sujet et le punch-in de SV-502 ont
    // poussé la température sous l'écran de 1500 points).
    let slider = shown
        .harness
        .query_all_by_label(label)
        .find(|node| node.accesskit_node().role() == Role::Slider);
    slider
        .ok_or_else(|| format!("pas de réglage « {label} »"))?
        .scroll_to_me();
    shown.harness.run_steps(10);
    let from = dial(shown, label)?.0.center();
    shown.harness.hover_at(from);
    shown.harness.drag_at(from);
    shown.harness.step();
    shown.harness.hover_at(from + vec2(points / 2.0, 0.0));
    shown.harness.step();
    shown.harness.hover_at(from + vec2(points, 0.0));
    shown.harness.step();
    shown.harness.drop_at(from + vec2(points, 0.0));
    shown.harness.step();
    answered(shown)?;
    Ok(())
}
