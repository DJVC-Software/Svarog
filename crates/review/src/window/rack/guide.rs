//! La piste guide dans la bande des pistes (SV-485) : sa bascule, un
//! casque à gauche du panoramique d'une piste audio, et ce qui la dit
//! d'un coup d'œil — le voile de sa rangée dans une teinte à elle, et
//! l'étiquette « Guide » au bord droit de son temps.
//!
//! **L'étiquette se lit sans survol** : une piste qu'on entend mais
//! qu'aucun export ne porte surprendrait au rendu si rien ne le disait.

use egui::{Align2, Color32, FontId, Rect, Ui, vec2};

use super::glyph::Glyph;
use super::{Control, show_control};
use crate::domain::{Edit, Lane, Scene, TrackSetting};

/// Le libellé de la bascule, et de l'étiquette de la rangée.
pub(in crate::window) const GUIDE: &str = "Guide";
/// La largeur de la bascule.
pub(in crate::window) const WIDTH: f32 = super::SIDE;
/// La teinte d'une piste guide : un violet, loin du vert du son, du bleu
/// de l'image et de l'ambre des temps forts.
pub(in crate::window) const TINT: Color32 = Color32::from_rgb(132, 84, 196);

/// La bascule guide de la piste audio `lane` dans `place`, active si
/// `free` ; l'écriture qu'un clic demande.
pub(in crate::window) fn toggle(
    ui: &Ui,
    place: Rect,
    (scene, lane): (&Scene, &Lane),
    free: bool,
) -> Option<Edit> {
    let control = Control {
        glyph: Glyph::Guide(lane.guide),
        label: GUIDE,
        on: Some(lane.guide),
        enabled: free,
    };
    let clicked = show_control(ui, place, &control).clicked();
    clicked.then(|| Edit::set_track(scene, &lane.track_id, TrackSetting::Guide(!lane.guide)))?
}

/// L'étiquette « Guide » au bord droit de `time`, le temps visible de la
/// rangée : du texte clair sur une pastille de la teinte du guide.
pub(in crate::window) fn mark(ui: &Ui, time: Rect) {
    let font = FontId::proportional(11.0);
    let galley = ui
        .painter()
        .layout_no_wrap(GUIDE.to_owned(), font, Color32::WHITE);
    let size = galley.size() + vec2(10.0, 4.0);
    let pill = Rect::from_min_size(time.right_top() + vec2(-size.x - 6.0, 4.0), size);
    let painter = ui.painter_at(time);
    painter.rect_filled(pill, 3.0, TINT);
    painter.galley(
        Align2::CENTER_CENTER
            .align_size_within_rect(galley.size(), pill)
            .min,
        galley,
        Color32::WHITE,
    );
}
