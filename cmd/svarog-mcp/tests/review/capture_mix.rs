//! L'image du mélange (SV-413) : la voix mise en solo d'un clic sur son S,
//! son clip choisi pour que l'inspecteur montre son volume et son
//! panoramique, puis le montage lu jusqu'à ce que les vumètres bougent ;
//! ce que `just capture` écrit dans `target/captures/mixage.png`.

use std::error::Error as StdError;
use std::path::Path;
use std::time::Duration;

use egui::{Key, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use svarog_review::{Phase, SystemFont};
use svarog_timeline::Timecode;

use super::capture_timeline::filled;
use super::paint::Painter;
use super::patience::answered;
use super::shown::Shown;
use super::{Bounded, Site, montage};

/// La fenêtre capturée, en points : un écran de 1600 × 900.
const SCREEN: [f32; 2] = [1600.0, 900.0];

/// Où `just capture` dépose l'image.
const PICTURE: &str = "../../target/captures/mixage.png";

/// Ce qu'un rendu du projet de test attend au plus.
const RENDERING: Duration = Duration::from_secs(180);

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_mix_is_written_as_a_picture() -> Result<(), Box<dyn StdError>> {
    let site = Site::new("capture-mixage")?;
    if !montage::write(&site, "capture-mixage")? {
        return Ok(());
    }
    let runtime = Bounded::new()?;
    let painter = Painter::default();
    let builder = Harness::builder()
        .with_size(vec2(SCREEN[0], SCREEN[1]))
        .renderer(painter.clone());
    let mut shown = Shown::built(&site, site.server(), &runtime, builder)?;
    let album = site.dir.join("album");
    let window = shown.harness.state_mut().as_mut().ok_or("aucune fenêtre")?;
    window.keep_album(album.clone());
    svarog_review::apply(&shown.harness.ctx, SystemFont::detect()?);
    shown.until_shown("Médias")?;
    shown.until(|shown| {
        let window = shown.harness.state().as_ref();
        window.is_some_and(|window| matches!(window.review().phase(), Phase::Attached(_)))
    })?;
    under_voice(&mut shown, "Solo")?;
    answered(&mut shown)?;
    choose_clip(&mut shown, "voix.wav")?;
    // Les vumètres lisent la forme d'onde : elle est là avant la lecture.
    filled(&mut shown, &album)?;
    shown.harness.key_press(Key::Space);
    shown.until_within(RENDERING, |shown| {
        let window = shown.harness.state().as_ref();
        let at = window
            .and_then(|window| window.playing())
            .map(|(shot, _)| shot.at);
        at.is_some_and(|at| at >= Timecode::new(3, 1).unwrap_or(Timecode::ZERO))
    })?;
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(PICTURE);
    painter.paint(&shown.harness).save(&path)
}

/// Un clic sur le réglage `label` de la rangée de Voix.
fn under_voice(shown: &mut Shown, label: &str) -> Result<(), Box<dyn StdError>> {
    let row = shown
        .harness
        .get_by_label("Voix")
        .parent()
        .map(|row| row.accesskit_node().id());
    let node = shown
        .harness
        .query_all_by_label(label)
        .find(|node| node.parent().map(|row| row.accesskit_node().id()) == row)
        .ok_or(format!("pas de « {label} » sous Voix"))?;
    node.click();
    shown.harness.step();
    Ok(())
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
