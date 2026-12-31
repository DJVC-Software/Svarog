//! La confirmation d'un premier envoi (SV-471) : avant que Svarog ne
//! joigne un service, ou ne lance la commande d'un serveur MCP, pour la
//! première fois, une fenêtre dit où part l'envoi et attend un « Envoyer ».
//! Svarog s'en souvient dans le livre des fournisseurs : les envois
//! suivants vers ce même compte partent sans demander.
//!
//! **Un envoi refusé n'est jamais refait seul** : son appel est lâché, et
//! qui l'attendait l'apprend ([`ProviderError::Declined`]).
//!
//! [`ProviderError::Declined`]: crate::provider::ProviderError::Declined

use egui::{Context, Modal, RichText};

use super::{Job, Providers};
use crate::window::style;

/// Un envoi qui attend sa confirmation.
pub(crate) struct Waiting {
    account: String,
    /// Le fournisseur, tel que la carte le nomme.
    name: String,
    /// Où l'envoi part : une adresse, ou la commande lancée, un argument
    /// par bloc.
    destination: Vec<String>,
    job: Job,
}

impl Providers {
    /// Fait partir `job` vers `account`, ou le garde jusqu'à sa
    /// confirmation si c'est le premier envoi ; `name` et `destination`
    /// sont ce que la fenêtre de confirmation montre.
    pub(crate) fn gate(
        &mut self,
        account: &str,
        (name, destination): (String, Vec<String>),
        job: Job,
    ) {
        if self.book.consents.contains(account) {
            self.spawn(job);
            return;
        }
        // Un envoi qui en remplace un autre lâche le précédent : un seul
        // geste à confirmer à la fois.
        self.waiting = Some(Waiting {
            account: account.to_owned(),
            name,
            destination,
            job,
        });
    }

    /// La fenêtre de confirmation, s'il y a un envoi qui attend.
    pub fn consent(&mut self, ctx: &Context) {
        let Some(waiting) = &self.waiting else {
            return;
        };
        let answer = Modal::new("confirmer un premier envoi".into())
            .show(ctx, |ui| asked(ui, waiting))
            .inner;
        if let Some(confirmed) = answer {
            self.confirm(confirmed);
        }
    }

    /// Fait partir l'envoi qui attend si `confirmed`, et retient la
    /// confirmation ; sinon le lâche.
    pub(crate) fn confirm(&mut self, confirmed: bool) {
        let Some(waiting) = self.waiting.take() else {
            return;
        };
        if confirmed {
            self.book.consents.insert(waiting.account);
            self.changed = true;
            self.spawn(waiting.job);
        } else {
            // L'appel lâché ne rendra rien : la carte cesse de l'attendre.
            self.states.remove(&waiting.account);
        }
    }
}

/// Ce que la fenêtre de confirmation montre de `waiting` ; vrai pour
/// « Envoyer », faux pour « Annuler », rien sans clic.
fn asked(ui: &mut egui::Ui, waiting: &Waiting) -> Option<bool> {
    ui.set_max_width(460.0);
    ui.label(RichText::new(format!("Premier envoi vers {}", waiting.name)).strong());
    ui.label("Svarog va :");
    ui.horizontal_wrapped(|ui| {
        for part in &waiting.destination {
            ui.label(RichText::new(part).monospace().color(crate::look::ACCENT));
        }
    });
    ui.label(
        RichText::new(
            "Il s'en souviendra : les envois suivants vers ce fournisseur partiront \
             sans demander. Débrancher ne l'oublie pas.",
        )
        .color(style::MUTED),
    );
    ui.add_space(8.0);
    let mut answer = None;
    ui.horizontal(|ui| {
        if ui.add(style::primary("Envoyer")).clicked() {
            answer = Some(true);
        }
        if ui.button("Annuler").clicked() {
            answer = Some(false);
        }
    });
    answer
}
