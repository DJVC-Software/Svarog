//! L'image du moniteur qui montre le cadre d'un clip pris à la souris
//! (SV-402) : plan1 choisi sous la tête de lecture, réduit par un coin,
//! déplacé par l'intérieur et tourné par la poignée du dessus, chaque
//! geste écrit par le serveur de la fenêtre et relu ; puis l'image que le
//! serveur rend du montage transformé, le cadre et ses poignées par-dessus.
//! Ce que `just capture` écrit dans `target/captures/poignees.png`.

use std::error::Error as StdError;
use std::path::Path;

use egui::{Pos2, Rect, Vec2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use svarog_review::SystemFont;

use super::capture_transform::{choose_clip, shots};
use super::paint::Painter;
use super::patience::{answered, patiently};
use super::shown::Shown;
use super::{Bounded, Site, montage};

/// Le nœud de l'intérieur du cadre.
const BODY: &str = "Cadre du clip";

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_monitor_handles_are_written_as_a_picture() -> Result<(), Box<dyn StdError>> {
    let site = Site::new("capture-poignees")?;
    if !montage::write(&site, "capture-poignees")? {
        return Ok(());
    }
    let runtime = Bounded::new()?;
    let painter = Painter::default();
    let builder = Harness::builder()
        .with_size(vec2(1600.0, 900.0))
        .renderer(painter.clone());
    let mut shown = Shown::built(&site, site.server(), &runtime, builder)?;
    svarog_review::apply(&shown.harness.ctx, SystemFont::detect()?);
    shown.until_shown("Médias")?;
    patiently(&mut shown, |shown| shots(shown) > 0)?;
    choose_clip(&mut shown, "plan1.mp4")?;
    patiently(&mut shown, |shown| shown.shows(BODY))?;
    // L'inspecteur du clip choisi élargit son panneau à l'image suivante :
    // le moniteur, et le cadre, ne sont à leur place qu'après.
    for _ in 0..3 {
        shown.harness.step();
    }
    let (center, corner) = (
        place(&shown, BODY)?.center(),
        place(&shown, "Coin bas droit")?.center(),
    );
    drag(&mut shown, corner, center + (corner - center) * 0.6)?;
    let center = place(&shown, BODY)?.center();
    drag(&mut shown, center, center + vec2(150.0, 60.0))?;
    let (center, knob) = (
        place(&shown, BODY)?.center(),
        place(&shown, "Rotation du clip")?.center(),
    );
    drag(&mut shown, knob, center + turned(knob - center, 12.0))?;
    let before = shots(&shown);
    patiently(&mut shown, |shown| shots(shown) > before)?;
    answered(&mut shown)?;
    for _ in 0..3 {
        shown.harness.step();
    }
    let picture = "../../target/captures/poignees.png";
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(picture);
    painter.paint(&shown.harness).save(&path)
}

/// La place du nœud `label`.
fn place(shown: &Shown, label: &str) -> Result<Rect, String> {
    let node = shown.harness.query_by_label(label);
    Ok(node.ok_or(format!("pas de « {label} »"))?.rect())
}

/// `vector` tourné de `degrees` dans le sens horaire de l'écran.
fn turned(vector: Vec2, degrees: f32) -> Vec2 {
    let (sin, cos) = degrees.to_radians().sin_cos();
    vec2(
        vector.x * cos - vector.y * sin,
        vector.x * sin + vector.y * cos,
    )
}

/// Un glissé de `from` à `to`, puis la réponse de l'écriture.
fn drag(shown: &mut Shown, from: Pos2, to: Pos2) -> Result<(), Box<dyn StdError>> {
    answered(shown)?;
    shown.harness.hover_at(from);
    shown.harness.drag_at(from);
    shown.harness.step();
    shown.harness.hover_at(from + (to - from) / 2.0);
    shown.harness.step();
    shown.harness.hover_at(to);
    shown.harness.step();
    shown.harness.drop_at(to);
    shown.harness.step();
    answered(shown)?;
    Ok(())
}
