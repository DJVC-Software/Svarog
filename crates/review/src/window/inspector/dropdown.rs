//! Les listes de l'inspecteur (SV-550, SV-553) : un bouton qui montre le
//! choix en cours, et sous lui ou au-dessus, la liste des choix
//! (`choices.rs`), qui prend la place de l'écran et défile, barre pleine,
//! pour ce qui ne tient pas. Toutes les listes de l'inspecteur passent par
//! elle : la forme d'une transition, la fusion, la piste sous laquelle
//! baisser, la sonie cible repliée, la réplique du punch-in, l'ajout d'un
//! effet d'extension et les choix des effets et des générateurs.
//!
//! **Pas le `ComboBox` d'egui.** Sa liste ne montre que
//! `Spacing::combo_height`, 200 points, sept lignes de 24 : les suivantes
//! étaient posées hors de la vue, et un clic à leur place fermait la
//! liste sans rien choisir. Plus haute, elle resterait bornée : egui
//! mesure une liste qui s'ouvre dans 400 points (`default_area_size`), et
//! la garde à cette taille. Le bouton est donc le nôtre, à l'image du
//! sien, et la liste une `Popup` dont la zone défilante s'impose la
//! hauteur de la place libre (`min_scrolled_height`) dès sa mesure.
//!
//! **La liste reste dans l'inspecteur** (SV-553) : egui ne la bornait
//! qu'à l'écran, et un choix long la poussait sur le moniteur ou jusqu'au
//! bord de la fenêtre. Elle couvre la colonne des valeurs, du bord gauche
//! de son bouton au bord droit du panneau ; si la place y est moindre que
//! [`LEGIBLE`], elle s'étend vers la gauche, sur la colonne des libellés,
//! jamais hors du panneau. Un choix plus long s'abrège avec « … » et se
//! lit entier au survol (principe 5 du guide).

mod choices;

use egui::containers::menu::menu_style;
use egui::style::ScrollStyle;
use egui::{
    Align, Atom, Button, Color32, Frame, Id, Layout, Painter, Popup, PopupKind, Rect, RectAlign,
    Response, ScrollArea, SetOpenCommand, Shape, Stroke, TextStyle, TextWrapMode, Ui, WidgetInfo,
    WidgetText, WidgetType, vec2,
};

pub(super) use choices::Choices;

use super::reach;

/// La place gardée entre la liste et le bord de l'écran, en points.
const ROOM_MARGIN: f32 = 24.0;
/// La hauteur de la liste au moins, en points, même sans place autour.
const MIN_ROOM: f32 = 120.0;
/// La largeur de la liste au moins, quand le panneau la permet, en
/// points : celle du panneau des sources au plus étroit (SV-506), où un
/// titre d'effet, « Trémolo et vibrato », ou une réplique abrégée à
/// vingt-deux caractères tiennent entiers.
const LEGIBLE: f32 = 200.0;

/// Une liste : son identifiant, ce que son bouton montre, le libellé qui
/// la nomme pour un lecteur d'écran, et la largeur de son bouton au moins.
pub(super) struct Dropdown<'a> {
    pub(super) id: Id,
    pub(super) shown: &'a str,
    pub(super) label: Id,
    pub(super) width: f32,
}

