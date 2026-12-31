//! L'image de l'inspecteur d'un clip réglé en son (SV-391) : plan1 choisi
//! sur la timeline du projet de test, ses fondus tapés et son volume
//! glissé dans l'inspecteur, chacun écrit par le serveur de la fenêtre et
//! relu ; ce que `just capture` écrit dans
//! `target/captures/son-du-clip.png`.

use std::error::Error as StdError;
use std::path::Path;

use egui::accesskit::Role;
use egui::vec2;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use svarog_review::SystemFont;

use super::paint::Painter;
use super::patience::{answered, patiently};
use super::shared_title::retype;
use super::shown::Shown;
use super::{Bounded, Site, montage};

/// La fenêtre capturée, en points : un écran de 1600 × 900.
const SCREEN: [f32; 2] = [1600.0, 900.0];

/// Où `just capture` dépose l'image.
const PICTURE: &str = "../../target/captures/son-du-clip.png";

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_clip_sound_is_written_as_a_picture() -> Result<(), Box<dyn StdError>> {
    let site = Site::new("capture-son")?;
    if !montage::write(&site, "capture-son")? {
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
    choose_clip(&mut shown, "plan1.mp4")?;
    patiently(&mut shown, |shown| shown.shows("Fondu d'entrée (s)"))?;
    retype(&mut shown, "Fondu d'entrée (s)", "1")?;
    retype(&mut shown, "Fondu de sortie (s)", "0,5")?;
    lower(&mut shown, 20.0)?;
    for _ in 0..3 {
        shown.harness.step();
    }
    // Relus du serveur : un refus aurait remis les champs à ce que la
    // scène portait.
    let read = |label: &str| shown.harness.get_by_label(label).value();
    assert_eq!(read("Fondu d'entrée (s)").as_deref(), Some("1"));
    assert_eq!(read("Fondu de sortie (s)").as_deref(), Some("0,5"));
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(PICTURE);
    painter.paint(&shown.harness).save(&path)
}

/// Un clic sur le clip `label` de la timeline : le plus à droite des
/// nœuds qui le nomment, la ligne de son média étant à gauche.
fn choose_clip(shown: &mut Shown, label: &str) -> Result<(), Box<dyn StdError>> {
    let left = |node: &egui_kittest::Node<'_>| node.rect().left();
    let nodes = shown.harness.query_all_by_label(label);
    let node = nodes.max_by(|a, b| left(a).total_cmp(&left(b)));
    node.ok_or_else(|| format!("« {label} » absent"))?.click();
    shown.harness.step();
    Ok(())
}

/// Le volume du clip glissé de `points` vers la gauche, puis la réponse
/// de l'écriture.
fn lower(shown: &mut Shown, points: f32) -> Result<(), Box<dyn StdError>> {
    let knob = shown
        .harness
        .query_all_by_label("Volume du clip")
        .find(|node| node.accesskit_node().role() == Role::Slider)
        .ok_or("pas de réglage du volume du clip")?;
    let from = knob.rect().center();
    shown.harness.hover_at(from);
    shown.harness.drag_at(from);
    shown.harness.step();
    shown.harness.hover_at(from - vec2(points / 2.0, 0.0));
    shown.harness.step();
    shown.harness.hover_at(from - vec2(points, 0.0));
    shown.harness.step();
    shown.harness.drop_at(from - vec2(points, 0.0));
    shown.harness.step();
    answered(shown)?;
    Ok(())
}
