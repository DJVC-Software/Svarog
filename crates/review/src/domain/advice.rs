//! Avant de publier (SV-439) : ce que le contrôle vise en plus du mix, et
//! les conseils que le serveur rend pour ce réseau
//! (`timeline_inspect` avec `checks` et `network`).
//!
//! **Des conseils, pas des alertes** : la pastille d'Exporter ne les
//! compte pas, et rien ne bloque l'export.

use svarog_timeline::Timecode;

use super::ItemId;

/// Ce que les conseils visent : le réseau, sous le nom de son préréglage
/// d'export, et ce que seul l'auteur sait. Un texte vide n'est pas
/// envoyé.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Aim {
    /// `tiktok`, `reels`, `shorts` ou `square_1080`.
    pub network: String,
    /// Le mot-clé du sujet.
    pub keyword: String,
    /// La légende du post.
    pub caption: String,
    /// Le créneau prévu, que la prévision prend (SV-480).
    pub slot: Option<super::Slot>,
}

/// Ce que la vérification d'un conseil a trouvé.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// Le projet suit le conseil.
    Good,
    /// À revoir avant de publier.
    Review,
    /// Rien sur le projet ne permet de le dire.
    Unknown,
}

/// D'où vient un conseil.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// Les points d'accord des sources de 2026, jamais une règle
    /// officielle.
    Consensus,
    /// Un constat mesuré sur les posts de l'utilisateur (SV-436).
    Measured,
}

/// Un conseil : son code, ce qu'il a trouvé, d'où il vient, ce qu'il dit,
/// et l'endroit du montage concerné.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tip {
    /// Le code du serveur : `opening`, `duration`, …
    pub code: String,
    pub verdict: Verdict,
    pub origin: Origin,
    pub note: String,
    pub at: Timecode,
    /// Les clips et calques concernés.
    pub items: Vec<ItemId>,
}

impl Verdict {
    /// Le verdict du code `code` ; `None` pour un code inconnu.
    #[must_use]
    pub fn read(code: &str) -> Option<Self> {
        match code {
            "ok" => Some(Self::Good),
            "review" => Some(Self::Review),
            "unknown" => Some(Self::Unknown),
            _ => None,
        }
    }
}
