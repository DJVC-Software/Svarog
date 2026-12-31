//! Le geste d'un texte sur le moniteur (SV-426) : un calque choisi sous
//! la tête de lecture montre son bloc ; il se déplace en le prenant, se
//! grandit par son coin bas droit, et se récrit d'un double-clic.
//!
//! **Rien ne part pendant le glissé**, comme pour le cadre d'un clip
//! (`rig.rs`) : au relâchement, un seul `update` de la position et du
//! corps ; Échap abandonne. Le déplacement s'aimante au milieu du cadre et
//! à ses marges sûres (`block.rs`), dont les repères se dessinent.
//!
//! **Le texte se tape sur l'image** : un champ prend la place du bloc ;
//! Entrée ou un clic ailleurs le valide en un seul `update` du texte,
//! Échap l'abandonne.

use egui::{
    Area, FontId, Id, Key, Order, Pos2, Rect, Sense, TextEdit, Ui, WidgetInfo, WidgetType, vec2,
};
use svarog_timeline::TrackKind;

use super::block::{self, Guide};
use super::sketch::{KNOB, fraction, paint, position};
use super::stage::Stage;
use super::{Feed, Screen, chosen};
use crate::domain::Desk;
use crate::domain::{Block, Edit, ItemId, Scene, Title};

/// Le nom du bloc d'un texte sur le moniteur.
pub(in crate::window) const BODY: &str = "Bloc du texte";
/// Le nom de sa poignée de coin.
pub(in crate::window) const CORNER: &str = "Coin du texte";
/// L'aimant des repères, en points de l'écran.
const PULL: f32 = 8.0;
/// L'identifiant du champ tapé sur l'image.
const FIELD: &str = "champ du texte sur l'image";
/// Le délai d'un double-clic, en secondes.
const TWICE: f64 = 0.5;
/// Le plus petit et le plus grand corps qu'un geste pose.
const SIZES: (f32, f32) = (8.0, 600.0);

/// Le geste d'un texte, gardé d'une image à l'autre.
#[derive(Debug, Default)]
pub(super) struct Lettering {
    held: Option<Held>,
    /// Le bloc et le corps relâchés, tant que leur réponse n'est pas venue.
    pending: Option<(ItemId, Rect, u16)>,
    /// Le texte que l'on tape sur l'image, et vrai une fois le champ pris.
    typing: Option<(ItemId, String, bool)>,
    /// L'instant du dernier clic sur le bloc, en secondes d'egui.
    clicked: Option<f64>,
}

/// Un glissé tenu : le calque, s'il tient le coin, où il a commencé, et
/// le bloc et le corps de départ et d'à présent, en pixels du cadre.
#[derive(Debug)]
struct Held {
    layer: ItemId,
    corner: bool,
    origin: Pos2,
    from: (Rect, u16),
    now: (Rect, u16),
    guides: Vec<Guide>,
}

/// Le texte dont le moniteur montre le bloc.
pub(super) struct Lettered<'a> {
    pub(super) scene: &'a Scene,
    pub(super) block: &'a Block,
    pub(super) title: &'a Title,
    /// Vrai si le bloc se prend : piste ouverte, rien en vol.
    pub(super) open: bool,
    pub(super) busy: bool,
}

impl Lettering {
    /// Le bloc de `lettered` posé sur `stage` ; l'écriture qu'un geste
    /// demande.
    pub(super) fn show(&mut self, ui: &Ui, stage: &Stage, lettered: &Lettered<'_>) -> Option<Edit> {
        let id = &lettered.block.id;
        if !lettered.busy {
            self.pending = None;
        }
        if self.held.as_ref().is_some_and(|held| held.layer != *id) {
            self.held = None;
        }
        if self.typing.as_ref().is_some_and(|(layer, ..)| layer != id) {
            self.typing = None;
        }
        let (rect, size) = self.shown(stage, lettered);
        let on_screen = Rect::from_min_max(stage.screen_of(rect.min), stage.screen_of(rect.max));
        if self.typing.is_some() {
            return self.type_in(ui, (on_screen, size, stage.zoom()), lettered);
        }
        self.grip(ui, (stage, on_screen), lettered);
        let edit = self.follow(ui, stage, lettered);
        let guides = self.held.as_ref().map_or(&[][..], |held| &held.guides);
        paint(ui, stage, (on_screen, guides), lettered.open);
        edit
    }

    /// Le bloc et le corps que le moniteur montre : ceux du geste, ceux
    /// relâchés qui attendent, ou ceux de la scène.
    fn shown(&self, stage: &Stage, lettered: &Lettered<'_>) -> (Rect, u16) {
        if let Some(held) = &self.held {
            return held.now;
        }
        let pending = self.pending.as_ref();
        if let Some((_, rect, size)) = pending.filter(|(layer, ..)| *layer == lettered.block.id) {
            return (*rect, *size);
        }
        let title = lettered.title;
        let extent = stage.extent();
        let at = Pos2::new(
            fraction(title.position.0) * extent.x,
            fraction(title.position.1) * extent.y,
        );
        let content = &lettered.block.label;
        let size = title.knobs.size;
        (block::block(content, size, (title.anchor, at)), size)
    }

