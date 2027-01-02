//! Où l'inspecteur s'étend (SV-553) : le dedans de son panneau à cette
//! image, et ce qu'il peut encore prendre jusqu'à sa largeur maximale.
//!
//! **Le panneau suit son contenu** (SV-500) : il s'élargit à la ligne la
//! plus large, jusqu'à 400 points, au-delà desquels elle est coupée. Une
//! ligne qui se mesure sur la place d'egui resterait donc à la largeur
//! d'ouverture, 280 points ; une ligne de largeur fixe passe les 400. Ce
//! module dit à une ligne la place qu'elle aura au plus, et à une liste
//! ouverte les bords qu'elle ne passe pas.

use egui::{Context, Id, Rect, Ui};

/// Ce que le panneau a dit de lui à cette image.
#[derive(Clone, Copy)]
struct Reach {
    /// Le dedans du panneau, sa marge ôtée.
    shown: Rect,
    /// Ce qu'il peut encore gagner en largeur, en points.
    slack: f32,
}

/// Où la mémoire d'egui garde ce que le panneau a dit.
fn key() -> Id {
    Id::new("inspecteur-étendue")
}

/// Le panneau dit son dedans `shown`, et `widest`, la largeur que son
/// contenu ne passe pas.
pub(in crate::window) fn mark(ctx: &Context, shown: Rect, widest: f32) {
    let slack = (widest - shown.width()).max(0.0);
    ctx.data_mut(|data| data.insert_temp(key(), Reach { shown, slack }));
}

/// Le dedans du panneau ; hors de lui, la zone que `ui` montre.
pub(super) fn shown(ui: &Ui) -> Rect {
    let reach: Option<Reach> = ui.data(|data| data.get_temp(key()));
    reach.map_or_else(|| ui.clip_rect(), |reach| reach.shown)
}

/// La largeur qu'une ligne posée au curseur de `ui` aura au plus, le
/// panneau élargi jusqu'à sa largeur maximale.
pub(super) fn room(ui: &Ui) -> f32 {
    let reach: Option<Reach> = ui.data(|data| data.get_temp(key()));
    ui.available_width() + reach.map_or(0.0, |reach| reach.slack)
}