impl Dropdown<'_> {
    /// Le bouton, et la liste que son clic ouvre, remplie par `entries` ;
    /// ce que `entries` rend du choix cliqué.
    pub(super) fn show<R>(
        &self,
        ui: &mut Ui,
        entries: impl FnOnce(&mut Ui, &mut Choices) -> Option<R>,
    ) -> Option<R> {
        ui.push_id(self.id, |ui| {
            let button = self.button(ui).labelled_by(self.label);
            list(ui, &button, entries)
        })
        .inner
    }

    /// Le bouton : le choix en cours, abrégé s'il ne tient pas, un
    /// triangle vers le bas à droite, et le rôle d'une liste déroulante.
    fn button(&self, ui: &mut Ui) -> Response {
        let icon = Id::new("liste-icone");
        let side = ui.spacing().icon_width;
        ui.style_mut().wrap_mode = Some(TextWrapMode::Truncate);
        let laid = Button::new((
            self.shown,
            Atom::grow(),
            Atom::custom(icon, vec2(side, side)),
        ))
        .min_size(vec2(self.width, 0.0))
        .atom_ui(ui);
        if let Some(rect) = laid.rect(icon) {
            let color = ui.style().interact(&laid.response).fg_stroke.color;
            triangle(ui.painter(), rect, color);
        }
        let response = laid.response;
        let enabled = ui.is_enabled();
        let shown = self.shown.to_owned();
        response.widget_info(|| {
            let mut info = WidgetInfo::new(WidgetType::ComboBox);
            info.enabled = enabled;
            info.current_text_value = Some(shown.clone());
            info
        });
        // Le texte du bouton est sa valeur, pas son nom : le nom vient du
        // libellé de la colonne (`labelled_by`).
        ui.ctx()
            .accesskit_node_builder(response.id, egui::accesskit::Node::clear_label);
        let text = response.rect.width() - side - 2.0 * ui.spacing().button_padding.x;
        if wide(ui, self.shown) > text {
            return response.on_hover_text(self.shown);
        }
        response
    }
}

/// La largeur de `text` sur une ligne, dans la police des boutons.
fn wide(ui: &Ui, text: &str) -> f32 {
    let text = WidgetText::from(text);
    let galley = text.into_galley(
        ui,
        Some(TextWrapMode::Extend),
        f32::INFINITY,
        TextStyle::Button,
    );
    galley.size().x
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

/// La liste ouverte par `button`, du côté où la place est la plus grande,
/// dans l'étendue de l'inspecteur ; ce que `entries` rend du choix cliqué.
fn list<R>(
    ui: &Ui,
    button: &Response,
    entries: impl FnOnce(&mut Ui, &mut Choices) -> Option<R>,
) -> Option<R> {
    let id = Popup::default_response_id(button);
    let (height, align) = room(ui, button.rect);
    let span = span(ui, button.rect);
    let inner = span.width() - Frame::popup(ui.style()).total_margin().sum().x;
    let mut choices = Choices::new(ui, id, jumped(ui, button, id));
    Popup::new(id, ui.ctx().clone(), span, button.layer_id)
        .open_memory(button.clicked().then_some(SetOpenCommand::Toggle))
        .kind(PopupKind::Menu)
        .layout(Layout::top_down_justified(Align::Min))
        .style(menu_style)
        .width(span.width())
        .align(align)
        .align_alternatives(&[])
        .show(|ui| {
            ui.set_width(inner);
            // Une barre pleine, à côté des choix : flottante, elle ne se
            // voit qu'au survol, et couvrait le bord des entrées du menu
            // Montage (SV-546).
            ui.spacing_mut().scroll = ScrollStyle::solid();
            ScrollArea::vertical()
                .max_height(height)
                .min_scrolled_height(height)
                .show(ui, |ui| {
                    ui.style_mut().wrap_mode = Some(TextWrapMode::Truncate);
                    let chosen = entries(ui, &mut choices);
                    choices.settle(ui);
                    chosen
                })
                .inner
        })
        .and_then(|shown| shown.inner)
}

/// Vrai si le bouton de la liste `id` ouverte tient le focus : une
/// flèche, de là, mène au choix en cours ou au premier (`choices.rs`).
fn jumped(ui: &Ui, button: &Response, id: Id) -> bool {
    button.has_focus() && Popup::is_id_open(ui.ctx(), id)
}

/// L'étendue de la liste, à la hauteur du bouton `button` : du bord gauche
/// du bouton au bord droit de l'inspecteur, élargie vers la gauche
/// jusqu'à [`LEGIBLE`] si la place le permet.
fn span(ui: &Ui, button: Rect) -> Rect {
    let bounds = reach::shown(ui);
    let right = bounds.right().max(button.right());
    let left = button.left().min(right - LEGIBLE).max(bounds.left());
    Rect::from_x_y_ranges(left..=right, button.y_range())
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
