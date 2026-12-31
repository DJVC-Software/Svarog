//! La confirmation du premier envoi par une extension (SV-498) : un post
//! qui partirait par le connecteur d'une extension attend que
//! l'utilisateur le confirme, une fois par extension et par ouverture de
//! la fenêtre. L'extension reçoit la clé et le texte du post, et
//! s'exécute avec ses droits : il le lit avant qu'elle les reçoive.

use std::collections::BTreeSet;

use egui::{RichText, Ui};

use super::Accounts;
use crate::connector::Connectors;
use crate::extension::Outlets;
use crate::extension::outlet::is_outlet;
use crate::publish::Sending;
use crate::window::style;

/// Le bouton qui confirme l'envoi.
pub(in crate::tabs) const CONFIRM: &str = "Envoyer par l'extension";

/// Les extensions confirmées, et celles dont on attend la confirmation.
#[derive(Debug, Default)]
pub(super) struct Consent {
    confirmed: BTreeSet<String>,
    /// Les noms d'usage des connecteurs à confirmer, et leurs
    /// identifiants ; vide quand rien n'attend.
    asking: Vec<(String, String)>,
}

impl Consent {
    /// Vrai si `sending` doit attendre une confirmation : il part par une
    /// extension pas encore confirmée.
    pub(super) fn holds(&mut self, sending: &Sending, connectors: &Connectors) -> bool {
        let ids: BTreeSet<&str> = sending
            .accounts
            .iter()
            .map(|account| account.connector.as_str())
            .filter(|id| is_outlet(id) && !self.confirmed.contains(*id))
            .collect();
        self.asking = ids
            .into_iter()
            .filter_map(|id| Some((connectors.get(id)?.card.name.clone(), id.to_owned())))
            .collect();
        !self.asking.is_empty()
    }

    /// Vrai tant qu'une confirmation est attendue.
    pub(super) fn waiting(&self) -> bool {
        !self.asking.is_empty()
    }
}

/// La demande de confirmation, s'il y en a une ; vrai quand elle vient
/// d'être donnée, et que l'envoi doit repartir.
pub(super) fn ask(ui: &mut Ui, accounts: &mut Accounts) -> bool {
    question(ui, &mut accounts.consent)
}

/// La demande que `consent` attend ; vrai quand elle vient d'être
/// confirmée.
fn question(ui: &mut Ui, consent: &mut Consent) -> bool {
    if consent.asking.is_empty() {
        return false;
    }
    let names: Vec<&str> = consent
        .asking
        .iter()
        .map(|(name, _)| name.as_str())
        .collect();
    let said = format!(
        "Ce post part par l'extension « {} » : elle reçoit ta clé et le texte, et \
         s'exécute avec tes droits.",
        names.join(" », « ")
    );
    ui.label(RichText::new(said).color(style::TOLD));
    let mut confirmed = false;
    ui.horizontal(|ui| {
        if ui.add(style::primary(CONFIRM)).clicked() {
            let asked = std::mem::take(&mut consent.asking);
            consent
                .confirmed
                .extend(asked.into_iter().map(|(_, id)| id));
            confirmed = true;
        }
        if ui.button("Annuler").clicked() {
            consent.asking.clear();
        }
    });
    confirmed
}

impl Accounts {
    /// Les connecteurs d'extension rebranchés sur `outlets`, que Recharger
    /// vient de refaire (SV-507) : Publier part par eux, et plus par ceux
    /// d'une extension désactivée.
    pub(in crate::tabs) fn replug(&mut self, outlets: &Outlets) {
        self.relay.replug(outlets);
    }
}

#[cfg(test)]
mod tests;
