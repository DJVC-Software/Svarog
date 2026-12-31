//! La pipette de l'incrustation (SV-447) : « Pipette » dans la carte
//! Incrustation l'arme pour un clip, puis un clic sur le moniteur prend la
//! couleur du pixel montré et la pose en fond à rendre transparent.
//!
//! **L'arme se tient dans la mémoire d'egui**, et non dans l'état de la
//! fenêtre : l'inspecteur l'écrit, le moniteur la lit et la défait, d'une
//! image à l'autre, sans qu'aucun des deux ne connaisse l'autre. Échap la
//! défait aussi.

use egui::{Context, Id};

use crate::domain::ItemId;

/// L'identifiant de l'arme dans la mémoire d'egui.
fn id() -> Id {
    Id::new("pipette-incrustation")
}

/// Arme la pipette pour le clip `clip`.
pub(super) fn arm(ctx: &Context, clip: &ItemId) {
    ctx.data_mut(|data| data.insert_temp(id(), Some(clip.clone())));
}

/// Le clip pour lequel la pipette est armée.
pub(super) fn armed(ctx: &Context) -> Option<ItemId> {
    ctx.data_mut(|data| data.get_temp::<Option<ItemId>>(id()))
        .flatten()
}

/// Désarme la pipette.
pub(super) fn disarm(ctx: &Context) {
    ctx.data_mut(|data| data.remove::<Option<ItemId>>(id()));
}
