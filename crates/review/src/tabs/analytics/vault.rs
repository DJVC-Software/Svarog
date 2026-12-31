//! Les clés des connecteurs au trousseau, vues de la fenêtre (SV-495) :
//! l'ouverture, qui y migre l'ancien fichier des clés Buffer, puis chaque
//! changement de clés, gardé aussitôt. Tout part sur le runtime ; chaque
//! image lit seulement ce qui est rentré, et dit ce qui a échoué.
//!
//! **Recharger rebranche les connecteurs d'extension** (SV-507) : les
//! clés d'un connecteur qui arrive se lisent au trousseau sous
//! `connector:<id>`, celles d'un connecteur qui part y restent, et
//! attendent qu'il revienne.

use std::sync::Arc;

use super::Analytics;
use crate::buffer::{Pending, Polled};
use crate::connector::{self, Opened, Vault};
use crate::extension::Outlets;
use crate::provider::{Keyring, KeyringError};

/// Le trousseau, et ce qui y court.
#[derive(Debug, Default)]
pub(super) struct Kept {
    /// Le trousseau, une fois l'ouverture lancée.
    keyring: Option<Held>,
    opening: Option<Pending<Opened>>,
    /// Les clés des connecteurs branchés par Recharger, en lecture.
    reading: Option<Pending<Opened>>,
    saving: Vec<Pending<Result<(), KeyringError>>>,
    /// Pourquoi les clés ne sont pas au trousseau, si elles n'y sont pas.
    pub trouble: Option<String>,
}

/// Le trousseau, que `Debug` tait.
#[derive(Clone)]
struct Held(Arc<dyn Keyring>);

impl std::fmt::Debug for Held {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Keyring")
    }
}

impl Analytics {
    /// Prend les clés au trousseau de `vault`, et y migre celles de son
    /// ancien fichier ; ne bloque jamais. Jusqu'à la réponse, Diffusion dit
    /// qu'elle lit le trousseau.
    pub fn unlock(&mut self, vault: Vault) {
        let ids = self.relay.connectors().all().iter();
        let ids = ids.map(|plugged| plugged.card.id.clone()).collect();
        self.vault.keyring = Some(Held(Arc::clone(&vault.keyring)));
        let opening = self.relay.launch(connector::open(vault, ids));
        self.vault.opening = Some(opening);
    }

    /// Les connecteurs d'extension rebranchés sur `outlets` (SV-507) ; les
    /// clés de ceux qui arrivent lues au trousseau. Les chiffres d'avant
    /// ne disent plus les mêmes connecteurs : ils ne se montrent plus.
    pub(in crate::tabs) fn replug(&mut self, outlets: &Outlets) {
        let ids = |analytics: &Self| -> Vec<String> {
            let plugged = analytics.relay.connectors().all().iter();
            plugged.map(|plugged| plugged.card.id.clone()).collect()
        };
        let before = ids(self);
        self.relay.replug(outlets);
        let after = ids(self);
        if after == before {
            return;
        }
        let arrived: Vec<String> = after
            .into_iter()
            .filter(|id| !before.contains(id))
            .collect();
        if let Some(Held(keyring)) = self.vault.keyring.clone()
            && !arrived.is_empty()
        {
            let reading = self.relay.launch(connector::read(keyring, arrived));
            self.vault.reading = Some(reading);
        }
        self.stale = true;
        self.revision += 1;
        self.survey = None;
        self.pending = None;
    }

    /// Les clés des connecteurs que Recharger a branchés, si elles sont
    /// rentrées : la relève et la publication les prennent.
    fn settle_reading(&mut self) {
        let Some(reading) = self.vault.reading.as_mut() else {
            return;
        };
        let read = match reading.poll() {
            Polled::Waiting => return,
            Polled::Done(read) => read,
            Polled::Lost => Opened::default(),
        };
        self.vault.reading = None;
        if let Some(trouble) = read.trouble {
            self.vault.trouble = Some(trouble.to_string());
        }
        self.keys.adopt(read.keys);
        self.stale = true;
        self.revision += 1;
    }

    /// Vrai si le trousseau est en train d'être lu.
    pub(in crate::tabs) const fn opening(&self) -> bool {
        self.vault.opening.is_some()
    }

    /// Ce qui est rentré du trousseau ; vrai si les clés viennent d'en
    /// arriver.
    pub(in crate::tabs) fn settle_keys(&mut self) -> bool {
        self.vault.saving.retain_mut(|saving| match saving.poll() {
            Polled::Waiting => true,
            Polled::Done(Err(error)) => {
                self.vault.trouble = Some(error.to_string());
                false
            }
            Polled::Done(Ok(())) | Polled::Lost => false,
        });
        self.settle_reading();
        let Some(opening) = self.vault.opening.as_mut() else {
            return false;
        };
        let opened = match opening.poll() {
            Polled::Waiting => return false,
            Polled::Done(opened) => opened,
            Polled::Lost => Opened::default(),
        };
        self.vault.opening = None;
        self.vault.trouble = opened.trouble.map(|error| error.to_string());
        self.keys = opened.keys;
        self.stale = true;
        self.revision += 1;
        true
    }

    /// Garde au trousseau les clés du connecteur `id`, qui viennent de
    /// changer ; sans trousseau ouvert, elles ne vivent que dans la
    /// fenêtre.
    pub(super) fn keep_keys(&mut self, id: &str) {
        let Some(Held(keyring)) = self.vault.keyring.clone() else {
            return;
        };
        let (id, keys) = (id.to_owned(), self.keys.of_mut(id).clone());
        let work = async move { connector::keep(&*keyring, &id, &keys).await };
        self.vault.saving.push(self.relay.launch(work));
    }
}
