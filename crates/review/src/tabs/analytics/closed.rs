//! Les réseaux sans connecteur direct (SV-497), dans Réglages › Comptes :
//! ce que leur API officielle permet à un particulier, relevé le
//! 25/12/2026 dans `docs/diffusion/reseaux-2026.md`. Ils passent par un
//! service (Buffer), et la raison se lit à côté de leur logo.

use egui::{RichText, Ui};

use crate::tabs::network;
use crate::window::style;

/// Un réseau fermé : son nom chez `tabs/network/`, et pourquoi.
const CLOSED: [(&str, &str); 7] = [
    (
        "tiktok",
        "sans audit, une app ne publie qu'en privé, et TikTok refuse l'audit à un outil qui publie sur ses propres comptes",
    ),
    (
        "instagram",
        "il faut un compte professionnel, une app Meta à toi, et chaque média sur une adresse publique",
    ),
    (
        "facebook",
        "l'API publie sur une Page, pas sur un profil, par une app Meta à toi",
    ),
    (
        "threads",
        "il faut une app Meta où tu es testeur, et chaque média sur une adresse publique",
    ),
    (
        "linkedin",
        "relire tes posts et leurs chiffres demande l'approbation de LinkedIn",
    ),
    (
        "twitter",
        "chaque post envoyé par l'API est facturé à l'usage",
    ),
    (
        "pinterest",
        "deux revues de Pinterest, dont une vidéo de démonstration, avant qu'une épingle soit publique",
    ),
];

/// Les réseaux fermés, chacun avec son logo et sa raison.
pub(super) fn show(ui: &mut Ui) {
    ui.add_space(14.0);
    ui.label(RichText::new("Passent par un service").strong());
    ui.label(
        RichText::new("Leur API ne s'ouvre pas à un particulier : relie-les par Buffer.")
            .color(style::MUTED),
    );
    for (service, why) in CLOSED {
        ui.horizontal_wrapped(|ui| {
            network::badge(ui, service);
            let said = format!("passe par un service : {why}");
            ui.label(RichText::new(said).color(style::MUTED).size(style::DETAIL));
        });
    }
}
