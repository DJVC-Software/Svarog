//! Ce qu'un compte branché accepte pour un son (SV-472), vu de la
//! fenêtre : celui d'un fournisseur connu se lit au catalogue, celui d'un
//! serveur MCP au schéma de l'outil que son dernier essai a retenu.

use super::{Providers, State};
use crate::provider::catalog::Known;
use crate::provider::kind::Capability;
use crate::provider::terms::Terms;

impl Providers {
    /// Ce que `account` accepte pour `kind`. Un serveur MCP pas encore
    /// essayé n'accepte rien de plus que le texte : son schéma n'est pas lu.
    #[must_use]
    pub fn terms(&self, account: &str, kind: Capability) -> Terms {
        if let Some(known) = Known::ALL
            .into_iter()
            .find(|known| known.account() == account)
        {
            return known.terms(kind);
        }
        match self.states.get(account) {
            Some(State::Ready(probe)) => probe
                .tools
                .iter()
                .find(|tool| tool.capability == kind)
                .map(|tool| Terms::offered(tool.takes))
                .unwrap_or_default(),
            _ => Terms::default(),
        }
    }
}
