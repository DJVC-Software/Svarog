//! Les images de ce que la main a gagné au clavier et à la souris : l'aide
//! des raccourcis ouverte sur la fenêtre du projet de test (SV-398), et
//! deux clips choisis ensemble, le menu du clic droit ouvert sur l'un
//! (SV-399), le menu de plan2 et ses fondus (SV-400), plan3 et la voix
//! glissés ensemble (SV-404) ; ce que `just capture` écrit dans
//! `target/captures/raccourcis.png`, `target/captures/selection.png`,
//! `target/captures/fondu.png` et `target/captures/glisse-selection.png`.

use std::error::Error as StdError;
use std::path::Path;

use egui::{Modifiers, vec2};
use egui_kittest::kittest::Queryable;
use egui_kittest::{Harness, Node};
use svarog_review::SystemFont;

use super::hand::press;
use super::paint::Painter;
use super::shown::Shown;
use super::{Bounded, Site, montage};

/// La fenêtre capturée, en points : un écran de 1600 × 900.
const SCREEN: [f32; 2] = [1600.0, 900.0];

/// Où `just capture` dépose l'image de l'aide des raccourcis.
const HELP: &str = "../../target/captures/raccourcis.png";

/// Où `just capture` dépose l'image de la sélection et de son menu.
const SELECTION: &str = "../../target/captures/selection.png";

/// Où `just capture` dépose l'image de deux clips choisis glissés ensemble.
const FLOCK: &str = "../../target/captures/glisse-selection.png";

/// Où `just capture` dépose l'image du menu de plan2 et de ses fondus.
const FADE: &str = "../../target/captures/fondu.png";

/// La fenêtre du projet de test écrite sur `site`, à la police du poste,
/// peinte par `painter` ; `None` sans ffmpeg pour écrire le montage.
fn opened(
    site: &Site,
    runtime: &Bounded,
    painter: &Painter,
) -> Result<Option<Shown>, Box<dyn StdError>> {
    if !montage::write(site, "capture-main")? {
        return Ok(None);
    }
    let builder = Harness::builder()
        .with_size(vec2(SCREEN[0], SCREEN[1]))
        .renderer(painter.clone());
    let mut shown = Shown::built(site, site.server(), runtime, builder)?;
    svarog_review::apply(&shown.harness.ctx, SystemFont::detect()?);
    shown.until_shown("Médias")?;
    Ok(Some(shown))
}

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_shortcut_help_is_written_as_a_picture() -> Result<(), Box<dyn StdError>> {
    let site = Site::new("capture-raccourcis")?;
    let (runtime, painter) = (Bounded::new()?, Painter::default());
    let Some(mut shown) = opened(&site, &runtime, &painter)? else {
        return Ok(());
    };
    shown.harness.get_by_label("?").click();
    // La police posée se charge à l'image suivante, et le panneau se met
    // en page sur ses mesures.
    for _ in 0..4 {
        shown.harness.step();
    }
    if !shown.shows("Raccourcis") {
        return Err("l'aide ne s'est pas ouverte".into());
    }
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(HELP);
    painter.paint(&shown.harness).save(&path)
}

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_selection_and_its_menu_are_written_as_a_picture() -> Result<(), Box<dyn StdError>> {
    let site = Site::new("capture-selection")?;
    let (runtime, painter) = (Bounded::new()?, Painter::default());
    let Some(mut shown) = opened(&site, &runtime, &painter)? else {
        return Ok(());
    };
    clip(&shown, "plan1.mp4")?.click();
    shown.harness.step();
    clip(&shown, "voix.wav")?.click_modifiers(Modifiers::SHIFT);
    shown.harness.step();
    clip(&shown, "voix.wav")?.click_secondary();
    for _ in 0..4 {
        shown.harness.step();
    }
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(SELECTION);
    painter.paint(&shown.harness).save(&path)?;
    if !shown.shows("Copier Ctrl+C") {
        return Err("le menu ne s'est pas ouvert".into());
    }
    Ok(())
}

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_fade_entries_of_the_menu_are_written_as_a_picture() -> Result<(), Box<dyn StdError>> {
    let site = Site::new("capture-fondu")?;
    let (runtime, painter) = (Bounded::new()?, Painter::default());
    let Some(mut shown) = opened(&site, &runtime, &painter)? else {
        return Ok(());
    };
    clip(&shown, "plan2.mp4")?.click_secondary();
    for _ in 0..4 {
        shown.harness.step();
    }
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(FADE);
    painter.paint(&shown.harness).save(&path)?;
    if !shown.shows("Retirer le fondu avec le précédent") {
        return Err("le menu n'offre pas ses fondus".into());
    }
    Ok(())
}

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_selection_dragged_together_is_written_as_a_picture() -> Result<(), Box<dyn StdError>> {
    let site = Site::new("capture-glisse")?;
    let (runtime, painter) = (Bounded::new()?, Painter::default());
    let Some(mut shown) = opened(&site, &runtime, &painter)? else {
        return Ok(());
    };
    clip(&shown, "plan3.mp4")?.click();
    shown.harness.step();
    clip(&shown, "voix.wav")?.click_modifiers(Modifiers::SHIFT);
    shown.harness.step();
    let from = clip(&shown, "plan3.mp4")?.rect().center();
    press(&mut shown, from, &[20.0, 40.0, 80.0]);
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(FLOCK);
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
