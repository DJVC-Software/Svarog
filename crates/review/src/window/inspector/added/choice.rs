//! La liste « Ajouter un effet » (SV-550) : un bouton de liste, et sous
//! lui ou au-dessus, la liste des effets offerts, rangés sous le nom de
//! leur paquet (`listed.rs`), qui prend la place de l'écran et défile,
//! barre pleine, pour ce qui ne tient pas.
//!
//! **Pas le `ComboBox` d'egui.** Sa liste ne montre que
//! `Spacing::combo_height`, 200 points, sept lignes de 24 : les suivantes
//! étaient posées hors de la vue, et un clic à leur place fermait la
//! liste sans rien ajouter. Plus haute, elle resterait bornée : egui
//! mesure une liste qui s'ouvre dans 400 points (`default_area_size`), et
//! la garde à cette taille. Le bouton est donc le nôtre, à l'image du
//! sien, et la liste une `Popup` dont la zone défilante s'impose la
//! hauteur de la place libre (`min_scrolled_height`) dès sa mesure.

use egui::style::ScrollStyle;
use egui::{
    Atom, Button, Color32, Id, Painter, Popup, Rect, RectAlign, Response, ScrollArea, Shape,
    Stroke, TextWrapMode, Ui, WidgetInfo, WidgetType, vec2,
};

use super::super::column;
use super::ADD;
use super::listed;
use crate::extension::Offer;

/// Ce que le bouton montre : aucun effet n'est pris d'avance.
const CHOOSE: &str = "Choisir…";
/// La place gardée entre la liste et le bord de l'écran, en points.
const ROOM_MARGIN: f32 = 24.0;
/// La hauteur de la liste au moins, en points, même sans place autour.
const MIN_ROOM: f32 = 120.0;

/// Le choix qui ajoute un effet offert, sous la colonne des libellés ;
/// l'effet choisi.
pub(super) fn add<'a>(ui: &mut Ui, offered: &[&'a Offer], open: bool) -> Option<&'a Offer> {
    ui.add_space(4.0);
    column::grid(ui, "ajouter-effet-extension", 2, |ui| {
        let named = column::label(ui, ADD);
        let mut chosen = None;
        ui.add_enabled_ui(open && !offered.is_empty(), |ui| {
            let button = button(ui).labelled_by(named.id);
            chosen = list(ui, &button, offered);
        });
        ui.end_row();
        chosen
    })
}

/// Le bouton de la liste : « Choisir… », un triangle vers le bas à
/// droite, et le rôle d'une liste déroulante pour un lecteur d'écran.
fn button(ui: &mut Ui) -> Response {
    let icon = Id::new("ajouter-effet-extension-icone");
    let side = ui.spacing().icon_width;
    let laid = Button::new((CHOOSE, Atom::grow(), Atom::custom(icon, vec2(side, side))))
        .min_size(vec2(ui.spacing().combo_width, 0.0))
        .atom_ui(ui);
    if let Some(rect) = laid.rect(icon) {
        let color = ui.style().interact(&laid.response).fg_stroke.color;
        triangle(ui.painter(), rect, color);
    }
    let response = laid.response;
    let enabled = ui.is_enabled();
    response.widget_info(|| {
        let mut info = WidgetInfo::new(WidgetType::ComboBox);
        info.enabled = enabled;
        info.current_text_value = Some(CHOOSE.to_owned());
        info
    });
    // Le texte du bouton est sa valeur, pas son nom : le nom vient du
    // libellé de la colonne (`labelled_by`).
    ui.ctx()
        .accesskit_node_builder(response.id, egui::accesskit::Node::clear_label);
    response
}

/// Le triangle vers le bas d'une liste déroulante, dans `rect`.
fn triangle(painter: &Painter, rect: Rect, color: Color32) {
    let rect = Rect::from_center_size(
        rect.center(),
        vec2(rect.width() * 0.7, rect.height() * 0.45),
    );
    let points = vec![rect.left_top(), rect.right_top(), rect.center_bottom()];
    painter.add(Shape::convex_polygon(points, color, Stroke::NONE));
}

/// La liste ouverte par `button`, du côté où la place est la plus grande ;
/// l'effet cliqué.
fn list<'a>(ui: &Ui, button: &Response, offered: &[&'a Offer]) -> Option<&'a Offer> {
    let (height, align) = room(ui, button.rect);
    Popup::menu(button)
        .width(button.rect.width())
        .align(align)
        .align_alternatives(&[])
        .show(|ui| {
            ui.set_min_width(ui.available_width());
            // Une barre pleine, à côté des choix : flottante, elle ne se
            // voit qu'au survol, et couvrait le bord des entrées du menu
            // Montage (SV-546).
            ui.spacing_mut().scroll = ScrollStyle::solid();
            ScrollArea::vertical()
                .max_height(height)
                .min_scrolled_height(height)
                .show(ui, |ui| {
                    ui.style_mut().wrap_mode = Some(TextWrapMode::Extend);
                    listed::grouped(ui, offered)
                })
                .inner
        })
        .and_then(|shown| shown.inner)
}

/// La hauteur que la liste peut prendre, et le côté du bouton où elle
/// s'ouvre : la plus grande place libre, au-dessous ou au-dessus.
fn room(ui: &Ui, button: Rect) -> (f32, RectAlign) {
    let screen = ui.ctx().content_rect();
    let below = screen.bottom() - button.bottom() - ROOM_MARGIN;
    let above = button.top() - screen.top() - ROOM_MARGIN;
    if below >= above {
        (below.max(MIN_ROOM), RectAlign::BOTTOM_START)
    } else {
        (above.max(MIN_ROOM), RectAlign::TOP_START)
    }
}
