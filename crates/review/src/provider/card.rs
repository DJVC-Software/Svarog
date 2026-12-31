//! La carte d'un fournisseur dans Réglages : sa pastille et son nom, son
//! état, ce qu'il sait faire, puis ses boutons. Pure dessin : la carte dit
//! le geste, la section le fait.

use egui::{Align2, Color32, FontId, Frame, Margin, RichText, Sense, TextEdit, Ui, vec2};

use super::desk::State;
use super::error::ProviderError;
use super::kind::Capability;
use crate::window::style;

/// Ce qu'une carte montre.
pub(super) struct Shown<'a> {
    pub name: &'a str,
    pub badge: (char, Color32),
    pub capabilities: &'a [Capability],
    pub plugged: bool,
    pub state: Option<&'a State>,
    /// Pourquoi le fournisseur ne peut pas servir, avant tout geste.
    pub missing: Option<String>,
    /// Les lignes propres à la carte : l'adresse ou la commande d'un
    /// serveur, ses outils retenus.
    pub lines: Vec<String>,
}

/// Ce qu'un clic de la carte demande.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Gesture {
    /// Ouvrir le champ de la clé, ou brancher sans clé.
    Plug,
    /// Garder la clé collée.
    Keep,
    /// Refermer le champ de la clé.
    Cancel,
    Unplug,
    Try,
}

/// La carte ; `key` est le champ de la clé, ouvert s'il y en a un.
pub(super) fn show(ui: &mut Ui, shown: &Shown<'_>, key: Option<&mut String>) -> Option<Gesture> {
    Frame::new()
        .inner_margin(Margin::same(10))
        .fill(Color32::from_gray(30))
        .corner_radius(6.0)
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            head(ui, shown);
            ui.horizontal_wrapped(|ui| {
                for capability in shown.capabilities {
                    ui.label(
                        RichText::new(capability.name())
                            .small()
                            .color(style::BRIGHT),
                    );
                }
            });
            for line in &shown.lines {
                ui.label(RichText::new(line).small().monospace().color(style::MUTED));
            }
            if let Some(told) = told(shown) {
                ui.label(RichText::new(told).color(style::TOLD));
            }
            match key {
                Some(key) => field(ui, key),
                None => buttons(ui, shown),
            }
        })
        .inner
}

/// La pastille, le nom, et l'état à droite.
fn head(ui: &mut Ui, shown: &Shown<'_>) {
    ui.horizontal(|ui| {
        badge(ui, shown.badge);
        ui.label(RichText::new(shown.name).strong());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let (said, color) = status(shown);
            ui.label(RichText::new(said).color(color));
        });
    });
}

/// La pastille : un disque de la couleur de la marque, son initiale
/// dessus.
fn badge(ui: &mut Ui, (initial, color): (char, Color32)) {
    let (rect, _) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::hover());
    let painter = ui.painter();
    painter.circle_filled(rect.center(), 11.0, color);
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        initial,
        FontId::proportional(13.0),
        Color32::from_gray(20),
    );
}

/// L'état de la carte, et sa couleur.
fn status(shown: &Shown<'_>) -> (String, Color32) {
    if shown.missing.is_some() {
        return ("Indisponible".into(), style::TOLD);
    }
    let failed = |said: &str| (said.to_owned(), style::TOLD);
    match shown.state {
        Some(State::Busy(what)) => ((*what).to_owned(), style::MUTED),
        Some(State::Ready(_)) => ("Branchée".into(), style::METER_SAFE),
        Some(State::Failed(error)) => match error {
            ProviderError::KeyRefused => failed("Clé refusée"),
            ProviderError::Quota => failed("Quota atteint"),
            ProviderError::Throttled => failed("Trop de requêtes"),
            ProviderError::Unreachable(_) | ProviderError::Down(_) => failed("Hors ligne"),
            ProviderError::Missing(_) => failed("Non installée"),
            ProviderError::Keyring(_) | ProviderError::NoKey => failed("Trousseau"),
            _ => failed("Erreur"),
        },
        None if shown.plugged => ("Branchée, pas encore essayée".into(), style::MUTED),
        None => ("Débranchée".into(), style::MUTED),
    }
}

/// La phrase sous l'état : ce qui manque, ce que l'essai a appris, ou ce
/// qui a échoué.
fn told(shown: &Shown<'_>) -> Option<String> {
    if let Some(missing) = &shown.missing {
        return Some(missing.clone());
    }
    match shown.state {
        Some(State::Failed(error)) => Some(error.to_string()),
        _ => None,
    }
}

/// Les boutons de la carte ; le geste cliqué.
fn buttons(ui: &mut Ui, shown: &Shown<'_>) -> Option<Gesture> {
    let busy = matches!(shown.state, Some(State::Busy(_)));
    let able = shown.missing.is_none() && !busy;
    let said = match shown.state {
        Some(State::Ready(probe)) => probe.said.clone(),
        _ => String::new(),
    };
    let mut gesture = None;
    ui.horizontal(|ui| {
        if shown.plugged {
            if ui.add_enabled(able, egui::Button::new("Essayer")).clicked() {
                gesture = Some(Gesture::Try);
            }
            if ui
                .add_enabled(!busy, egui::Button::new("Débrancher"))
                .clicked()
            {
                gesture = Some(Gesture::Unplug);
            }
        } else if ui
            .add_enabled(able, egui::Button::new("Brancher"))
            .clicked()
        {
            gesture = Some(Gesture::Plug);
        }
        ui.label(RichText::new(said).small().color(style::MUTED));
    });
    gesture
}

/// Le champ masqué de la clé, et ses deux boutons.
fn field(ui: &mut Ui, key: &mut String) -> Option<Gesture> {
    let mut gesture = None;
    ui.horizontal(|ui| {
        ui.label("Clé d'API");
        ui.add(
            TextEdit::singleline(key)
                .password(true)
                .desired_width(260.0)
                .hint_text("collée ici, gardée au trousseau"),
        );
        if ui.add(style::primary("Garder au trousseau")).clicked() {
            gesture = Some(Gesture::Keep);
        }
        if ui.button("Annuler").clicked() {
            gesture = Some(Gesture::Cancel);
        }
    });
    gesture
}
