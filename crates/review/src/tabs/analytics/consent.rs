//! La clé d'un connecteur qui s'obtient par un consentement dans le
//! navigateur (SV-497, `YouTube`) : l'utilisateur colle l'identifiant client
//! qu'il a créé, Svarog ouvre la page de consentement, et la clé que le
//! connecteur en tire va au trousseau comme une clé collée. Rien ne
//! bloque la fenêtre : le consentement court sur le runtime.

use std::sync::Arc;

use egui::{Button, RichText, TextEdit, Ui};
use svarog_platform::secret::SecretString;

use super::Analytics;
use crate::buffer::{Pending, Polled};
use crate::connector::{Card, ConnectorError, Opener};
use crate::window::style;

/// Un consentement en cours, et ce qu'a dit le dernier.
#[derive(Debug, Default)]
pub(super) struct Consent {
    /// Le connecteur, et la clé qu'il rendra.
    pending: Option<(String, Pending<Result<SecretString, ConnectorError>>)>,
    /// Pourquoi le dernier n'a pas donné de clé, et chez quel connecteur.
    said: Option<(String, String)>,
}

impl Analytics {
    /// Le champ de l'identifiant client de `card`, et le bouton qui ouvre
    /// le consentement.
    pub(super) fn consent(&mut self, ui: &mut Ui, card: &Card) {
        self.collect_consent();
        let waiting = self
            .consent
            .pending
            .as_ref()
            .is_some_and(|(id, _)| *id == card.id);
        let mut asked = false;
        ui.horizontal(|ui| {
            let draft = self.drafts.entry(card.id.clone()).or_default();
            let field = TextEdit::singleline(draft)
                .password(true)
                .hint_text(&card.key_hint)
                .desired_width(320.0);
            ui.add_enabled(!waiting, field);
            let filled = !draft.trim().is_empty() && !waiting;
            let label = format!("Me connecter à {}", card.name);
            asked = ui.add_enabled(filled, Button::new(label)).clicked();
        });
        if waiting {
            let said = "J'attends ton accord dans le navigateur…";
            ui.label(RichText::new(said).color(style::MUTED));
        }
        if let Some((id, said)) = &self.consent.said
            && *id == card.id
        {
            ui.label(RichText::new(said).color(style::TOLD));
        }
        if asked {
            self.ask_consent(ui.ctx(), &card.id);
        }
    }

    /// Fait partir le consentement de `id` sur l'identifiant collé.
    fn ask_consent(&mut self, ctx: &egui::Context, id: &str) {
        let Some(plugged) = self.relay.connectors().get(id) else {
            return;
        };
        let client = SecretString::new(self.drafts.remove(id).unwrap_or_default().trim());
        let connector = Arc::clone(&plugged.connector);
        let ctx = ctx.clone();
        let open: Opener = Box::new(move |page| ctx.open_url(egui::OpenUrl::new_tab(page)));
        let work = async move { connector.authorize(&client, open).await };
        self.consent.said = None;
        self.consent.pending = Some((id.to_owned(), self.relay.launch(work)));
    }

    /// La clé du consentement, s'il est rentré : au trousseau.
    fn collect_consent(&mut self) {
        let Some((id, pending)) = &mut self.consent.pending else {
            return;
        };
        let id = id.clone();
        let done = match pending.poll() {
            Polled::Waiting => return,
            Polled::Done(done) => done,
            Polled::Lost => Err(ConnectorError::new(
                id.clone(),
                crate::connector::Fault::Unreachable("le consentement s'est interrompu".into()),
            )),
        };
        self.consent.pending = None;
        match done.map(|key| self.keys.of_mut(&id).add(key.expose_secret())) {
            Ok(Ok(())) => self.changed(&id),
            Ok(Err(refusal)) => self.consent.said = Some((id, refusal.to_string())),
            Err(error) => self.consent.said = Some((id, error.to_string())),
        }
    }
}
