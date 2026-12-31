//! Les réseaux des comptes, tels que les onglets les montrent (SV-370,
//! SV-453) : leur nom d'usage, que Buffer écrit en minuscules (`twitter`
//! pour X), leur couleur de marque lisible sur le thème sombre, et leur
//! logo à côté du nom pour les reconnaître d'un coup d'œil dans une liste.
//! Un réseau sans logo, ou inconnu, a une pastille à sa place.

mod glyph;
mod known;
mod legible;

use egui::{Color32, Sense, TextStyle, Ui, vec2};

/// La teinte d'un réseau que la fenêtre ne connaît pas.
const UNKNOWN: Color32 = Color32::from_gray(150);

/// Le nom d'usage du réseau que Buffer nomme `service` ; un réseau inconnu
/// garde le nom que Buffer lui donne.
pub(super) fn name(service: &str) -> &str {
    known::find(service).map_or(service, |known| known.name)
}

/// La teinte du réseau, lisible sur les cartes ; un gris pour ceux que la
/// fenêtre ne connaît pas.
pub(super) fn tint(service: &str) -> Color32 {
    known::find(service).map_or(UNKNOWN, |known| legible::on_dark(known.brand))
}

/// Le logo du réseau, puis son nom.
pub(super) fn badge(ui: &mut Ui, service: &str) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        mark(ui, service, tint(service));
        ui.label(name(service));
    });
}

/// Le logo du réseau en `color`, dans un carré de la hauteur d'une ligne
/// de texte ; sa pastille s'il n'en a pas.
pub(super) fn mark(ui: &mut Ui, service: &str, color: Color32) {
    let side = ui.text_style_height(&TextStyle::Body);
    let (rect, response) = ui.allocate_exact_size(vec2(side, side), Sense::hover());
    let known = known::find(service);
    match known.and_then(|known| known.logo.map(|logo| (known.service, logo))) {
        Some(logo) => glyph::paint(ui, rect, logo, color),
        None => {
            ui.painter().circle_filled(rect.center(), 4.0, color);
        }
    }
    response.on_hover_text(name(service));
}

#[cfg(test)]
mod tests;
