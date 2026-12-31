//! Le masque d'un clip sur le moniteur (SV-447) : son contour, rectangle
//! ou ellipse, dessiné sur l'image du clip, et la poignée de son centre,
//! qui le déplace.
//!
//! **Le même geste que le cadre** (`rig.rs`) : rien ne part pendant le
//! glissé, le contour suit le pointeur ; au relâchement, un seul
//! `set_clip { mask }`, le masque entier, dont un centre animé prend
//! l'image clé de la tête de lecture ; Échap abandonne.
//!
//! **La poignée passe devant le cadre** : posée après lui, egui la
//! préfère sous le pointeur, et glisser le centre du masque ne déplace
//! pas le clip.

use egui::{Color32, Id, Key, Pos2, Rect, Sense, Shape, Stroke, Ui, Vec2, vec2};
use svarog_timeline::{Level, Mask, Shape as Form, Share, Timecode};

use super::super::inspector::rounded;
use super::super::timeline::labeled;
use super::outline::{Outline, REACH};
use super::rig::{Framed, pose_at};
use super::stage::Stage;
use crate::domain::{Edit, ItemId};
use crate::look::ACCENT;

/// Le libellé de la poignée, que le harnais et un lecteur d'écran
/// trouvent.
pub(in crate::window) const CENTER: &str = "Centre du masque";

/// Le trait sombre sous le contour, comme celui du cadre.
const SHADE: Color32 = Color32::from_black_alpha(150);

/// Le glissé du centre, gardé d'une image à l'autre.
#[derive(Debug, Default)]
pub(super) struct Veil {
    /// Le clip, le centre au départ, le point de départ, le centre à cette
    /// image.
    held: Option<(ItemId, Vec2, Pos2, Vec2)>,
}

impl Veil {
    /// Le masque de `framed` dessiné sur `stage` ; l'écriture que le
    /// relâchement de sa poignée demande.
    pub(super) fn show(&mut self, ui: &Ui, stage: &Stage, framed: &Framed<'_>) -> Option<Edit> {
        let block = framed.block;
        let mask = block.video_effects.as_ref()?.mask.as_ref()?;
        if self
            .held
            .as_ref()
            .is_some_and(|(clip, ..)| *clip != block.id)
        {
            self.held = None;
        }
        let outline = Outline::of(pose_at(block, framed.offset), stage);
        let center = self
            .held
            .as_ref()
            .map_or_else(|| center_at(mask, framed.offset), |held| held.3);
        paint(ui, (&outline, mask, framed.offset), center);
        let knob = Rect::from_center_size(outline.at_share(center), vec2(REACH, REACH) * 2.5);
        let id = Id::new(("masque", &block.id));
        let sense = if framed.open {
            Sense::drag()
        } else {
            Sense::hover()
        };
        let response = ui.interact(knob, id, sense);
        labeled(ui, id.with("nom"), knob, CENTER);
        if response.drag_started() {
            let origin = ui.input(|input| input.pointer.press_origin());
            self.held = origin.map(|origin| (block.id.clone(), center, origin, center));
        }
        self.follow(ui, &outline, (mask, framed))
    }

    /// Le centre suit le pointeur ; au relâchement, le masque déplacé.
    fn follow(
        &mut self,
        ui: &Ui,
        outline: &Outline,
        (mask, framed): (&Mask, &Framed<'_>),
    ) -> Option<Edit> {
        let (_, from, origin, now) = self.held.as_mut()?;
        let (escape, at, down) = ui.input(|input| {
            let pointer = &input.pointer;
            (
                input.key_pressed(Key::Escape),
                pointer.interact_pos(),
                pointer.primary_down(),
            )
        });
        if escape {
            self.held = None;
            return None;
        }
        if let Some(at) = at {
            let moved = outline.share_of(at) - outline.share_of(*origin);
            *now = (*from + moved).clamp(Vec2::ZERO, vec2(100.0, 100.0));
        }
        if down {
            return None;
        }
        let (clip, _, _, now) = self.held.take()?;
        let moved = moved(mask, framed.offset, now);
        Edit::mask(framed.scene, &clip, Some(moved))
    }
}

/// Le centre de `mask` à `offset`, en centièmes.
fn center_at(mask: &Mask, offset: Timecode) -> Vec2 {
    let at = |share: &Share| {
        share
            .at(offset)
            .map_or(50.0, |level| hundredths(level.value()))
    };
    vec2(at(&mask.x), at(&mask.y))
}

/// `mask` dont le centre vaut `center` à `offset`, image clé de l'instant
/// pour une mesure animée.
fn moved(mask: &Mask, offset: Timecode, center: Vec2) -> Mask {
    let level = |value: f32| Level::new(rounded(value));
    let mut moved = mask.clone();
    if let (Ok(x), Ok(y)) = (level(center.x), level(center.y)) {
        moved.x = mask.x.set_at(offset, x);
        moved.y = mask.y.set_at(offset, y);
    }
    moved
}

/// Le contour de `mask` centré en `center`, et sa poignée.
fn paint(ui: &Ui, (outline, mask, offset): (&Outline, &Mask, Timecode), center: Vec2) {
    let size = |share: &Share| {
        share
            .at(offset)
            .map_or(50.0, |level| hundredths(level.value()))
    };
    let half = vec2(size(&mask.width), size(&mask.height)) / 2.0;
    let points: Vec<Pos2> = match mask.shape {
        Form::Rectangle => [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
            .map(|(x, y)| outline.at_share(center + vec2(x * half.x, y * half.y)))
            .to_vec(),
        Form::Ellipse => (0..48u8)
            .map(|step| {
                let angle = f32::from(step) * std::f32::consts::TAU / 48.0;
                outline.at_share(center + vec2(angle.cos() * half.x, angle.sin() * half.y))
            })
            .collect(),
    };
    let painter = ui.painter();
    painter.add(Shape::closed_line(points.clone(), Stroke::new(3.0, SHADE)));
    painter.add(Shape::closed_line(points, Stroke::new(1.5, ACCENT)));
    let knob = outline.at_share(center);
    painter.circle(knob, 5.5, Color32::from_gray(16), Stroke::new(2.0, ACCENT));
}

/// `value` centièmes, en flottant d'écran.
#[expect(clippy::cast_precision_loss, reason = "des centièmes, de 0 à 100")]
fn hundredths(value: i32) -> f32 {
    value as f32
}
