//! Le panneau « Transitions » (SV-444), sous son onglet du panneau de
//! gauche, à côté de Médias et Textes : chaque forme en vignette, animée
//! au survol (`thumb.rs`). Une vignette glissée sur une coupe de la
//! timeline y pose sa forme (`timeline/joint.rs`) ; le clic droit sur une
//! coupe propose les plus courantes (`cuts.rs`), et l'inspecteur de la
//! transition choisie change sa forme et sa durée (`inspector/shape.rs`).

mod sweep;
mod thumb;

use egui::style::ScrollStyle;
use egui::{Color32, DragAndDrop, Id, LayerId, Order, Response, RichText, ScrollArea, Ui, vec2};
use svarog_timeline::TransitionKind;

use super::style::MUTED;
use crate::look::ACCENT_DEEP;

/// L'écart entre deux vignettes.
const GAP: f32 = 8.0;

/// Le titre de l'onglet.
pub(super) const SHAPES: &str = "Transitions";

/// Les formes que le clic droit sur une coupe propose, les plus courantes
/// des logiciels de montage.
pub(super) const COMMON: [TransitionKind; 8] = [
    TransitionKind::CrossFade,
    TransitionKind::DipToBlack,
    TransitionKind::Dissolve,
    TransitionKind::WipeFromLeft,
    TransitionKind::SlideFromRight,
    TransitionKind::PushFromRight,
    TransitionKind::ZoomIn,
    TransitionKind::CircleOpen,
];

/// L'onglet.
#[derive(Debug, Default)]
pub(super) struct Shapes {
    /// Vrai si le panneau est montré.
    pub(super) open: bool,
}

/// Une vignette glissée : la forme qu'elle porte.
#[derive(Debug, Clone, Copy)]
pub(super) struct Lifted(pub(super) TransitionKind);

/// Le panneau : une vignette par forme, qui se glisse sur une coupe.
pub(super) fn show(ui: &mut Ui) {
    ui.label(RichText::new("Glisse une transition sur une coupe de la timeline.").color(MUTED));
    ui.add_space(8.0);
    // Une barre pleine : flottante, elle passait sur la seconde colonne.
    ui.spacing_mut().scroll = ScrollStyle::solid();
    ScrollArea::vertical().show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(GAP, GAP);
            let width = ((ui.available_width() - GAP) / 2.0).floor();
            let width = width.clamp(0.0, thumb::TILE[0]);
            for kind in TransitionKind::ALL {
                let tile = thumb::show(ui, kind, name(kind), width);
                lift(ui, &tile, kind);
            }
        });
    });
}

/// La vignette `tile` de `kind` prise : sa forme part avec le glissé, et
/// son nom suit le pointeur tant qu'il dure.
fn lift(ui: &Ui, tile: &Response, kind: TransitionKind) {
    tile.dnd_set_drag_payload(Lifted(kind));
    let tile = tile.clone().on_hover_text(hint(kind));
    if !tile.dragged() {
        return;
    }
    let Some(at) = ui.ctx().pointer_interact_pos() else {
        return;
    };
    let painter = ui
        .ctx()
        .layer_painter(LayerId::new(Order::Tooltip, Id::new("transition portée")));
    let galley = painter.layout_no_wrap(
        name(kind).to_owned(),
        egui::FontId::proportional(12.0),
        Color32::WHITE,
    );
    let rect = egui::Rect::from_min_size(at + vec2(14.0, 6.0), galley.size() + vec2(12.0, 8.0));
    painter.rect_filled(rect, 4.0, ACCENT_DEEP);
    painter.galley(rect.min + vec2(6.0, 4.0), galley, Color32::WHITE);
}

/// Vrai si une vignette est portée.
pub(super) fn carried(ui: &Ui) -> bool {
    DragAndDrop::has_payload_of_type::<Lifted>(ui.ctx())
}

/// Le nom d'une forme, tel que la vignette, le menu et l'inspecteur le
/// montrent ; le sens est le bord d'où l'entrant arrive.
pub(super) const fn name(kind: TransitionKind) -> &'static str {
    match kind {
        TransitionKind::CrossFade => "Fondu enchaîné",
        TransitionKind::DipToBlack => "Fondu au noir",
        TransitionKind::DipToWhite => "Fondu au blanc",
        TransitionKind::Dissolve => "Dissolution",
        TransitionKind::WipeFromLeft => "Volet gauche",
        TransitionKind::WipeFromRight => "Volet droit",
        TransitionKind::WipeFromTop => "Volet haut",
        TransitionKind::WipeFromBottom => "Volet bas",
        TransitionKind::SlideFromLeft => "Glissement gauche",
        TransitionKind::SlideFromRight => "Glissement droit",
        TransitionKind::SlideFromTop => "Glissement haut",
        TransitionKind::SlideFromBottom => "Glissement bas",
        TransitionKind::PushFromLeft => "Poussée gauche",
        TransitionKind::PushFromRight => "Poussée droite",
        TransitionKind::PushFromTop => "Poussée haut",
        TransitionKind::PushFromBottom => "Poussée bas",
        TransitionKind::ZoomIn => "Zoom",
        TransitionKind::CircleOpen => "Cercle ouvrant",
        TransitionKind::CircleClose => "Cercle fermant",
        TransitionKind::Blur => "Flou",
        TransitionKind::Pixelize => "Pixels",
        TransitionKind::CurtainHorizontal => "Rideau horizontal",
        TransitionKind::CurtainVertical => "Rideau vertical",
    }
}

/// Ce que le survol d'une vignette explique : d'où vient l'entrant.
const fn hint(kind: TransitionKind) -> &'static str {
    use TransitionKind as K;
    match kind {
        K::WipeFromLeft | K::SlideFromLeft | K::PushFromLeft => "L'entrant arrive par la gauche",
        K::WipeFromRight | K::SlideFromRight | K::PushFromRight => "L'entrant arrive par la droite",
        K::WipeFromTop | K::SlideFromTop | K::PushFromTop => "L'entrant arrive par le haut",
        K::WipeFromBottom | K::SlideFromBottom | K::PushFromBottom => "L'entrant arrive par le bas",
        _ => "Glisser sur une coupe de la timeline",
    }
}
