//! Les clés des connecteurs au trousseau du système (SV-495), comme les
//! clés des fournisseurs (SV-471) : chaque connecteur y a une entrée,
//! `connector:<id>`, qui porte la liste de ses clés. **Aucune clé dans un
//! fichier ni un journal** : rien ici n'écrit ailleurs qu'au trousseau,
//! et aucune erreur ne porte de clé.
//!
//! **La migration.** Avant SV-495, les clés Buffer vivaient dans
//! `buffer.json`. À l'ouverture, celles du fichier rejoignent celles du
//! trousseau ; le fichier n'est vidé qu'une fois le trousseau relu et
//! trouvé complet. Un trousseau absent ou qui refuse laisse le fichier tel
//! quel : ses clés servent, rien ne se perd, et la fenêtre dit pourquoi
//! elles ne se gardent pas.

use std::fmt;
use std::sync::Arc;

use svarog_platform::secret::SecretString;

use super::keychain::{BUFFER, Keychain};
use crate::buffer::BufferKeys;
use crate::provider::{Keyring, KeyringError};
use crate::tabs::Stash;

/// Le trousseau des clés de connecteur, et l'ancien fichier des clés
/// Buffer, à vider après la migration.
pub struct Vault {
    pub(crate) keyring: Arc<dyn Keyring>,
    pub(crate) legacy: Box<dyn Stash + Send>,
}

impl fmt::Debug for Vault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Vault").finish_non_exhaustive()
    }
}

impl Vault {
    /// Les clés gardées par `keyring`, et celles que `legacy`, le fichier
    /// d'avant SV-495, porte encore.
    #[must_use]
    pub fn new(keyring: Arc<dyn Keyring>, legacy: Box<dyn Stash + Send>) -> Self {
        Self { keyring, legacy }
    }
}

/// Ce que l'ouverture du trousseau a donné.
#[derive(Debug, Default)]
pub(crate) struct Opened {
    pub keys: Keychain,
    /// Pourquoi le trousseau n'a pas servi, s'il n'a pas servi.
    pub trouble: Option<KeyringError>,
}

/// L'entrée du trousseau du connecteur `id`.
fn entry(id: &str) -> String {
    format!("connector:{id}")
}

/// Les clés des connecteurs `ids`, lues au trousseau de `vault`, avec
/// celles de son ancien fichier, qui n'est vidé qu'une fois elles gardées.
pub(crate) async fn open(vault: Vault, ids: Vec<String>) -> Opened {
    let Vault { keyring, legacy } = vault;
    let mut opened = read(Arc::clone(&keyring), ids).await;
    let old = BufferKeys::read(&legacy.read());
    if old.all().is_empty() {
        return opened;
    }
    let buffer = opened.keys.of_mut(BUFFER);
    for key in old.all() {
        // Une clé déjà au trousseau n'y entre pas deux fois.
        let _known = buffer.add(key.expose_secret());
    }
    if opened.trouble.is_some() {
        return opened;
    }
    let merged = buffer.clone();
    match keep(&*keyring, BUFFER, &merged).await {
        // Un fichier qui ne se vide pas ne perd rien : ses clés sont au
        // trousseau, et la migration se refera, sans doublon.
        Ok(()) => {
            let _unerased = legacy.write(b"");
        }
        Err(error) => opened.trouble = Some(error),
    }
    opened
}

/// Les clés des connecteurs `ids`, lues au trousseau `keyring` : celles
/// d'un connecteur branché après l'ouverture (SV-507) comme à l'ouverture.
pub(crate) async fn read(keyring: Arc<dyn Keyring>, ids: Vec<String>) -> Opened {
    let mut opened = Opened::default();
    for id in &ids {
        match keyring.read(&entry(id)).await {
            Ok(Some(kept)) => {
                *opened.keys.of_mut(id) = BufferKeys::read(kept.expose_secret().as_bytes());
            }
            Ok(None) => {}
            Err(error) => opened.trouble = Some(error),
        }
    }
    opened
}

/// Garde `keys` sous le connecteur `id`, puis les relit : rien n'est dit
/// gardé que le trousseau ne rende.
pub(crate) async fn keep(
    keyring: &dyn Keyring,
    id: &str,
    keys: &BufferKeys,
) -> Result<(), KeyringError> {
    let account = entry(id);
    if keys.all().is_empty() {
        return keyring.forget(&account).await;
    }
    let written = keys
        .write()
        .map_err(|error| KeyringError::Refused(error.to_string()))?;
    let secret = SecretString::new(String::from_utf8_lossy(&written).into_owned());
    keyring.keep(&account, secret).await?;
    let read = keyring.read(&account).await?;
    let back = read.map(|kept| BufferKeys::read(kept.expose_secret().as_bytes()));
    let same = back.is_some_and(|back| {
        let said = |keys: &BufferKeys| -> Vec<String> {
            keys.all()
                .iter()
                .map(|key| key.expose_secret().to_owned())
                .collect()
        };
        said(&back) == said(keys)
    });
    if same {
        Ok(())
    } else {
        Err(KeyringError::Refused(
            "le trousseau ne rend pas ce qu'il a gardé".into(),
        ))
    }
}
