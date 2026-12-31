//! Ce que la publication exige du site Svarog (SV-372) : y déposer un
//! fichier avec la clé du PC, et en rendre les liens signés que Buffer
//! viendra lire. Le trait est ici, chez celui qui le consomme ;
//! l'adaptateur https (`https.rs`) l'implémente, et les épreuves le
//! remplacent par un faux.

use std::future::Future;
use std::path::Path;
use std::pin::Pin;

use super::site::SiteConfig;

/// Les liens publics d'un fichier déposé, valables trente jours.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Links {
    /// Le fichier tel quel.
    pub raw: String,
    /// Recadré pour le fil d'Instagram (de 4:5 à 1.91:1).
    pub feed: String,
    /// En JPEG, seul format d'image qu'Instagram prend en reel ou story.
    pub jpeg: String,
}

/// Ce qui empêche un fichier d'arriver sur le site. Aucune variante ne
/// porte la clé du PC.
#[derive(Debug, thiserror::Error)]
pub enum UploadError {
    /// Réglages ne disent pas encore où, ni avec quelle clé.
    #[error("adresse du site ou clé du PC manquante : voir Réglages")]
    Unset,
    /// Le site ne connaît pas la clé du PC (HTTP 401).
    #[error("clé du PC refusée par le site")]
    KeyRefused,
    /// Au-delà de ce que le site garde (HTTP 413).
    #[error("fichier trop gros pour le site")]
    TooLarge,
    /// Ni image ni vidéo, pour le site (HTTP 415).
    #[error("le site refuse ce type de fichier")]
    NotMedia,
    /// Le fichier ne se lit pas sur le poste.
    #[error("lire {path} : {detail}")]
    File {
        /// Le fichier.
        path: String,
        /// Ce que le système en dit.
        detail: String,
    },
    /// Ni réseau ni réponse.
    #[error("site injoignable : {0}")]
    Unreachable(String),
    /// Une autre réponse que 201, avec ce que le site en dit.
    #[error("le site refuse le dépôt : {0}")]
    Refused(String),
    /// Une réponse 201 sans ses liens.
    #[error("réponse du site illisible : {0}")]
    Unreadable(String),
}

/// Ce qu'un dépôt rend, un jour.
pub type Uploading<'a> = Pin<Box<dyn Future<Output = Result<Links, UploadError>> + Send + 'a>>;

/// Le site Svarog, où les fichiers se déposent.
pub trait Uploader: Send + Sync + 'static {
    /// Dépose `path` sur le site que `site` désigne, avec sa clé.
    fn upload<'a>(&'a self, site: &'a SiteConfig, path: &'a Path) -> Uploading<'a>;
}
