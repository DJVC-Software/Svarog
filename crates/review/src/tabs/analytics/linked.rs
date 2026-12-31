//! Réglages › Comptes (SV-495) : les connecteurs branchés, chacun avec son
//! logo, son état, ce qu'il sait faire, et le lien vers la page où l'on
//! crée sa clé. Ce qu'il ne sait pas faire est grisé, avec sa raison ;
//! les clés se collent dans Diffusion › Connexions. Les réseaux sans
//! connecteur direct suivent, avec leur raison (SV-497, `closed.rs`), après
//! les services de programmation sans API ouverte (SV-496, `apiless.rs`).

use egui::{Align2, Color32, FontId, RichText, Sense, Ui, vec2};

use super::{Analytics, apiless, closed};
use crate::connector::{Capability, Card, Fault};
use crate::tabs::network;
use crate::window::style;

/// Ce qui est relié : la teinte de la barre des onglets.
const GOOD: Color32 = Color32::from_rgb(79, 209, 165);

/// Où en est un connecteur.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::tabs) enum State {
    /// Le trousseau est en train d'être lu.
    Opening,
    /// Aucune clé collée.
    Unkeyed,
    /// Des clés, pas encore relevées.
    Kept,
    /// Ses clés ont rendu leurs comptes.
    Linked,
    KeyRefused,
    Throttled,
    Unreachable,
    Failed,
}

impl State {
    /// Ce que Réglages en dit, et sa teinte.
    const fn said(self) -> (&'static str, Color32) {
        match self {
            Self::Opening => ("Lecture du trousseau…", style::MUTED),
            Self::Unkeyed => ("Pas de clé", style::MUTED),
            Self::Kept => ("Clé gardée, pas encore relevée", style::MUTED),
            Self::Linked => ("Relié", GOOD),
            Self::KeyRefused => ("Clé refusée", style::TOLD),
            Self::Throttled => ("Quota atteint", style::TOLD),
            Self::Unreachable => ("Injoignable", style::TOLD),
            Self::Failed => ("En échec", style::TOLD),
        }
    }
}

impl Analytics {
    /// La carte Comptes de Réglages.
    pub(in crate::tabs) fn linked(&self, ui: &mut Ui) {
        style::heading(ui, "Comptes");
        ui.label(
            RichText::new(
                "Les services qui publient pour toi. Tu peux en relier plusieurs ; un compte vu par deux n'apparaît qu'une fois.",
            )
            .color(style::MUTED),
        );
        for plugged in self.relay.connectors().all() {
            ui.add_space(10.0);
            self.row(ui, &plugged.card);
        }
        apiless::show(ui);
        closed::show(ui);
    }

    /// Un connecteur : son logo, son nom, son état et sa page de clé, puis
    /// ses capacités.
    fn row(&self, ui: &mut Ui, card: &Card) {
        let (said, color) = self.state(&card.id).said();
        ui.horizontal(|ui| {
            logo(ui, card);
            ui.label(RichText::new(&card.name).strong());
            ui.label(RichText::new(said).color(color));
            let keys = self.keys.of(&card.id).len();
            if keys > 0 {
                let plural = if keys > 1 { "s" } else { "" };
                ui.label(RichText::new(format!("{keys} clé{plural}")).color(style::MUTED));
            }
            ui.hyperlink_to(format!("Page des clés {}", card.name), &card.key_page);
        });
        ui.horizontal_wrapped(|ui| {
            for capability in Capability::ALL {
                skill(ui, card, capability);
            }
        });
        for capability in Capability::ALL {
            if let Some(why) = card.lack(capability) {
                let said = format!("{} : {why}", capability.name());
                ui.label(RichText::new(said).color(style::MUTED).size(style::DETAIL));
            }
        }
    }

    /// Où en est le connecteur `id` : le pire échec de sa dernière relève,
    /// sinon ce que ses clés en disent.
    pub(in crate::tabs) fn state(&self, id: &str) -> State {
        if self.opening() {
            return State::Opening;
        }
        if self.keys.of(id).is_empty() {
            return State::Unkeyed;
        }
        let Some(survey) = &self.survey else {
            return State::Kept;
        };
        let faults = survey
            .failures
            .iter()
            .filter(|failure| failure.connector == id);
        let worst = faults.map(|failure| match failure.error.fault {
            Fault::KeyRefused => State::KeyRefused,
            Fault::Throttled => State::Throttled,
            Fault::Unreachable(_) => State::Unreachable,
            _ => State::Failed,
        });
        worst
            .min_by_key(|state| *state as u8)
            .unwrap_or(State::Linked)
    }
}

/// Une capacité ; grisée et barrée si le connecteur ne l'a pas, sa
/// raison au survol.
fn skill(ui: &mut Ui, card: &Card, capability: Capability) {
    let name = capability.name();
    match card.lack(capability) {
        None => {
            ui.label(RichText::new(name).color(style::BRIGHT));
        }
        Some(why) => {
            let label = egui::Label::new(RichText::new(name).strikethrough());
            ui.add_enabled(false, label).on_disabled_hover_text(why);
        }
    }
}

/// Le logo du réseau qu'il publie seul (SV-497) ; sinon le logo de
/// service : sa lettre sur sa teinte, dans un carré de la hauteur d'une
/// ligne.
fn logo(ui: &mut Ui, card: &Card) {
    if !card.network.is_empty() {
        network::mark(ui, &card.network, network::tint(&card.network));
        return;
    }
    glyph(ui, card.glyph);
}

/// Le logo d'un service : sa lettre sur sa teinte.
pub(super) fn glyph(ui: &mut Ui, (letter, [r, g, b]): (char, [u8; 3])) {
    let side = ui.text_style_height(&egui::TextStyle::Body) + 4.0;
    let (rect, _) = ui.allocate_exact_size(vec2(side, side), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, 4.0, Color32::from_rgb(r, g, b));
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        letter,
        FontId::proportional(side * 0.62),
        style::ON_ACCENT,
    );
}
