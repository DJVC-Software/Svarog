//! La colonne des images clés d'une section de l'inspecteur (SV-422) :
//! pour chaque membre, ◀ ◆ ▶ comme dans Premiere ou Resolve.
//!
//! **Le losange dit l'état du membre à la tête de lecture** : plein à
//! l'accent sur une image clé, creux entre deux, absent d'une valeur fixe
//! — sa place se montre alors au survol seulement, pour l'animer d'un
//! clic. Les flèches n'existent que pour un membre animé, grisées sans
//! image clé de ce côté.
//!
//! **Chaque clic est un seul geste** : le losange part en un `set_clip`,
//! une flèche mène la tête de lecture, rien n'est écrit.

use egui::{Color32, Id, Pos2, Rect, Response, Sense, Shape, Stroke, Ui, WidgetInfo, WidgetType};
use egui::{pos2, vec2};

use super::super::style::MUTED;
use crate::look::ACCENT;

/// Le côté de la zone de prise d'un bouton de la colonne.
const CELL: f32 = 20.0;
/// La largeur de la colonne : trois boutons.
const WIDTH: f32 = 3.0 * CELL;
/// Le demi-côté du losange.
const HALF: f32 = 5.0;
/// Le trait d'une icône (`docs/design/README.md`, § 7).
const LINE: f32 = 1.5;
/// Le losange creux, et une flèche qui mène quelque part.
const LIGHT: Color32 = Color32::from_gray(200);

/// Ce que la colonne montre d'un membre à la tête de lecture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Mark {
    /// Une valeur fixe : pas de losange, pas de flèche.
    Fixed,
    /// Un membre animé : une image clé à l'instant (`here`), et s'il en a
    /// avant (`before`) ou après (`after`).
    Keyed {
        here: bool,
        before: bool,
        after: bool,
    },
}

/// Ce qu'un clic de la colonne demande pour un membre.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Gesture {
    /// Le losange : l'image clé de l'instant posée, ou retirée.
    Toggle,
    /// La flèche de gauche : la tête à l'image clé précédente.
    Back,
    /// La flèche de droite : la tête à l'image clé suivante.
    Forth,
}

/// La colonne du membre `label` marqué `mark`, à la suite de la ligne,
/// prise si `open` ; le geste qu'un clic demande.
pub(super) fn cell(
    ui: &mut Ui,
    (id, label): (Id, &str),
    mark: Mark,
    open: bool,
) -> Option<Gesture> {
    let (place, _) = ui.allocate_exact_size(vec2(WIDTH, CELL), Sense::hover());
    let slot = |rank: f32, name: &str| Slot {
        place: Rect::from_min_size(place.min + vec2(rank * CELL, 0.0), vec2(CELL, CELL)),
        id: id.with(name),
        name: format!("{name} : {label}"),
    };
    let Mark::Keyed {
        here,
        before,
        after,
    } = mark
    else {
        let response = slot(1.0, "Image clé").button(ui, open);
        let ink = if response.hovered() && open {
            MUTED
        } else {
            Color32::TRANSPARENT
        };
        diamond(ui, response.rect.center(), (false, ink));
        return response.clicked().then_some(Gesture::Toggle);
    };
    let back = slot(0.0, "Image clé précédente").button(ui, open && before);
    let toggle = slot(1.0, "Image clé").button(ui, open);
    let forth = slot(2.0, "Image clé suivante").button(ui, open && after);
    arrow(ui, back.rect.center(), (-1.0, before));
    diamond(
        ui,
        toggle.rect.center(),
        (here, if here { ACCENT } else { LIGHT }),
    );
    arrow(ui, forth.rect.center(), (1.0, after));
    [
        (back, Gesture::Back),
        (toggle, Gesture::Toggle),
        (forth, Gesture::Forth),
    ]
    .into_iter()
    .find_map(|(response, gesture)| response.clicked().then_some(gesture))
}

/// Un bouton de la colonne : sa place, son identifiant, son nom lu.
struct Slot {
    place: Rect,
    id: Id,
    name: String,
}

impl Slot {
    /// Le bouton, pris si `enabled`, son fond de survol, son nom et son
    /// infobulle.
    fn button(self, ui: &Ui, enabled: bool) -> Response {
        let sense = if enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let response = ui.interact(self.place, self.id, sense);
        let name = self.name;
        response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, &name));
        if response.hovered() && enabled {
            let fill = ui.visuals().widgets.hovered.weak_bg_fill;
            ui.painter().rect_filled(self.place.shrink(1.0), 4.0, fill);
        }
        response.on_hover_text(name)
    }
}

/// Le losange centré sur `center`, plein si `full`, de l'encre `ink`.
fn diamond(ui: &Ui, center: Pos2, (full, ink): (bool, Color32)) {
    let points = vec![
        center - vec2(0.0, HALF),
        center + vec2(HALF, 0.0),
        center + vec2(0.0, HALF),
        center - vec2(HALF, 0.0),
    ];
    let inside = if full { ink } else { Color32::TRANSPARENT };
    ui.painter().add(Shape::convex_polygon(
        points,
        inside,
        Stroke::new(LINE, ink),
    ));
}

/// Un chevron centré sur `center`, vers la droite si `side` vaut 1, vers
/// la gauche s'il vaut −1, grisé s'il ne mène nulle part.
fn arrow(ui: &Ui, center: Pos2, (side, leads): (f32, bool)) {
    let ink = if leads {
        LIGHT
    } else {
        MUTED.gamma_multiply(0.4)
    };
    let points = vec![
        pos2(center.x - side * 2.0, center.y - 4.0),
        pos2(center.x + side * 2.0, center.y),
        pos2(center.x - side * 2.0, center.y + 4.0),
    ];
    ui.painter().line(points, Stroke::new(LINE, ink));
}
