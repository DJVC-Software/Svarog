//! Les gestes d'une carte : brancher (garder la clé au trousseau),
//! débrancher (l'oublier), essayer (un appel minimal), et ajouter un
//! serveur MCP.

use std::sync::Arc;

use svarog_platform::secret::SecretString;

use super::{Outcome, Providers, State};
use crate::provider::book::Server;
use crate::provider::build::Wiring;
use crate::provider::catalog::Known;
use crate::provider::mcp::Reach;

/// Pourquoi une clé ou un serveur n'est pas gardé.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum PlugRefusal {
    /// Rien de collé.
    #[error("aucune clé collée")]
    Empty,
    /// Un blanc ou un caractère de contrôle ne passerait pas dans un
    /// en-tête, et trahit presque toujours un collage de trop.
    #[error("une clé tient sur une ligne, sans espace")]
    Malformed,
    /// Aucun trousseau où garder la clé.
    #[error("le trousseau du système est introuvable : la clé n'est gardée nulle part")]
    NoKeyring,
    /// Un nom de serveur vide ou mal formé.
    #[error("un nom fait de lettres, de chiffres et de tirets")]
    BadName,
    /// Un nom de serveur déjà pris.
    #[error("ce nom est déjà pris")]
    TakenName,
    /// Ni adresse ni commande.
    #[error("une adresse http:// ou https://, ou une commande")]
    NoReach,
}

impl Providers {
    /// Branche `known` avec la clé `pasted`, gardée au trousseau ; la voix
    /// locale, sans clé, se branche aussitôt.
    ///
    /// # Errors
    ///
    /// [`PlugRefusal`] si la clé est vide ou mal formée, ou si le trousseau
    /// manque : aucune clé ne se garde alors ailleurs.
    pub fn plug(&mut self, known: Known, pasted: &str) -> Result<(), PlugRefusal> {
        if !known.remote() {
            self.book.plugged.insert(known.account().to_owned());
            self.changed = true;
            return Ok(());
        }
        let key = checked(pasted)?;
        self.keep(known.account(), key)
    }

    /// Garde `key` sous `account`, sur le runtime.
    fn keep(&mut self, account: &str, key: SecretString) -> Result<(), PlugRefusal> {
        if self.keyring.absent().is_some() {
            return Err(PlugRefusal::NoKeyring);
        }
        let keyring = Arc::clone(&self.keyring);
        let owned = account.to_owned();
        let job = self.job(account, async move {
            Outcome::Kept(keyring.keep(&owned, key).await)
        });
        self.states
            .insert(account.to_owned(), State::Busy("garde au trousseau…"));
        self.spawn(job);
        Ok(())
    }

    /// Débranche `account` : sa clé ou son jeton est oublié du trousseau,
    /// un serveur MCP est retiré de la liste.
    pub fn unplug(&mut self, account: &str) {
        let keyed = self.server(account).map_or_else(
            || {
                Known::ALL
                    .iter()
                    .any(|known| known.remote() && known.account() == account)
            },
            |server| server.token,
        );
        if !keyed {
            self.forget(account);
            self.states.remove(account);
            return;
        }
        let keyring = Arc::clone(&self.keyring);
        let owned = account.to_owned();
        let job = self.job(account, async move {
            Outcome::Forgotten(keyring.forget(&owned).await)
        });
        self.states
            .insert(account.to_owned(), State::Busy("oubli au trousseau…"));
        self.spawn(job);
    }

    /// Essaie `account` par un appel minimal ; le premier envoi attend sa
    /// confirmation.
    pub fn try_out(&mut self, account: &str) {
        let wiring = self.wiring(account);
        let owned = account.to_owned();
        let job = self.job(account, async move {
            let probed = match wiring.provider(&owned).await {
                Ok(provider) => provider.probe().await,
                Err(error) => Err(error),
            };
            Outcome::Tried(probed)
        });
        self.states
            .insert(account.to_owned(), State::Busy("essai…"));
        match self.destination(account) {
            Some(destination) => self.gate(account, destination, job),
            None => self.spawn(job),
        }
    }

    /// Ajoute le serveur `name` que `reach` joint, avec `token` s'il en
    /// demande un.
    ///
    /// # Errors
    ///
    /// [`PlugRefusal`] si le nom est mal formé ou pris, si `reach` est
    /// vide, ou si un jeton est donné sans trousseau.
    pub fn add_server(&mut self, name: &str, reach: Reach, token: &str) -> Result<(), PlugRefusal> {
        let name = name.trim();
        if name.is_empty()
            || !name
                .chars()
                .all(|c| c.is_alphanumeric() || c == '-' || c == '_')
        {
            return Err(PlugRefusal::BadName);
        }
        if self.book.servers.iter().any(|server| server.name == name) {
            return Err(PlugRefusal::TakenName);
        }
        let reached = match &reach {
            Reach::Url(url) => url.starts_with("http://") || url.starts_with("https://"),
            Reach::Command(command) => !command.is_empty(),
        };
        if !reached {
            return Err(PlugRefusal::NoReach);
        }
        let server = Server {
            name: name.to_owned(),
            reach,
            token: !token.trim().is_empty(),
        };
        if server.token {
            self.keep(&server.account(), checked(token)?)?;
        }
        self.book.plugged.insert(server.account());
        self.book.servers.push(server);
        self.changed = true;
        Ok(())
    }

    /// De quoi construire l'adaptateur de `account` hors de la fenêtre.
    pub(super) fn wiring(&self, account: &str) -> Wiring {
        Wiring {
            keyring: Arc::clone(&self.keyring),
            setup: self.setup.clone(),
            server: self.server(account).cloned(),
        }
    }
}

/// La clé `pasted`, blancs d'entourage retirés.
fn checked(pasted: &str) -> Result<SecretString, PlugRefusal> {
    let key = pasted.trim();
    if key.is_empty() {
        return Err(PlugRefusal::Empty);
    }
    if !key.chars().all(|c| c.is_ascii_graphic()) {
        return Err(PlugRefusal::Malformed);
    }
    Ok(SecretString::new(key))
}
