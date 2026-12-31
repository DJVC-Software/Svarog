//! Les images des gestes de précision et des curseurs avec unité
//! (SV-482) : la coupe entre plan2 et plan3 roulée à la souris, sa bulle
//! ouverte pendant le glissé, et l'inspecteur de plan2 avec ses curseurs,
//! un fondu glissé ; ce que `just capture` écrit dans
//! `target/captures/roll.png` et `target/captures/curseurs.png`, et en
//! 1280 × 720 dans `curseurs-1280.png` (SV-466).

use std::error::Error as StdError;
use std::path::Path;

use egui::vec2;
use egui_kittest::kittest::Queryable;
use egui_kittest::{Harness, Node};
use svarog_review::SystemFont;

use super::capture_transform::drag;
use super::hand::press;
use super::paint::Painter;
use super::shown::Shown;
use super::{Bounded, Site, montage};

/// La fenêtre capturée, en points : un écran de 1600 × 900.
const SCREEN: [f32; 2] = [1600.0, 900.0];

/// La petite fenêtre du guide de design, en points.
const SMALL: [f32; 2] = [1280.0, 720.0];

/// Où `just capture` dépose l'image du roll.
const ROLL: &str = "../../target/captures/roll.png";

/// Où `just capture` dépose l'image des curseurs de l'inspecteur, en
/// grande puis en petite fenêtre.
const GAUGES: [(&str, &str, [f32; 2]); 2] = [
    (
        "capture-curseurs",
        "../../target/captures/curseurs.png",
        SCREEN,
    ),
    (
        "capture-curseurs-1280",
        "../../target/captures/curseurs-1280.png",
        SMALL,
    ),
];

/// La fenêtre du projet de test écrite sur `site`, de `screen` points, à la
/// police du poste, peinte par `painter` ; `None` sans ffmpeg pour écrire
/// le montage.
fn opened(
    site: &Site,
    runtime: &Bounded,
    painter: &Painter,
    screen: [f32; 2],
) -> Result<Option<Shown>, Box<dyn StdError>> {
    if !montage::write(site, "capture-roll")? {
        return Ok(None);
    }
    let builder = Harness::builder()
        .with_size(vec2(screen[0], screen[1]))
        .renderer(painter.clone());
    let mut shown = Shown::built(site, site.server(), runtime, builder)?;
    svarog_review::apply(&shown.harness.ctx, SystemFont::detect()?);
    shown.until_shown("Médias")?;
    Ok(Some(shown))
}

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_roll_and_its_bubble_are_written_as_a_picture() -> Result<(), Box<dyn StdError>> {
    let site = Site::new("capture-roll")?;
    let (runtime, painter) = (Bounded::new()?, Painter::default());
    let Some(mut shown) = opened(&site, &runtime, &painter, SCREEN)? else {
        return Ok(());
    };
    let plan2 = clip(&shown, "plan2.mp4")?.rect();
    let from = egui::pos2(plan2.right() - 1.0, plan2.center().y);
    press(&mut shown, from, &[4.0, 8.0, 12.0]);
    if shown
        .harness
        .query_by_label_contains("Rouler la coupe")
        .is_none()
    {
        return Err("la bulle du roll ne s'est pas ouverte".into());
    }
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(ROLL);
    painter.paint(&shown.harness).save(&path)
}

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_inspector_gauges_are_written_as_a_picture() -> Result<(), Box<dyn StdError>> {
    for (name, picture, size) in GAUGES {
        let site = Site::new(name)?;
        let (runtime, painter) = (Bounded::new()?, Painter::default());
        let Some(shown) = opened(&site, &runtime, &painter, size)? else {
            return Ok(());
        };
        gauged(shown, &painter, picture)?;
    }
    Ok(())
}

/// L'inspecteur de plan2 dans `shown`, un fondu et la vitesse glissés,
/// écrit dans `picture`.
fn gauged(mut shown: Shown, painter: &Painter, picture: &str) -> Result<(), Box<dyn StdError>> {
    clip(&shown, "plan2.mp4")?.click();
    for _ in 0..4 {
        shown.harness.step();
    }
    drag(&mut shown, "Fondu d'entrée (s) · curseur", 24.0)?;
    // À 150 %, plan2 raccourcit à 2 s, sur la trame : plus lent, il
    // buterait sur plan3, et à 125 % sa fin tomberait hors trame.
    drag(&mut shown, "Vitesse · curseur", 50.0)?;
    for _ in 0..4 {
        shown.harness.step();
    }
    if !shown.shows("Vitesse · curseur") {
        return Err("l'inspecteur ne montre pas ses curseurs".into());
    }
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(picture);
    painter.paint(&shown.harness).save(&path)
}

/// Le clip `label` de la timeline : le plus bas des nœuds qui le nomment,
/// la ligne de son média et l'inspecteur du clip choisi étant au-dessus.
fn clip<'s>(shown: &'s Shown, label: &'s str) -> Result<Node<'s>, String> {
    let top = |node: &Node<'_>| node.rect().top();
    let nodes = shown.harness.query_all_by_label(label);
    let node = nodes.max_by(|a, b| top(a).total_cmp(&top(b)));
    node.ok_or_else(|| format!("« {label} » absent"))
}
