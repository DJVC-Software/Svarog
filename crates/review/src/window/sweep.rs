//! Le rectangle de sélection (SV-399) : un glissé dans le vide des pistes
//! tire un rectangle, et les clips qu'il touche sont choisis, ajoutés à la
//! sélection sous Maj ou Ctrl ; un clic dans le vide la vide. Rien n'est
//! appelé : choisir ne change pas le projet.
//!
//! **Le vide est sous les clips.** Le nœud du balayage se pose avant ceux
//! des pistes, qu'egui place au-dessus de lui : un appui sur un clip le
//! prend ou le choisit, un appui à côté tire le rectangle. Il ne couvre que
//! le temps, pas les noms et les commandes des pistes.
//!
//! **Les rangées se comptent comme la bande les dessine** (`lanes.rs`) :
//! la même somme depuis le haut défilé, pour qu'un rectangle tiré sur une
//! rangée ne prenne pas les clips de sa voisine.

use egui::{Pos2, Rect, Sense, Stroke, StrokeKind, Ui};

use super::grip::Swept;
use super::timeline::Canvas;
use crate::domain::{ItemId, Scene};

/// Le trait du rectangle tiré.
const EDGE: Stroke = Stroke {
    width: 1.0,
    color: egui::Color32::from_rgb(120, 170, 255),
};

/// Le balayage du vide des pistes de `scene`, dessinées sur `canvas` :
/// le rectangle pendant le glissé, et ce qu'il choisit à son relâchement
/// ou ce qu'un clic fait de la sélection.
pub(super) fn show(ui: &Ui, canvas: &Canvas, scene: &Scene) -> Option<Swept> {
    let room = canvas.lanes.intersect(canvas.area);
    let id = ui.id().with("balayage");
    let response = ui.interact(room, id, Sense::click_and_drag());
    let adding = ui.input(|input| input.modifiers.shift || input.modifiers.command);
    if response.clicked() && !adding {
        return Some(Swept::Cleared);
    }
    // egui oublie l'origine de l'appui au relâchement : elle se garde dans
    // sa mémoire, sous le nœud du balayage, le temps du glissé.
    if response.drag_started() {
        let origin = ui.input(|input| input.pointer.press_origin());
        ui.data_mut(|data| data.insert_temp(id, origin));
    }
    let origin: Option<Pos2> = ui.data(|data| data.get_temp(id)).flatten();
    let rect = Rect::from_two_pos(origin?, response.interact_pointer_pos()?).intersect(room);
    if response.dragged() {
        let fill = EDGE.color.gamma_multiply(0.15);
        ui.painter_at(room)
            .rect(rect, 0.0, fill, EDGE, StrokeKind::Inside);
    }
    if !response.drag_stopped() {
        return None;
    }
    ui.data_mut(|data| data.remove::<Option<Pos2>>(id));
    Some(Swept::Picked {
        clips: touched(canvas, scene, rect),
        adding,
    })
}

/// Les clips de `scene` que `rect` touche, dans l'ordre des rangées
/// (SV-442) puis du temps.
fn touched(canvas: &Canvas, scene: &Scene, rect: Rect) -> Vec<ItemId> {
    let mut top = canvas.lanes.top() - canvas.top;
    let mut clips = Vec::new();
    for lane in scene.rows() {
        let band = egui::Rangef::new(top, top + canvas.row);
        top += canvas.row;
        if band.max <= rect.top() || band.min >= rect.bottom() {
            continue;
        }
        let hit = lane.clips.items().iter().filter(|block| {
            let pave = canvas.over(block.span, band);
            pave.left() < rect.right() && pave.right() > rect.left()
        });
        clips.extend(hit.map(|block| block.id.clone()));
    }
    clips
}
