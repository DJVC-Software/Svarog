//! Les temps forts des musiques sur la timeline (SV-432) : un trait fin
//! sur le pavé d'un clip son, à chaque début de mesure qu'il joue, et les
//! mêmes instants comme cibles de l'aimant de la tête et des coupes.
//!
//! **Rien n'attend**, comme la forme d'onde : les temps forts viennent de
//! l'album (`media_analyze`, op `beats`, analysé une fois par le serveur
//! puis gardé sur le disque de la fenêtre) ; un clip dont l'album ne les a
//! pas encore se dessine sans eux, et l'image suivante les montre.
//!
//! **L'aimant prend ce que Réglages choisit** (SV-452) : chaque temps —
//! un trait court de plus, en tête du pavé —, les seuls débuts de mesure,
//! ou rien. Pendant un glissé, ses cibles se tracent sur toute la bande des
//! pistes, pour voir où le relâchement tombera.
//!
//! **Tout clip son** les demande : la fenêtre ne sait pas qu'une piste est
//! une musique, et l'analyse d'une voix, faite une fois, ne trouve que peu
//! de temps forts réguliers.

use std::sync::Arc;

use egui::{Color32, Id, Rect, Shape, Stroke, Ui, pos2, vec2};
use svarog_timeline::{Timecode, TrackKind};

use super::preview::Strip;
use super::timeline::Canvas;
use crate::album::Album;
use crate::domain::{Block, Glance, MusicSnap, Scene, bars_on};

/// La teinte d'un temps fort : un ambre clair, distinct de la forme
/// d'onde verte et de la tête de lecture rouge.
const BAR: Color32 = Color32::from_rgb(250, 214, 120);
/// Le demi-côté de l'encoche en tête du trait.
const NOTCH: f32 = 3.0;
/// La hauteur du trait d'un temps, en tête du pavé.
const TICK: f32 = 6.0;

/// Ce que l'aimant prend de la musique : le choix de Réglages, posé dans
/// le contexte par les onglets ; chaque temps sans eux.
fn chosen(ctx: &egui::Context) -> MusicSnap {
    ctx.data(|data| data.get_temp(Id::NULL)).unwrap_or_default()
}

/// Les cibles de l'aimant que `album` tient, temps ou temps forts selon
/// Réglages, de tous les clips son de `scene`, en temps de piste et dans
/// l'ordre ; celles qui manquent sont notées pour le serveur.
pub(super) fn instants(ctx: &egui::Context, scene: &Scene, album: &Album) -> Arc<[Timecode]> {
    let every = match chosen(ctx) {
        MusicSnap::Off => return Arc::default(),
        MusicSnap::Beats => true,
        MusicSnap::Bars => false,
    };
    let mut all: Vec<Timecode> = scene
        .lanes()
        .iter()
        .filter(|lane| lane.kind == TrackKind::Audio)
        .flat_map(|lane| lane.clips.items())
        .flat_map(|block| marks(ctx, album, block, every))
        .collect();
    all.sort_unstable();
    all.dedup();
    all.into()
}

/// Les temps forts de `block` en temps de piste, ou tous ses temps si
/// `every`, si l'album les a.
fn marks(ctx: &egui::Context, album: &Album, block: &Block, every: bool) -> Vec<Timecode> {
    let Some(media) = &block.media else {
        return Vec::new();
    };
    let media = media.clone();
    let glance = if every {
        Glance::Beats { media }
    } else {
        Glance::Bars { media }
    };
    album
        .bars(ctx, &glance)
        .map_or_else(Vec::new, |bars| bars_on(block, &bars))
}

/// Un trait par temps fort que le clip son `block` joue, sur son pavé
/// `rect`, une encoche en tête ; et un trait court par temps quand
/// l'aimant les prend.
pub(super) fn show(ui: &Ui, strip: &Strip<'_>, block: &Block, rect: Rect) {
    let painter = ui.painter_at(rect.intersect(strip.canvas.area));
    let album = strip.look.album;
    if chosen(ui.ctx()) == MusicSnap::Beats {
        let tick = Stroke::new(1.0, BAR.gamma_multiply(0.45));
        for at in marks(ui.ctx(), album, block, true) {
            let x = strip.canvas.x(at);
            painter.vline(x, rect.top()..=rect.top() + TICK, tick);
        }
    }
    let stroke = Stroke::new(1.0, BAR.gamma_multiply(0.7));
    for at in marks(ui.ctx(), album, block, false) {
        let x = strip.canvas.x(at);
        painter.vline(x, rect.y_range(), stroke);
        let top = pos2(x, rect.top());
        let notch = vec![
            top - vec2(NOTCH, 0.0),
            top + vec2(NOTCH, 0.0),
            top + vec2(0.0, NOTCH * 1.5),
        ];
        painter.add(Shape::convex_polygon(notch, BAR, Stroke::NONE));
    }
}

/// Les cibles de l'aimant que la vue montre, tracées sur toute la bande des
/// pistes de `canvas` tant que la main tient un glissé (`holding`).
pub(super) fn guides(ui: &Ui, canvas: &Canvas, holding: bool) {
    let Some(visible) = canvas.visible.filter(|_| holding) else {
        return;
    };
    let painter = ui.painter_at(canvas.area.intersect(canvas.lanes));
    let stroke = Stroke::new(1.0, BAR.gamma_multiply(0.35));
    for at in canvas.beats.iter().filter(|at| visible.contains(**at)) {
        painter.vline(canvas.x(*at), canvas.lanes.y_range(), stroke);
    }
}
