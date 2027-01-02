//! Les coupes d'une piste vidéo prises à la souris (SV-444) : la
//! transition d'une coupe se choisit d'un clic, et l'inspecteur la montre ;
//! le clic droit sur une coupe, qu'elle porte une transition ou non,
//! propose les formes les plus courantes (`grip/joint.rs`).
//!
//! **La prise ne sent que le clic.** Posée par-dessus les clips, elle
//! laisse leurs glissés aux clips : un bord se rogne et un fondu se règle
//! sous Alt comme avant (`grip.rs`). Sur une coupe nue, la prise est
//! étroite, et un clic y choisit le clip sous le pointeur, comme s'il n'y
//! avait pas de prise.

use egui::{Rangef, Rect, Sense, Ui, WidgetInfo, WidgetType};
use svarog_timeline::{TimeRange, Timecode, TrackKind, TransitionKind};

use super::grip::Touch;
use super::preview::Strip;
use crate::domain::{ItemId, TrackId};

/// La largeur, en points, de la prise d'une coupe nue.
const GRASP: f32 = 8.0;

/// Une coupe de la rangée : sa piste, son instant, sa transition, et les
/// deux clips qu'elle joint.
pub(super) struct Joint {
    pub(super) track: TrackId,
    pub(super) at: Timecode,
    /// La forme de sa transition ; `None` sur une coupe nue.
    pub(super) kind: Option<TransitionKind>,
    /// Le clip qui y finit, puis celui qui y commence.
    pub(super) clips: (ItemId, ItemId),
    /// Son abscisse.
    pub(super) x: f32,
}

/// Ce que le pointeur a fait aux coupes que `visible` montre de la rangée
/// `strip`, dans la bande `band` ; rien hors d'une piste vidéo.
pub(super) fn show(ui: &Ui, strip: &Strip<'_>, visible: TimeRange, band: Rangef) -> Touch {
    let mut touch = Touch::default();
    let lane = strip.lane;
    if lane.kind != TrackKind::Video {
        return touch;
    }
    let clips = lane.clips.items();
    for (outgoing, incoming) in clips.iter().zip(clips.iter().skip(1)) {
        let at = outgoing.span.end();
        if incoming.span.start() != at || !visible.contains(at) {
            continue;
        }
        let fade = lane.fade(at);
        let x = strip.canvas.x(at);
        let rect = match fade {
            Some(fade) => strip.canvas.over(fade.footprint, band),
            None => Rect::from_x_y_ranges((x - GRASP / 2.0)..=(x + GRASP / 2.0), band),
        };
        let joint = Joint {
            track: lane.track_id.clone(),
            at,
            kind: fade.map(|fade| fade.kind.clone()),
            clips: (outgoing.id.clone(), incoming.id.clone()),
            x,
        };
        let id = ui.id().with(("coupe", &lane.track_id, at));
        let response = ui.interact(rect, id, Sense::click());
        let label = format!("Coupe de {} à {at}", lane.name);
        response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, &label));
        touch.merge(Touch::of_cut(&response, &joint));
    }
    touch
}
