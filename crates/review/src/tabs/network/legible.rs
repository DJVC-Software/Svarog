//! La couleur de marque rendue lisible sur le thème sombre : bien des
//! marques sont noires ou sombres (`TikTok`, X, Threads, Tumblr), et un logo
//! noir disparaît sur le gris des cartes.

use egui::{Color32, Rgba};

use crate::window::style;

/// Le contraste qu'un logo garde avec le fond des cartes : celui d'un texte
/// courant (WCAG 1.4.3), parce que le logo est petit et tient lieu de mot.
const CONTRAST: f32 = 4.5;

/// Le gris où vont les marques sans teinte, noires d'ordinaire : celui
/// des textes de la fenêtre, et non un gris moyen qui les éteindrait.
const NEUTRAL: Color32 = Color32::from_gray(230);

/// `brand`, éclaircie vers le blanc juste assez pour se lire sur les cartes.
pub(super) fn on_dark(brand: Color32) -> Color32 {
    if neutral(brand) {
        return NEUTRAL;
    }
    (0..=20u8)
        .map(|step| brand.lerp_to_gamma(Color32::WHITE, f32::from(step) / 20.0))
        .find(|color| contrast(*color, style::BAR) >= CONTRAST)
        .unwrap_or(Color32::WHITE)
}

/// Une couleur sans teinte : ses trois canaux presque égaux.
fn neutral(color: Color32) -> bool {
    let [r, g, b, _] = color.to_array();
    r.max(g).max(b) - r.min(g).min(b) < 24
}

/// Le rapport de contraste WCAG de deux couleurs.
pub(super) fn contrast(a: Color32, b: Color32) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// La luminance relative, sur les canaux linéaires.
fn luminance(color: Color32) -> f32 {
    let linear = Rgba::from(color);
    0.0722f32.mul_add(
        linear.b(),
        0.2126f32.mul_add(linear.r(), 0.7152 * linear.g()),
    )
}
