//! L'en-tête de Diffusion (SV-409) : le titre, ce que la page réunit, et
//! le sélecteur segmenté de ses vues, une pastille par vue dans un même
//! rail, la vue regardée à l'accent du thème.

use egui::{
    Align2, Color32, CornerRadius, FontId, Frame, Margin, RichText, Sense, Stroke, Ui, WidgetInfo,
    WidgetType, vec2,
};

use super::View;
use crate::look::ACCENT;
use crate::window::style;

/// La hauteur d'une pastille du sélecteur.
const HEIGHT: f32 = 30.0;
/// Ce qu'une pastille ajoute de part et d'autre de son nom.
const PAD: f32 = 16.0;
/// La taille du nom d'une vue.
const TEXT: f32 = 13.0;
const RAIL: Color32 = Color32::from_gray(24);
const EDGE: Color32 = Color32::from_gray(52);
const QUIET: Color32 = Color32::from_gray(160);
const BRIGHT: Color32 = Color32::from_gray(240);

/// L'en-tête ; la vue qu'un clic y choisit.
pub(super) fn show(ui: &mut Ui, current: View) -> Option<View> {
    ui.label(RichText::new("Diffusion").size(22.0).strong());
    ui.label(
        RichText::new("Tes comptes Buffer : leurs chiffres, la publication et ce qui attend.")
            .color(style::MUTED),
    );
    ui.add_space(12.0);
    Frame::new()
        .fill(RAIL)
        .stroke(Stroke::new(1.0, EDGE))
        .corner_radius(9)
        .inner_margin(Margin::same(3))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                let mut picked = None;
                for view in View::ALL {
                    if segment(ui, view, view == current) {
                        picked = Some(view);
                    }
                }
                picked
            })
            .inner
        })
        .inner
}

/// La pastille de `view` ; vrai si elle vient d'être cliquée.
fn segment(ui: &mut Ui, view: View, selected: bool) -> bool {
    let font = FontId::proportional(TEXT);
    let galley = ui
        .painter()
        .layout_no_wrap(view.name().to_owned(), font.clone(), BRIGHT);
    let size = vec2(galley.size().x + 2.0 * PAD, HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| {
        WidgetInfo::selected(WidgetType::SelectableLabel, true, selected, view.name())
    });
    let painter = ui.painter();
    let back = if selected {
        ACCENT.gamma_multiply(0.18)
    } else if response.hovered() {
        Color32::WHITE.gamma_multiply(0.05)
    } else {
        Color32::TRANSPARENT
    };
    painter.rect_filled(rect, CornerRadius::same(7), back);
    let ink = if selected {
        ACCENT
    } else if response.hovered() {
        BRIGHT
    } else {
        QUIET
    };
    painter.text(rect.center(), Align2::CENTER_CENTER, view.name(), font, ink);
    response.clicked()
}
