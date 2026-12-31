//! Les pixels entiers d'un écart ou d'une largeur d'écran : la seule
//! frontière entre le flottant d'egui et les instants exacts de la vue.

/// Un écart d'écran en pixels entiers, arrondi au plus proche.
#[expect(
    clippy::cast_possible_truncation,
    reason = "une valeur entière ; le cast sature au-delà d'un i32, et NaN donne zéro"
)]
pub(in crate::window) fn offset(points: f32) -> i32 {
    points.round() as i32
}

/// Une largeur d'écran en pixels entiers, arrondie vers le bas.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "le cast d'un flottant sature : une largeur négative ou NaN donne zéro"
)]
pub(in crate::window) fn whole_pixels(width: f32) -> u32 {
    width.floor() as u32
}
