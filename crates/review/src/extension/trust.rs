//! La confiance donnée aux extensions (ADR 0019) : le nom de chaque
//! extension activée dans Réglages, et l'empreinte du manifeste au moment
//! de l'activation.
//!
//! **Un manifeste modifié redevient inactif** : l'extension n'est active
//! que si son empreinte est celle qu'on a approuvée. Changer sa commande
//! sans passer par Réglages ne la fait pas lancer.
//!
//! Le binaire lit et écrit le fichier, à la frontière ; ici, seulement le
//! jugement de ce qu'il porte. Un fichier illisible ne fait confiance à
//! rien.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::catalog::Found;

/// Le fichier de la confiance, dans le répertoire de données : la fenêtre
/// l'écrit, `svarog-mcp extension` y oublie une extension qu'il remplace
/// ou retire (SV-511).
pub const TRUST: &str = "extensions.json";

/// Les extensions activées, chacune avec l'empreinte approuvée.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Trust {
    #[serde(default)]
    approved: BTreeMap<String, String>,
}

impl Trust {
    /// La confiance que `bytes` porte ; aucune s'ils ne se lisent pas.
    #[must_use]
    pub fn read(bytes: &[u8]) -> Self {
        serde_json::from_slice(bytes).unwrap_or_default()
    }

    /// La confiance, telle que le fichier la garde.
    ///
    /// # Errors
    ///
    /// Celle de `serde_json`, qui n'en rend pas pour une table de chaînes.
    pub fn write(&self) -> serde_json::Result<Vec<u8>> {
        serde_json::to_vec_pretty(self)
    }

    /// Vrai si `found` est valide et activée sous l'empreinte de son
    /// manifeste actuel.
    #[must_use]
    pub fn active(&self, found: &Found) -> bool {
        found.manifest.is_ok()
            && !found.digest.is_empty()
            && self.approved.get(&found.folder) == Some(&found.digest)
    }

    /// Vrai si `found` avait été activée sous un autre manifeste : modifié
    /// depuis, il attend qu'on le relise et le réactive.
    #[must_use]
    pub fn outdated(&self, found: &Found) -> bool {
        self.approved
            .get(&found.folder)
            .is_some_and(|approved| *approved != found.digest)
    }

    /// Active `found` sous l'empreinte de son manifeste, ou la désactive.
    /// Une extension invalide ne s'active pas.
    pub fn set(&mut self, found: &Found, active: bool) {
        if active && found.manifest.is_ok() && !found.digest.is_empty() {
            self.approved
                .insert(found.folder.clone(), found.digest.clone());
        } else {
            self.approved.remove(&found.folder);
        }
    }
}
