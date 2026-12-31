//! Ce que Svarog retient des fournisseurs d'une ouverture à l'autre :
//! lesquels sont branchés, les serveurs MCP ajoutés, et ceux vers qui
//! l'utilisateur a déjà confirmé un premier envoi.
//!
//! **Aucune clé n'y entre** : elles sont dans le trousseau. Le binaire lit
//! et écrit le fichier, à la frontière, comme la confiance des extensions ;
//! ici, seulement ce qu'il porte. Un fichier illisible ne branche rien et
//! ne vaut aucune confirmation.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::mcp::Reach;

/// Un serveur MCP ajouté.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Server {
    /// Son nom, unique ; son compte au trousseau est `mcp:<nom>`.
    pub name: String,
    /// Comment le joindre.
    pub reach: Reach,
    /// Vrai si un jeton est gardé au trousseau pour lui.
    #[serde(default)]
    pub token: bool,
}

impl Server {
    /// Son compte, au trousseau et parmi les confirmations.
    #[must_use]
    pub fn account(&self) -> String {
        format!("mcp:{}", self.name)
    }
}

/// Ce que le fichier des fournisseurs porte.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Book {
    /// Les comptes des fournisseurs branchés.
    #[serde(default)]
    pub(crate) plugged: BTreeSet<String>,
    #[serde(default)]
    pub(crate) servers: Vec<Server>,
    /// Les comptes vers qui un premier envoi a été confirmé.
    #[serde(default)]
    pub(crate) consents: BTreeSet<String>,
}

impl Book {
    /// Ce que `bytes` portent ; rien s'ils ne se lisent pas.
    #[must_use]
    pub fn read(bytes: &[u8]) -> Self {
        serde_json::from_slice(bytes).unwrap_or_default()
    }

    /// Le fichier, tel qu'il se garde.
    ///
    /// # Errors
    ///
    /// Celle de `serde_json`, qui n'en rend pas pour ces types.
    pub fn write(&self) -> serde_json::Result<Vec<u8>> {
        serde_json::to_vec_pretty(self)
    }
}
