//! Les clés de Connexions (SV-370, SV-495) : une carte par connecteur, où
//! une clé se colle dans un champ masqué, s'ajoute, et se retire par son
//! rang. Une clé gardée ne se montre plus : la carte la nomme par son
//! rang, et par l'adresse du compte qui la porte une fois relevée. Chaque
//! changement va au trousseau (`vault.rs`).

use egui::{Button, Grid, Key, RichText, TextEdit, Ui};

use super::Analytics;
use crate::connector::Card;
use crate::window::style;

impl Analytics {
    /// Les cartes des connecteurs, dans Connexions.
    pub(in crate::tabs) fn settings(&mut self, ui: &mut Ui) {
        if let Some(trouble) = &self.vault.trouble {
            let said = format!("Le trousseau ne garde pas tes clés : {trouble}");
            ui.label(RichText::new(said).color(style::TOLD));
            ui.add_space(8.0);
        }
        let plugged = self.relay.connectors().all().iter();
        let cards: Vec<Card> = plugged.map(|plugged| plugged.card.clone()).collect();
        for (index, card) in cards.iter().enumerate() {
            if index > 0 {
                ui.add_space(12.0);
            }
            style::card().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                self.card(ui, card);
            });
        }
    }

    /// La carte des clés de `card`.
    fn card(&mut self, ui: &mut Ui, card: &Card) {
        style::heading(ui, &format!("Comptes {}", card.name));
        let said = if card.consent {
            format!(
                "Une connexion par compte {}, accordée dans ton navigateur. Gardée au trousseau du système, lisible de toi seul.",
                card.name
            )
        } else {
            format!(
                "Une clé d'API par compte {}. Gardée au trousseau du système, lisible de toi seul.",
                card.name
            )
        };
        ui.label(RichText::new(said).color(style::MUTED));
        ui.add_space(8.0);
        self.listed(ui, &card.id);
        ui.add_space(8.0);
        if card.consent {
            self.consent(ui, card);
            return;
        }
        self.paste(ui, card);
        if let Some((id, refusal)) = &self.refusal
            && *id == card.id
        {
            ui.label(RichText::new(refusal.to_string()).color(style::TOLD));
        }
    }

    /// Les clés gardées de `id`, et de quoi retirer chacune.
    fn listed(&mut self, ui: &mut Ui, id: &str) {
        let names = self.names(id);
        let mut removed = None;
        Grid::new(("cles", id))
            .num_columns(2)
            .spacing([12.0, 6.0])
            .show(ui, |ui| {
                for (index, name) in names.iter().enumerate() {
                    ui.label(name);
                    if ui.button(format!("Retirer la clé {}", index + 1)).clicked() {
                        removed = Some(index);
                    }
                    ui.end_row();
                }
            });
        if let Some(index) = removed {
            self.keys.of_mut(id).remove(index);
            self.changed(id);
        }
    }

    /// Le champ où la clé de `card` se colle, et Ajouter.
    fn paste(&mut self, ui: &mut Ui, card: &Card) {
        let mut asked = false;
        ui.horizontal(|ui| {
            let draft = self.drafts.entry(card.id.clone()).or_default();
            let field = TextEdit::singleline(draft)
                .password(true)
                .hint_text(hint(card))
                .desired_width(320.0);
            let response = ui.add(field);
            let entered = response.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
            let filled = !draft.trim().is_empty();
            let clicked = ui
                .add_enabled(filled, Button::new("Ajouter la clé"))
                .clicked();
            asked = clicked || (entered && filled);
        });
        if asked {
            self.add(&card.id);
        }
    }

    /// Garde la clé collée pour `id`, ou dit pourquoi elle ne l'est pas.
    fn add(&mut self, id: &str) {
        let draft = self.drafts.remove(id).unwrap_or_default();
        match self.keys.of_mut(id).add(&draft) {
            Ok(()) => {
                self.refusal = None;
                self.changed(id);
            }
            Err(refusal) => {
                self.drafts.insert(id.to_owned(), draft);
                self.refusal = Some((id.to_owned(), refusal));
            }
        }
    }

    /// Le nom de chaque clé de `id` : son rang, et l'adresse de son compte
    /// une fois relevée.
    fn names(&self, id: &str) -> Vec<String> {
        // Les rangs ne disent plus les mêmes clés tant que la relève qui
        // suit un changement n'est pas rentrée.
        let fresh = self
            .survey
            .as_ref()
            .filter(|_| !self.stale && self.pending.is_none());
        (0..self.keys.of(id).len())
            .map(|index| {
                let pack = fresh.and_then(|survey| {
                    let mut accounts = survey.accounts.iter();
                    let named =
                        accounts.find(|account| account.connector == id && account.key == index);
                    named.map(|account| account.pack.clone())
                });
                match pack {
                    Some(pack) => format!("Clé {} · {pack}", index + 1),
                    None => format!("Clé {}", index + 1),
                }
            })
            .collect()
    }

    /// Les clés de `id` ont changé : au trousseau, et à relever. Les
    /// chiffres d'avant, et la relève qui courait, sont ceux d'autres clés :
    /// ils ne se montrent plus (SV-416).
    pub(super) fn changed(&mut self, id: &str) {
        self.keep_keys(id);
        self.stale = true;
        self.revision += 1;
        self.survey = None;
        self.pending = None;
    }
}

/// Ce que le champ de la clé de `card` dit tant qu'il est vide.
fn hint(card: &Card) -> String {
    if card.key_hint.is_empty() {
        format!("Clé d'API {}", card.name)
    } else {
        card.key_hint.clone()
    }
}
