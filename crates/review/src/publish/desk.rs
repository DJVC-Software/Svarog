//! Le bureau de Diffusion (SV-372, SV-409) : pour chaque clé, le compte
//! du service qui la porte, ses comptes de réseau et ses derniers posts.
//! Une clé qui échoue n'empêche pas les autres : sa raison se dit à côté
//! de leurs comptes. Le bureau se lit sur tous les connecteurs (SV-495,
//! `connector/sweep.rs`).

use serde::{Deserialize, Serialize};

use crate::buffer::{Account, buffer};

/// Un post tel que son service le suit.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Queued {
    pub id: String,
    pub channel: String,
    /// `scheduled`, `sending`, `sent`, `error`, `needs_approval`.
    pub status: String,
    pub text: String,
    pub link: String,
    /// Pourquoi il a échoué.
    pub reason: String,
    pub at: Option<i64>,
    /// Le rang de la clé qui le porte.
    pub key: usize,
    /// Le connecteur qui le suit (SV-495).
    #[serde(default = "buffer")]
    pub connector: String,
}

impl Queued {
    /// Son sort, en français.
    pub(crate) fn label(&self) -> &str {
        match self.status.as_str() {
            "scheduled" => "programmé",
            "sending" => "en cours",
            "sent" => "publié",
            "error" => "échec",
            "needs_approval" => "à valider",
            other => other,
        }
    }

    /// Vrai s'il n'est pas encore parti, ou a échoué.
    pub(crate) fn deletable(&self) -> bool {
        self.status != "sent" && self.status != "sending"
    }
}

/// Une clé : l'adresse du compte qui la porte, ou ce qui l'a fait
/// échouer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Pack {
    /// Le connecteur de la clé (SV-495).
    #[serde(default = "buffer")]
    pub connector: String,
    pub key: usize,
    pub name: String,
    pub error: Option<String>,
}

/// Tout ce que les clés rendent.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Desk {
    pub packs: Vec<Pack>,
    pub accounts: Vec<Account>,
    /// Du plus récent au plus ancien.
    pub posts: Vec<Queued>,
}

impl Desk {
    /// Ce bureau, ou, si aucune clé n'a rien rendu, les comptes et les
    /// posts de `before` avec ces échecs (SV-416) : une panne de Buffer
    /// n'efface pas la dernière file connue.
    pub(crate) fn over(self, before: Option<Self>) -> Self {
        let failed = !self.packs.is_empty() && self.packs.iter().all(|pack| pack.error.is_some());
        match before {
            Some(before) if failed && !before.accounts.is_empty() => Self {
                packs: self.packs,
                ..before
            },
            _ => self,
        }
    }
}
