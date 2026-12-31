//! L'image des effets et de l'équilibre du son d'un clip (SV-414) : plan1
//! choisi, normalisé à −14 LUFS par le serveur de la fenêtre, sa piste
//! mise à baisser sous la voix, ses graves, ses aigus, sa compression et
//! son débruitage glissés, la voix claire mise ; les cartes de l'image
//! repliées pour que l'Audio et les Effets audio se voient ensemble. Ce
//! que `just capture` écrit dans `target/captures/effets-son.png`.

use std::error::Error as StdError;
use std::path::Path;

use egui::accesskit::Role;
use egui::vec2;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use svarog_review::SystemFont;

use super::paint::Painter;
use super::patience::{answered, patiently};
use super::shown::Shown;
use super::{Bounded, Site, montage};

/// La fenêtre capturée, en points : un écran de 1600 × 900.
const SCREEN: [f32; 2] = [1600.0, 900.0];

/// Où `just capture` dépose l'image.
const PICTURE: &str = "../../target/captures/effets-son.png";

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_clip_sound_effects_are_written_as_a_picture() -> Result<(), Box<dyn StdError>> {
    let site = Site::new("capture-effets")?;
    if !montage::write(&site, "capture-effets")? {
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
    patiently(&mut shown, |shown| shown.shows("Effets audio"))?;
    for card in ["Clip", "Transformation", "Couleur"] {
        click(&mut shown, Role::Button, card)?;
    }
    click(&mut shown, Role::Button, "Normaliser")?;
    answered(&mut shown)?;
    shown.harness.get_by_role(Role::ComboBox).click();
    shown.harness.run_steps(2);
    let voice = shown.harness.query_all_by_label("Voix").next_back();
    voice.ok_or("pas de choix Voix")?.click();
    shown.harness.step();
    answered(&mut shown)?;
    for (label, points) in [
        ("Graves", 40.0),
        ("Aigus", 20.0),
        ("Compression", 80.0),
        ("Débruitage", 40.0),
    ] {
        drag(&mut shown, label, points)?;
    }
    click(&mut shown, Role::Button, "Désactivée")?;
    answered(&mut shown)?;
    for _ in 0..3 {
        shown.harness.step();
    }
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(PICTURE);
    painter.paint(&shown.harness).save(&path)
}

/// Un clic sur le nœud `label` de rôle `role`, amené dans la vue.
fn click(shown: &mut Shown, role: Role, label: &str) -> Result<(), Box<dyn StdError>> {
    let node = shown
        .harness
        .query_all_by_label(label)
        .rfind(|node| node.accesskit_node().role() == role);
    let node = node.ok_or_else(|| format!("« {label} » absent"))?;
    node.scroll_to_me();
    shown.harness.run_steps(10);
    let node = shown
        .harness
        .query_all_by_label(label)
        .rfind(|node| node.accesskit_node().role() == role);
    node.ok_or_else(|| format!("« {label} » absent"))?.click();
    shown.harness.run_steps(2);
    Ok(())
}

/// Le réglage `label` glissé de `points` vers la droite, puis la réponse
/// de l'écriture.
fn drag(shown: &mut Shown, label: &str, points: f32) -> Result<(), Box<dyn StdError>> {
    let slider = |shown: &Shown| {
        let mut nodes = shown.harness.query_all_by_label(label);
        let node = nodes.rfind(|node| node.accesskit_node().role() == Role::Slider);
        node.map(|node| node.rect().center())
    };
    let from = slider(shown).ok_or_else(|| format!("pas de réglage {label}"))?;
    shown.harness.hover_at(from);
    shown.harness.drag_at(from);
    shown.harness.step();
    for step in 1..=4 {
        #[expect(clippy::cast_precision_loss, reason = "quatre pas")]
        let at = from + vec2(points * step as f32 / 4.0, 0.0);
        shown.harness.hover_at(at);
        shown.harness.step();
    }
    shown.harness.drop_at(from + vec2(points, 0.0));
    shown.harness.step();
    answered(shown)?;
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
