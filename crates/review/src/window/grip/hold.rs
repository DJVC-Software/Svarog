//! Ce qu'un appui prend dans un clip, lu à son origine, et le curseur qui
//! le promet au survol.
//!
//! **Les bords.** Un bord libre se rogne sur six pixels dans le clip. Le
//! bord commun de deux clips qui se touchent se partage comme dans
//! Resolve (SV-482, `domain/grip/hold.rs`) : trois pixels de
//! chaque côté de la coupe, six en tout, la roulent ; les six suivants,
//! dans chaque clip, rognent ce clip seul. Un clip étroit ne cède jamais
//! plus du tiers de sa largeur à un bord : le corps en garde un tiers. Sous
//! Alt, tout le bord est la coupe qu'il touche, où le glissé pose un fondu.
//!
//! **Le corps.** Seul, le glissé le déplace ; sous Alt, il en glisse le
//! contenu (`slip`), sous Alt+Maj il le fait coulisser entre ses voisins
//! (`slide`) (SV-482). Ni l'un ni l'autre ne déplace le clip : un fondu
//! manqué d'un pixel ne le pousse pas.
//!
//! **Le curseur dit le geste** au survol, s'il partirait, et pendant tout
//! le glissé : redimensionner pour un rognage ou un fondu, la colonne pour
//! un roll, la main pour un slip, la croix de déplacement pour un slide.

use egui::{CursorIcon, Rect, Response};
use svarog_timeline::Edge;

use super::Press;
use crate::domain::{Block, Gesture, Glide, Grip, Hold, Lane, Scene};

/// La largeur de la zone de rognage d'un bord, dans le clip, en points.
const EDGE: f32 = 6.0;

/// La demi-largeur de la zone de roll centrée sur un bord commun, en
/// points : celle qui déborde dans chacun des deux clips.
const ROLL: f32 = 3.0;

/// Le curseur sur le clip `block` de la piste `lane` que `response`
/// survole, si un appui l'y prendrait pour un rognage, un fondu ou un
/// geste de précision : sur une piste verrouillée, la sienne ou celle d'un
/// membre, il promettrait un geste qui ne part pas.
pub(in crate::window) fn hint(response: &Response, scene: &Scene, lane: &Lane, block: &Block) {
    let Some(at) = response.hover_pos() else {
        return;
    };
    // Pendant un glissé, le curseur est celui du geste tenu (`grip.rs`).
    if response.ctx.input(|input| input.pointer.any_down()) {
        return;
    }
    let hold = hold(response, at.x, lane, block);
    let icon = match &hold {
        Hold::Edge(..) | Hold::Cut(..) => CursorIcon::ResizeHorizontal,
        Hold::Roll(..) => icon(Gesture::Roll, false),
        Hold::Glide(_, Glide::Slip) => icon(Gesture::Slip, false),
        Hold::Glide(_, Glide::Slide) => icon(Gesture::Slide, false),
        Hold::Body(_) | Hold::Flock(..) => return,
    };
    if Grip::takes(scene, hold) {
        response.ctx.set_cursor_icon(icon);
    }
}

/// Le curseur de `gesture`, au survol ou pendant le glissé si `held`.
pub(super) const fn icon(gesture: Gesture, held: bool) -> CursorIcon {
    match gesture {
        Gesture::Roll => CursorIcon::ResizeColumn,
        Gesture::Slip if held => CursorIcon::Grabbing,
        Gesture::Slip => CursorIcon::Grab,
        Gesture::Slide => CursorIcon::Move,
    }
}

/// L'appui sur le clip `block` de la piste `lane` que `response` vient de
/// décider glissé, lu à son origine.
pub(super) fn press(response: &Response, lane: &Lane, block: &Block) -> Option<Press> {
    let origin = response.ctx.input(|input| input.pointer.press_origin())?;
    response.ctx.request_repaint();
    let hold = hold(response, origin.x, lane, block);
    Some(Press { hold, origin })
}

/// Ce qu'un appui à l'abscisse `x` du clip `block` de la piste `lane`
/// prend, selon les modificateurs tenus.
fn hold(response: &Response, x: f32, lane: &Lane, block: &Block) -> Hold {
    let held = response.ctx.input(|input| input.modifiers);
    let clip = block.id.clone();
    let track = lane.track_id.clone();
    match (edge(response.rect, x, lane, block), held.alt) {
        (None, false) => Hold::Body(clip),
        (None, true) if held.shift => Hold::Glide(clip, Glide::Slide),
        (None, true) => Hold::Glide(clip, Glide::Slip),
        (Some((edge, depth)), false) => Hold::edge(lane, block, edge, depth < ROLL),
        (Some((Edge::In, _)), true) => Hold::Cut(track, block.span.start()),
        (Some((Edge::Out, _)), true) => Hold::Cut(track, block.span.end()),
    }
}

/// Le bord de `rect`, le clip `block` de la piste `lane`, sous l'abscisse
/// `x`, et la profondeur de `x` dans le clip depuis ce bord ; `None` sur
/// le corps. Un bord commun gagne la zone de roll en plus de celle de
/// rognage.
fn edge(rect: Rect, x: f32, lane: &Lane, block: &Block) -> Option<(Edge, f32)> {
    let band = |edge| {
        let shared = Hold::shared(lane, block, edge).is_some();
        let wide = if shared { ROLL + EDGE } else { EDGE };
        wide.min(rect.width() / 3.0)
    };
    let (inward, outward) = (x - rect.left(), rect.right() - x);
    if inward < band(Edge::In) {
        Some((Edge::In, inward))
    } else if outward < band(Edge::Out) {
        Some((Edge::Out, outward))
    } else {
        None
    }
}
