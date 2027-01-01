//! Pourquoi le catalogue ne se lit pas ou qu'un paquet ne s'installe pas :
//! la phrase que Réglages et la ligne de commande montrent telle quelle.

/// Ce qui empêche de lire le catalogue ou d'en prendre un paquet.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum PackageError {
    /// Une adresse que la règle refuse : ni `https://`, ni `http://` vers
    /// le poste lui-même.
    #[error("adresse « {0} » refusée : le catalogue ne se lit qu'en https://")]
    Address(String),
    /// Le serveur ne répond pas, ou pas jusqu'au bout.
    #[error(
        "catalogue injoignable ({0}) : vérifie la connexion, ou installe depuis un dossier ou une archive"
    )]
    Unreachable(String),
    /// Le serveur répond par un refus.
    #[error("le serveur du catalogue répond {0}")]
    Status(u16),
    /// L'index ne se lit pas comme un catalogue.
    #[error("catalogue illisible : {0}")]
    Index(String),
    /// Aucun paquet de ce nom dans le catalogue.
    #[error("aucun paquet « {0} » dans le catalogue")]
    Unknown(String),
    /// Le paquet demande une version de Svarog plus récente.
    #[error("« {name} » demande Svarog {needs} ou plus récent ; celui-ci est en {have}")]
    TooOld {
        /// Le paquet.
        name: String,
        /// La version qu'il demande.
        needs: String,
        /// La version qui tourne.
        have: String,
    },
    /// L'archive reçue n'a pas la taille que le catalogue annonce.
    #[error(
        "l'archive de « {name} » fait {got} octets, le catalogue en annonce {expected} : rien n'est installé"
    )]
    Size {
        /// Le paquet.
        name: String,
        /// La taille annoncée.
        expected: u64,
        /// Ce qui est arrivé, ou la borne dépassée plus un.
        got: u64,
    },
    /// L'archive reçue n'a pas l'empreinte que le catalogue annonce.
    #[error(
        "l'empreinte de « {0} » diffère de celle du catalogue : archive refusée, rien n'est installé"
    )]
    Fingerprint(String),
}
