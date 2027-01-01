//! Pourquoi une installation, une mise à jour ou un retrait échoue : la
//! phrase que Réglages et la ligne de commande montrent telle quelle.

use std::io;
use std::path::PathBuf;

use super::super::manifest::ManifestError;
use super::super::packages::PackageError;

/// Ce qui empêche d'installer, de mettre à jour ou de retirer.
#[derive(Debug, thiserror::Error)]
pub enum InstallError {
    /// Une adresse que la règle refuse : ni `https://`, ni `git@`.
    #[error("adresse « {0} » refusée : seules https:// et git@ sont admises")]
    Address(String),
    /// Ni un dossier, ni une archive connue.
    #[error("{} : ni un dossier, ni une archive .zip ou .tar.gz", .0.display())]
    Source(PathBuf),
    /// Aucun manifeste là où on le cherche.
    #[error("aucun extension.toml à la racine, ni dans un seul dossier de tête")]
    Missing,
    /// Le manifeste est refusé, comme Réglages le refuserait.
    #[error("{0}")]
    Manifest(ManifestError),
    /// Une extension porte déjà ce nom ; rien n'est remplacé sans le dire.
    #[error("« {name} » est déjà installée ({version}) : confirme pour la remplacer")]
    Exists {
        /// Le nom commun.
        name: String,
        /// La version de celle qui est en place.
        version: String,
    },
    /// Une entrée d'archive sortirait de son dossier.
    #[error("l'archive porte « {0} », qui sortirait de son dossier")]
    Escape(String),
    /// Un lien, que l'installation ne reprend pas.
    #[error("« {0} » est un lien : une extension installée n'en porte pas")]
    Link(String),
    /// Plus d'octets ou de fichiers que la borne.
    #[error("trop gros : plus de {0} une fois copié")]
    TooLarge(String),
    /// L'archive ne se lit pas.
    #[error("archive illisible : {0}")]
    Archive(String),
    /// `git` a échoué ; sa dernière ligne d'erreur.
    #[error("git : {0}")]
    Git(String),
    /// Aucune extension de ce nom.
    #[error("aucune extension « {0} » installée")]
    Unknown(String),
    /// Aucune provenance enregistrée : elle a été posée à la main.
    #[error("« {0} » n'a pas de provenance enregistrée : réinstalle-la depuis sa source")]
    NoOrigin(String),
    /// Le catalogue ne se lit pas, ou son paquet est refusé (SV-529).
    #[error("{0}")]
    Package(#[from] PackageError),
    /// Un fichier ou un dossier ne se lit ou ne s'écrit pas.
    #[error("{} : {source}", path.display())]
    Io {
        /// Le chemin en cause.
        path: PathBuf,
        /// L'erreur du système.
        source: io::Error,
    },
}

impl InstallError {
    /// L'erreur d'entrée-sortie `source` sur `path`.
    pub(crate) fn io(path: impl Into<PathBuf>) -> impl FnOnce(io::Error) -> Self {
        let path = path.into();
        move |source| Self::Io { path, source }
    }
}
