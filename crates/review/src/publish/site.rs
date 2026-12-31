//! Le site Svarog du poste (SV-372) : son adresse, et la clé du PC
//! (`svm_` puis 64 chiffres hexadécimaux) que le site a donnée en reliant
//! le poste. Le fichier qui les garde est lu et écrit par le binaire, avec
//! des droits que seul son propriétaire lit ; ici, seulement le jugement
//! de ce qu'il porte. La clé voyage en [`SecretString`].

use serde::{Deserialize, Serialize};
use svarog_platform::secret::SecretString;

/// Le site, tant qu'on n'en a pas réglé un autre.
pub(crate) const DEFAULT_ADDRESS: &str = "https://svarog.djvcorporation.com";

/// L'adresse du site et la clé du PC.
#[derive(Clone, Debug)]
pub struct SiteConfig {
    address: String,
    key: Option<SecretString>,
}

impl Default for SiteConfig {
    fn default() -> Self {
        Self {
            address: DEFAULT_ADDRESS.to_owned(),
            key: None,
        }
    }
}

/// Ce que le fichier porte.
#[derive(Default, Serialize, Deserialize)]
struct Written {
    #[serde(default)]
    address: String,
    #[serde(default)]
    key: String,
}

/// Pourquoi un réglage du site n'est pas gardé.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub(crate) enum SiteRefusal {
    /// Un lien signé ne part pas en clair, et la clé du PC non plus.
    #[error("l'adresse du site commence par https://")]
    Address,
    #[error("la clé du PC s'écrit svm_ puis 64 chiffres hexadécimaux")]
    Key,
}

impl SiteConfig {
    /// Le réglage que `bytes` portent ; celui par défaut, sans clé, s'ils
    /// ne se lisent pas. Une adresse ou une clé mal formée s'oublie.
    #[must_use]
    pub fn read(bytes: &[u8]) -> Self {
        let written: Written = serde_json::from_slice(bytes).unwrap_or_default();
        let mut config = Self::default();
        // Une valeur refusée au réglage l'est aussi à la relecture.
        let _refused = config.set(&written.address, &written.key);
        config
    }

    /// Le réglage tel que le fichier le garde.
    ///
    /// # Errors
    ///
    /// Celle de `serde_json`, qui n'arrive pas sur ces types.
    pub fn write(&self) -> serde_json::Result<Vec<u8>> {
        let key = self.key.as_ref().map(SecretString::expose_secret);
        serde_json::to_vec_pretty(&Written {
            address: self.address.clone(),
            key: key.unwrap_or_default().to_owned(),
        })
    }

    /// Règle l'adresse et la clé, blancs d'entourage retirés ; une adresse
    /// vide reprend celle par défaut, une clé vide garde la précédente.
    pub(crate) fn set(&mut self, address: &str, key: &str) -> Result<(), SiteRefusal> {
        let address = address.trim().trim_end_matches('/');
        let address = if address.is_empty() {
            DEFAULT_ADDRESS
        } else {
            address
        };
        let host = address.strip_prefix("https://").unwrap_or_default();
        if host.is_empty() || host.contains(char::is_whitespace) {
            return Err(SiteRefusal::Address);
        }
        let key = key.trim();
        let hex = key.strip_prefix("svm_").unwrap_or_default();
        let well_formed = hex.len() == 64 && hex.chars().all(|c| c.is_ascii_hexdigit());
        if !key.is_empty() && !well_formed {
            return Err(SiteRefusal::Key);
        }
        address.clone_into(&mut self.address);
        if !key.is_empty() {
            self.key = Some(SecretString::new(key));
        }
        Ok(())
    }

    /// L'adresse du site, sans barre finale.
    pub(crate) fn address(&self) -> &str {
        &self.address
    }

    /// La clé du PC, si elle est réglée.
    pub(crate) fn key(&self) -> Option<&SecretString> {
        self.key.as_ref()
    }
}
