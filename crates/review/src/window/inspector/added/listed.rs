//! Les choix de la liste « Ajouter un effet » (SV-550) : un intertitre à
//! chaque paquet, ses effets dessous.

use egui::{RichText, Ui};

use super::super::super::style::MUTED;
use super::super::dropdown::Choices;
use crate::extension::Offer;

/// La taille de l'intertitre d'un paquet : celle du détail (guide, § 4).
const OWNER_SIZE: f32 = 11.0;

/// Les effets `offered`, un intertitre à chaque paquet ; l'effet cliqué.
///
/// Sous l'intertitre, un effet se dit par son seul titre : répéter
/// « · Studio son » sur neuf lignes allonge chacune et se lit mal. Le nom
/// entier reste pour un lecteur d'écran, qui n'a pas vu l'intertitre :
/// deux paquets ont chacun leur « Écho ».
pub(super) fn grouped<'a>(
    ui: &mut Ui,
    choices: &mut Choices,
    offered: &[&'a Offer],
) -> Option<&'a Offer> {
    let mut chosen = None;
    let mut owner: Option<&str> = None;
    for offer in offered {
        if owner != Some(offer.owner.as_str()) {
            if owner.is_some() {
                ui.separator();
            }
            ui.label(RichText::new(&offer.owner).size(OWNER_SIZE).color(MUTED));
            owner = Some(&offer.owner);
        }
        let named = format!("{} · {}", offer.effect.title, offer.owner);
        if choices
            .add_named(ui, false, (&offer.effect.title, &named))
            .clicked()
        {
            chosen = Some(*offer);
        }
    }
    chosen
}
