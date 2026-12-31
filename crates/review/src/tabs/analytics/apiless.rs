//! Les services de programmation sans connecteur (SV-496), dans Réglages
//! › Comptes : leur API ne s'ouvre pas à un particulier, ou n'existe pas.
//! Relevé le 26/12/2026 dans `docs/diffusion/services-2026.md`. Chacun a
//! son logo de service et sa raison.

use egui::{RichText, Ui};

use super::linked::glyph;
use crate::window::style;

/// Un service sans connecteur : son nom, son logo, et pourquoi.
type Apiless = (&'static str, (char, [u8; 3]), &'static str);

/// Les services relevés sans connecteur.
const APILESS: [Apiless; 6] = [
    (
        "Metricool",
        ('M', [36, 99, 235]),
        "son API n'ouvre qu'aux offres Advanced et Custom",
    ),
    (
        "Publer",
        ('P', [232, 93, 4]),
        "son API n'ouvre qu'aux offres Business et Enterprise",
    ),
    (
        "Hootsuite",
        ('H', [96, 96, 104]),
        "son API demande un compte développeur approuvé et une app OAuth",
    ),
    (
        "Sprout Social",
        ('S', [89, 203, 89]),
        "son API passe par un commercial, et ne publie que des brouillons",
    ),
    (
        "Later",
        ('L', [230, 60, 120]),
        "aucune API publique documentée",
    ),
    ("SocialBee", ('B', [250, 190, 40]), "aucune API publique"),
];

/// Les services sans connecteur, chacun avec son logo et sa raison.
pub(super) fn show(ui: &mut Ui) {
    ui.add_space(14.0);
    ui.label(RichText::new("Services sans connecteur").strong());
    ui.label(
        RichText::new("Ils programment aussi, mais leur API ne s'ouvre pas à un particulier.")
            .color(style::MUTED),
    );
    for (name, logo, why) in APILESS {
        ui.horizontal_wrapped(|ui| {
            glyph(ui, logo);
            ui.label(RichText::new(name).strong());
            let said = format!("sans connecteur : {why}");
            ui.label(RichText::new(said).color(style::MUTED).size(style::DETAIL));
        });
    }
}