    /// Le bloc `on_screen` pris au pointeur : un double-clic y ouvre le
    /// champ, un glissé du coin ou du bloc commence un geste.
    fn grip(&mut self, ui: &Ui, (stage, on_screen): (&Stage, Rect), lettered: &Lettered<'_>) {
        if !lettered.open {
            return;
        }
        let sense = Sense::click_and_drag();
        let corner = Rect::from_center_size(on_screen.max, vec2(KNOB, KNOB));
        // Le coin après le bloc : le dernier pris est le premier servi.
        let body = ui.interact(on_screen, Id::new("bloc du texte"), sense);
        body.widget_info(|| WidgetInfo::labeled(WidgetType::Other, true, BODY));
        let knob = ui.interact(corner, Id::new("coin du texte"), sense);
        knob.widget_info(|| WidgetInfo::labeled(WidgetType::Other, true, CORNER));
        if self.twice(ui, body.clicked()) {
            let content = lettered.block.label.clone();
            self.typing = Some((lettered.block.id.clone(), content, false));
            return;
        }
        let origin = ui.input(|input| input.pointer.press_origin());
        let (Some(origin), true) = (origin, knob.drag_started() || body.drag_started()) else {
            return;
        };
        let start = self.shown(stage, lettered);
        self.held = Some(Held {
            layer: lettered.block.id.clone(),
            corner: knob.drag_started(),
            origin: stage.pixel_of(origin),
            from: start,
            now: start,
            guides: Vec::new(),
        });
    }

    /// Vrai si `clicked` est le second clic d'un double-clic : le premier
    /// tombé il y a moins de `TWICE` secondes. Compté ici plutôt que par
    /// egui, dont le double-clic d'un bloc qui se glisse aussi ne se lit
    /// pas toujours.
    fn twice(&mut self, ui: &Ui, clicked: bool) -> bool {
        if !clicked {
            return false;
        }
        let now = ui.input(|input| input.time);
        let twice = self.clicked.is_some_and(|before| now - before < TWICE);
        self.clicked = (!twice).then_some(now);
        twice
    }

    /// Le glissé suit le pointeur ; Échap l'abandonne ; au relâchement,
    /// l'écriture de la position et du corps.
    fn follow(&mut self, ui: &Ui, stage: &Stage, lettered: &Lettered<'_>) -> Option<Edit> {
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
        let held = self.held.as_mut()?;
        if let Some(at) = at {
            pull(held, stage, (stage.pixel_of(at), lettered.title));
        }
        if down {
            return None;
        }
        let held = self.held.take()?;
        let (rect, size) = held.now;
        let point = block::anchored(rect, lettered.title.anchor);
        let position = position(point, stage)?;
        let edit = Edit::reframe(lettered.scene, &held.layer, position, size)?;
        self.pending = Some((held.layer, rect, size));
        Some(edit)
    }

    /// Le champ posé sur le bloc ; à sa validation, l'écriture du texte.
    fn type_in(
        &mut self,
        ui: &Ui,
        (on_screen, size, zoom): (Rect, u16, f32),
        lettered: &Lettered<'_>,
    ) -> Option<Edit> {
        let (_, text, taken) = self.typing.as_mut()?;
        let font = FontId::proportional((f32::from(size) * zoom).max(12.0));
        let width = on_screen.width().max(120.0);
        let field = Area::new(Id::new("texte tapé"))
            .order(Order::Foreground)
            .fixed_pos(on_screen.min)
            .show(ui.ctx(), |ui| {
                let edit = TextEdit::singleline(text).id(Id::new(FIELD));
                ui.add(edit.font(font).desired_width(width))
            })
            .inner;
        if !*taken {
            field.request_focus();
            *taken = true;
            return None;
        }
        if ui.input(|input| input.key_pressed(Key::Escape)) {
            self.typing = None;
            return None;
        }
        if !field.lost_focus() {
            return None;
        }
        let (layer, text, _) = self.typing.take()?;
        Edit::retext(lettered.scene, &layer, &text)
    }
}

/// `held` mené au pixel `at` : le coin grandit le bloc autour de son
/// ancre, le bloc se déplace et s'aimante.
fn pull(held: &mut Held, stage: &Stage, (at, title): (Pos2, &Title)) {
    let (from, size) = held.from;
    if held.corner {
        let anchor = block::anchored(from, title.anchor);
        let reach = (from.max - anchor).length().max(1.0);
        let wanted = f32::from(size) * (at - anchor).length() / reach;
        let body = wanted.round().clamp(SIZES.0, SIZES.1);
        let scale = body / f32::from(size.max(1));
        let rect = Rect::from_min_max(
            anchor + (from.min - anchor) * scale,
            anchor + (from.max - anchor) * scale,
        );
        held.now = (rect, body_of(body));
        return;
    }
    let moved = from.translate(at - held.origin);
    let (rect, guides) = block::snapped(moved, stage.extent(), PULL / stage.zoom());
    held.now = (rect, size);
    held.guides = guides;
}

/// Un corps borné à `SIZES`, en entier.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "un corps arrondi et borné à SIZES, dans l'étendue d'un u16"
)]
fn body_of(body: f32) -> u16 {
    body as u16
}

/// Le texte choisi, s'il est sous la tête de lecture et que la scène lit
/// son habillage, posé dans `inner` ; l'écriture que son geste demande
/// (SV-426).
pub(super) fn found(
    ui: &Ui,
    desk: &Desk,
    screen: &mut Screen,
    (inner, feed): (Rect, &Feed<'_>),
) -> Option<Edit> {
    let scene = desk.scene();
    let (locked, block) = scene
        .lanes()
        .iter()
        .filter(|lane| lane.kind == TrackKind::Text)
        .find_map(|lane| Some((lane.locked, chosen(lane.layers.items(), feed)?)))?;
    let lettered = Lettered {
        scene,
        block,
        title: block.title.as_ref()?,
        open: feed.free && !locked,
        busy: desk.busy(),
    };
    let stage = Stage::fitted(inner, scene.facts().resolution);
    screen.lettering.show(ui, &stage, &lettered)
}
